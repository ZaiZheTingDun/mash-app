import hashlib
import time
from pathlib import Path
from typing import Any, Optional

import numpy as np

from mash_cv.core.templates import TemplateStore
from mash_cv.core.text import _normalize_jp_text
from mash_cv.ocr.service import OcrService
from mash_cv.support.anchors import (
    SUPPORT_ROW_ANCHOR_REGION,
    _support_attach_score_anchors,
    _support_find_confirm_button_anchors,
)
from mash_cv.support.grand import (
    _support_grand_badge_scores_per_anchor,
    _support_grand_section_visible_from_scores,
)
from mash_cv.support.levels import (
    _support_extract_np_level,
    _support_extract_servant_level,
)
from mash_cv.support.names import (
    _expected_names_or_single,
    _pair_candidates,
    _score_fragments,
)
from mash_cv.support.row_text import (
    _rows_from_anchors,
    _support_recognize_anchor_rows,
    _support_text_panel_position,
)
from mash_cv.support.scores import _support_read_score_info
from mash_cv.support.skills import _support_extract_skill_details_with_diagnostics

ENTRY_FILE = Path(__file__).resolve().parents[1] / "cv.py"


SUPPORT_LIST_REGION = {"x": 0.177, "y": 0.233, "w": 0.466, "h": 0.76}


# Two text fragments belong to the same support row iff their y-centers are
# within this fraction of the image height. In the reference screenshot the
# servant-name line sits ~0.05 of image height above the NP-name line; rows
# are spaced ~0.28 apart. 0.10 leaves comfortable margin both ways.
SUPPORT_ROW_PAIR_DY = 0.10


# Fuzzy-match thresholds for OCR'd Japanese. Game OCR is lossy (the model
# occasionally substitutes look-alike kana / drops trailing characters), so
# 0.65 lets through the typical 1-2 character error per name without
# admitting unrelated fragments.
SUPPORT_NAME_THRESHOLD = 0.65
SUPPORT_NP_THRESHOLD = 0.65
SUPPORT_NAME_ONLY_ROW_H = 0.083


def _cv_code_fingerprint() -> str:
    try:
        with open(ENTRY_FILE, "rb") as fh:
            return hashlib.sha256(fh.read()).hexdigest()[:12]
    except OSError:
        return "unknown"


def _support_diagnostics_meta() -> dict:
    return {
        "cvFile": str(ENTRY_FILE),
        "cvFingerprint": _cv_code_fingerprint(),
        "supportSkillContourSplit": True,
        "supportRowAnchorSearchRegion": dict(SUPPORT_ROW_ANCHOR_REGION),
    }


def _support_full_list_ocr(ocr: Any, crop: np.ndarray):
    """Run the heavy detector inside the current support-search worker."""
    return ocr(crop)


def _find_supports_impl(
    ocr_service: OcrService,
    store: TemplateStore,
    img: np.ndarray,
    list_region: dict,
    expected_name: str,
    expected_np_names: list[str],
    name_threshold: float,
    np_threshold: float,
    pair_dy: float,
    include_support_details: bool = False,
    expected_names: Optional[list[str]] = None,
    excluded_names: Optional[list[str]] = None,
    require_np_match: bool = False,
    support_full_list_ocr_fallback: bool = False,
    _force_full_list_ocr: bool = False,
    match_any_servant: bool = False,
    collect_timings: bool = False,
) -> dict:
    """OCR the support-select list region and return matched support rows.

    A row is considered a match iff a name fragment that fuzzy-matches
    one of ``expected_names`` and an NP fragment that fuzzy-matches one of
    ``expected_np_names`` are detected with their y-centers within
    ``pair_dy`` of each other. Synthesized row bbox = union of the pair,
    expanded horizontally to the full ``list_region`` width so the
    downstream tap point lands on the row's tap target.

    Always returns rich diagnostics (every name/NP candidate that crossed
    its threshold, plus the raw fragment count) so the debug UI can show
    misses as well as hits.
    """
    expected_name_candidates = _expected_names_or_single(expected_name, expected_names)
    normalized_expected_names = {_normalize_jp_text(name) for name in expected_name_candidates if name}
    excluded_name_candidates = [
        str(name).strip()
        for name in excluded_names or []
        if str(name).strip() and _normalize_jp_text(str(name)) not in normalized_expected_names
    ]
    h, w = img.shape[:2]
    diag: dict = {
        "listRegion": dict(list_region),
        "nameCandidates": [],
        "npCandidates": [],
        "fragmentCount": 0,
        # Every OCR fragment with its fuzzy score against the expected
        # name + its best score across the expected NP list. Surfaced
        # so the debug UI can show *why* a match failed (typically the
        # closest fragment scored 0.4-0.5, just under threshold) without
        # round-tripping back to lower the threshold and re-run.
        "fragments": [],
        # True when we synthesized rows from name candidates alone —
        # either because ``expected_np_names`` was empty (CN servants
        # whose NPs didn't survive translation) or because no OCR
        # fragment cleared ``np_threshold``. Surfacing the reason lets
        # the runner / debug UI flag rows that skipped the NP
        # cross-check so the operator can spot bad data.
        "nameOnlyFallback": False,
        "nameOnlyReason": "",
        "requireNpMatch": bool(require_np_match),
        # Every "助战编队确认" button currently visible on the page,
        # top-to-bottom. Surfaced so the runner can size its scroll
        # swipe so the lowest visible button ends up near the top of
        # the next view (avoids the fixed-distance swipe overshooting
        # and pushing the bottom-row button off-screen on layouts
        # where rows are pitched tighter than the default delta).
        "confirmButtonAnchors": [],
        # Whether at least one Grand servant ("冠位从者") row is
        # currently visible — derived by probing the fixed-offset
        # craft-essence icon next to each detected confirm-button anchor.
        # ``None`` when the active server bundle doesn't ship the
        # icon template (callers fall back to scroll-bar-end).
        "isGrandSectionVisible": None,
        # Per-anchor craft-essence icon match scores aligned 1-1 with
        # ``confirmButtonAnchors``. Each entry is the
        # TM_CCOEFF_NORMED max within that anchor's badge ROI, or
        # ``None`` when the ROI clipped past the frame edge / the
        # template is unavailable. Compare against
        # ``SUPPORT_GRAND_BADGE_MATCH_THRESHOLD`` (currently 0.80) to
        # classify each row independently — the aggregate
        # ``isGrandSectionVisible`` is just ``any(score >= threshold)``
        # and loses the per-row breakdown the debug overlay needs.
        "grandIconAnchorScores": [],
        **_support_diagnostics_meta(),
    }
    details_ms = 0.0
    if h == 0 or w == 0:
        return {"supports": [], "diagnostics": diag}

    # Detect confirm-button anchors up front so they're always reported
    # in diagnostics (even on the "no name match" paths the runner uses
    # to decide whether and how far to scroll).
    confirm_anchors = _support_find_confirm_button_anchors(store, img)
    diag["confirmButtonAnchors"] = [
        {
            "x": float(a["x"]),
            "y": float(a["y"]),
            "w": float(a["w"]),
            "h": float(a["h"]),
        }
        for a in confirm_anchors
    ]
    grand_scores = _support_grand_badge_scores_per_anchor(store, img, confirm_anchors)
    diag["isGrandSectionVisible"] = _support_grand_section_visible_from_scores(grand_scores)
    diag["grandIconAnchorScores"] = grand_scores or []

    rx = max(0, int(round(list_region["x"] * w)))
    ry = max(0, int(round(list_region["y"] * h)))
    rw = max(1, min(int(round(list_region["w"] * w)), w - rx))
    rh = max(1, min(int(round(list_region["h"] * h)), h - ry))
    crop = img[ry : ry + rh, rx : rx + rw]
    if crop.size == 0:
        return {"supports": [], "diagnostics": diag}

    ocr = ocr_service.get_ocr()
    if ocr is None:
        return {
            "supports": [],
            "diagnostics": diag,
            "error": "RapidOCR not available",
        }

    used_anchor_row_ocr = False
    ocr_started = time.monotonic() if collect_timings else 0.0
    if _force_full_list_ocr:
        # Shape/template anchor detection can be unavailable on old resource
        # bundles or unusual layouts. Preserve the proven whole-list detector
        # as a correctness fallback instead of turning those pages into an
        # unconditional miss.
        text_panels = [None] * len(confirm_anchors)
        raw, _ = _support_full_list_ocr(ocr, crop)
    else:
        text_panels = [_support_text_panel_position(img, float(anchor["y"])) for anchor in confirm_anchors]
        raw = _support_recognize_anchor_rows(
            img,
            ocr,
            confirm_anchors,
            text_panels,
            crop_origin=(rx, ry),
            list_bottom=ry + rh,
        )
        used_anchor_row_ocr = bool(raw)
        if not raw:
            # Shape/template anchor detection can be unavailable on old resource
            # bundles or unusual layouts. Preserve the proven whole-list detector
            # as a correctness fallback instead of turning those pages into an
            # unconditional miss.
            raw, _ = _support_full_list_ocr(ocr, crop)
    if collect_timings:
        diag["timings"] = {
            "ocrMs": round((time.monotonic() - ocr_started) * 1000.0, 1),
        }
    if not raw:
        return {"supports": [], "diagnostics": diag}

    def fallback_to_full_list(result: dict) -> dict:
        """Optionally retry a fast anchor-row miss with full-list OCR."""
        if support_full_list_ocr_fallback and used_anchor_row_ocr and not result["supports"]:
            return _find_supports(
                ocr_service,
                store,
                img,
                list_region,
                expected_name,
                expected_np_names,
                name_threshold,
                np_threshold,
                pair_dy,
                include_support_details,
                expected_names,
                excluded_names,
                require_np_match,
                _force_full_list_ocr=True,
                match_any_servant=match_any_servant,
                collect_timings=collect_timings,
            )
        return result

    diag["fragmentCount"] = int(len(raw))

    name_cands, np_cands, fragments = _score_fragments(
        raw,
        (rx, ry),
        (w, h),
        expected_name_candidates,
        excluded_name_candidates,
        expected_np_names,
        name_threshold,
        np_threshold,
    )
    diag["nameCandidates"] = [
        {
            "text": c["text"],
            "score": c["score"],
            "matchedName": c["matchedName"],
            "region": c["region"],
        }
        for c in name_cands
    ]
    diag["npCandidates"] = [
        {
            "text": c["text"],
            "score": c["score"],
            "matchedName": c["matchedName"],
            "region": c["region"],
        }
        for c in np_cands
    ]
    diag["fragments"] = fragments

    if match_any_servant:
        rows = _rows_from_anchors(confirm_anchors, text_panels, fragments, list_region)
        _support_attach_score_anchors(store, img, rows, confirm_anchors)
        if include_support_details:
            details_ms += _support_add_details(
                ocr_service, store, img, rows, fragments, collect_timings=collect_timings
            )
        _support_finish_timings(diag, details_ms, collect_timings)
        return fallback_to_full_list({"supports": rows, "diagnostics": diag})

    # Name-only fallback. We synthesize one row per above-threshold name
    # candidate (expanded horizontally to the full list region) instead
    # of returning ``[]`` whenever the strict pairing path can't run:
    #
    # 1. ``expected_np_names`` is empty — happens for CN servants whose
    #    Atlas JP NP names didn't survive the JP→CN translation step.
    # 2. ``expected_np_names`` is non-empty but no OCR fragment cleared
    #    ``np_threshold`` for any of them — happens when mooncell's
    #    ``name_cn`` for the NP doesn't match the in-game CN string
    #    (different official translation, different word order, etc.).
    #
    # Either way, blocking the run on a metadata bug we already know
    # about is worse than proceeding without the NP cross-check.
    # ``nameOnlyFallback`` + ``nameOnlyReason`` flag the degraded path
    # so the debug UI can warn the operator and the runner can decide
    # whether to still trust the row (e.g. by leaning harder on the CE
    # icon verification that runs after the row is selected).
    # ``npText`` / ``npScore`` / ``npMatchedName`` stay empty so a
    # consumer can always tell name-only rows apart from paired ones.
    if not name_cands:
        # No name match at all — there's nothing to fall back to.
        # Return empty supports with full diagnostics so the debug UI
        # can show the closest sub-threshold name fragment.
        return fallback_to_full_list({"supports": [], "diagnostics": diag})

    if require_np_match and (not expected_np_names or not np_cands):
        diag["nameOnlyReason"] = "npMatchRequired"
        return fallback_to_full_list({"supports": [], "diagnostics": diag})

    if not expected_np_names or not np_cands:
        diag["nameOnlyFallback"] = True
        diag["nameOnlyReason"] = "noNpExpected" if not expected_np_names else "noNpAboveThreshold"
        rows: list[dict] = []
        for nc in name_cands:
            nr = nc["region"]
            row_x = list_region["x"]
            row_w = list_region["w"]
            row_region = {
                "x": float(row_x),
                "y": float(nr["y"]),
                "w": float(row_w),
                "h": float(max(nr["h"], SUPPORT_NAME_ONLY_ROW_H)),
            }
            tap = {
                "x": float(row_x + row_w / 2.0),
                "y": float(nr["y"] + row_region["h"] / 2.0),
            }
            rows.append(
                {
                    "rowRegion": row_region,
                    "tap": tap,
                    "nameText": nc["text"],
                    "nameScore": float(nc["score"]),
                    "nameMatchedName": nc["matchedName"],
                    "nameRegion": nr,
                    "npText": "",
                    "npScore": 0.0,
                    "npRegion": dict(nr),
                    "npMatchedName": "",
                }
            )
        rows.sort(key=lambda s: s["rowRegion"]["y"])
        _support_attach_score_anchors(store, img, rows, confirm_anchors)
        if include_support_details:
            details_ms += _support_add_details(
                ocr_service, store, img, rows, fragments, collect_timings=collect_timings
            )
        _support_finish_timings(diag, details_ms, collect_timings)
        return {"supports": rows, "diagnostics": diag}

    supports = _pair_candidates(name_cands, np_cands, pair_dy, list_region)
    _support_attach_score_anchors(store, img, supports, confirm_anchors)
    if include_support_details:
        details_ms += _support_add_details(
            ocr_service, store, img, supports, fragments, collect_timings=collect_timings
        )
    _support_finish_timings(diag, details_ms, collect_timings)
    return fallback_to_full_list({"supports": supports, "diagnostics": diag})


def _support_finish_timings(
    diag: dict, details_ms: float, collect_timings: bool
) -> None:
    if not collect_timings:
        return
    timings = diag.get("timings") or {}
    timings["detailsMs"] = round(details_ms, 1)
    diag["timings"] = timings


def _find_supports(
    ocr_service: OcrService,
    store: TemplateStore,
    img: np.ndarray,
    list_region: dict,
    expected_name: str,
    expected_np_names: list[str],
    name_threshold: float,
    np_threshold: float,
    pair_dy: float,
    include_support_details: bool = False,
    expected_names: Optional[list[str]] = None,
    excluded_names: Optional[list[str]] = None,
    require_np_match: bool = False,
    support_full_list_ocr_fallback: bool = False,
    _force_full_list_ocr: bool = False,
    match_any_servant: bool = False,
    collect_timings: bool = False,
) -> dict:
    """Timing wrapper around the recognition pipeline (debug-only totals)."""
    started = time.monotonic() if collect_timings else 0.0
    result = _find_supports_impl(
        ocr_service,
        store,
        img,
        list_region,
        expected_name,
        expected_np_names,
        name_threshold,
        np_threshold,
        pair_dy,
        include_support_details,
        expected_names,
        excluded_names,
        require_np_match,
        support_full_list_ocr_fallback,
        _force_full_list_ocr,
        match_any_servant,
        collect_timings,
    )
    if collect_timings:
        diagnostics = result.setdefault("diagnostics", {})
        timings = diagnostics.get("timings") or {}
        timings["totalMs"] = round((time.monotonic() - started) * 1000.0, 1)
        diagnostics["timings"] = timings
    return result


def _support_add_details(
    ocr_service: OcrService,
    store: TemplateStore,
    img: np.ndarray,
    rows: list[dict],
    fragments: list[dict],
    *,
    collect_timings: bool = False,
) -> float:
    """Read the per-row score/skill panel details.

    Returns the accumulated milliseconds so ``_find_supports`` can report the
    list's per-row cost breakdown when timing collection is enabled.
    """
    total_ms = 0.0
    for row in rows:
        started = time.monotonic() if collect_timings else 0.0
        row_region = row.get("rowRegion") or {}
        score_anchor = row.get("scoreAnchor")
        if score_anchor:
            row.update(_support_read_score_info(ocr_service, img, score_anchor))
        row["npLevel"] = _support_extract_np_level(fragments, row_region, str(row.get("npText", "")))
        row["servantLevel"] = _support_extract_servant_level(ocr_service, img, row_region)
        panel, skill_levels, append_levels, skill_diagnostics = (
            _support_extract_skill_details_with_diagnostics(store, img, row_region)
        )
        row["skillPanel"] = panel
        row["skillLevels"] = skill_levels
        row["appendSkillLevels"] = append_levels
        row["skillLevelDiagnostics"] = skill_diagnostics
        if collect_timings:
            elapsed_ms = (time.monotonic() - started) * 1000.0
            total_ms += elapsed_ms
            row["elapsedMs"] = round(elapsed_ms, 1)
    return total_ms

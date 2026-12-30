import hashlib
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
    _matches_catalog_name,
    _normalize_support_name_text,
    _pair_candidates,
    _score_fragments,
    _variant_evidence,
)
from mash_cv.support.pinned_assets import FaceScores, support_face_matches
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


def _name_only_row(candidate: dict, list_region: dict) -> dict:
    nr = candidate["region"]
    region = {
        "x": list_region["x"], "w": list_region["w"], "y": nr["y"],
        "h": max(nr["h"], SUPPORT_NAME_ONLY_ROW_H),
    }
    return {
        "rowRegion": region,
        "tap": {"x": region["x"] + region["w"] / 2, "y": region["y"] + region["h"] / 2},
        "nameText": candidate["text"],
        "nameScore": candidate["score"],
        "nameMatchedName": candidate["matchedName"],
        "nameRegion": nr,
        "npText": "",
        "npScore": 0.0,
        "npRegion": dict(nr),
        "npMatchedName": "",
    }


def _merge_support_rows(
    text_rows: list[dict],
    anchor_rows: list[dict],
    scores: dict[float, FaceScores],
    faces: dict,
    excluded_names: list[str],
    np_threshold: float,
    rejected: set[float],
) -> list[dict]:
    """Resolve each visible row once. Preserve text-only rows outside the button scan."""
    variant = faces.get("variant")
    # Old requests did not say whether a variant needed a text check.
    can_confirm = "competitorSizes" in faces or faces.get("sharedLabels", False)
    by_anchor = {}
    result = []
    for row in text_rows:
        anchor = row.get("scoreAnchor")
        if not anchor:
            # A shifted whole-list box can miss the button tolerance but still
            # be the very same OCR fragment projected onto a visible row.
            for visible in anchor_rows:
                same_name = visible["nameText"] and visible["nameRegion"] == row["nameRegion"]
                same_np = visible["npText"] and visible["npRegion"] == row["npRegion"]
                if same_name or same_np:
                    anchor = row["scoreAnchor"] = visible["scoreAnchor"]
                    break
        if anchor:
            by_anchor.setdefault(anchor["y"], row)
        elif not variant or _variant_evidence(row, variant, np_threshold) is True:
            result.append(row)

    for visible in anchor_rows:
        y = visible["scoreAnchor"]["y"]
        match = scores.get(y)
        paired = by_anchor.get(y)
        if y in rejected or (match and match.rejects_text_match):
            continue
        # The projected strips also retain text that failed OCR pairing, including
        # the full name of a rival and a sibling form's different Noble Phantasm.
        name = _normalize_support_name_text(visible["nameText"])
        if any(_matches_catalog_name(name, n) for n in excluded_names):
            rejected.add(y)
            continue
        confirmed = can_confirm and match and match.confirms_target
        candidate = paired or visible
        # A name-only fallback has blank NP fields. Preserve the actual strip
        # for portrait hits and use it to check for conflicting forms.
        if paired and not paired["npText"] and visible["npText"]:
            candidate = {**paired, **{k: visible[k] for k in ("npText", "npScore", "npRegion", "npMatchedName")}}
        if variant:
            evidence = _variant_evidence(candidate, variant, np_threshold)
            if evidence is False:
                rejected.add(y)
                continue
            if evidence is None:
                continue
        if confirmed:
            result.append(candidate)
        elif paired:
            result.append(paired)
    return sorted(result, key=lambda row: row["rowRegion"]["y"])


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
    match_any_servant: bool = False,
    support_faces: Optional[dict] = None,
) -> dict:
    """Identify support rows by portrait and same-row labels.

    Match name and NP fragments with their y-centers within ``pair_dy``
    of each other. Use clear portrait matches to resolve shared labels,
    including labels missed by OCR. Synthesized row bbox = union of the pair,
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

    faces = {} if match_any_servant else support_faces or {}
    scores = support_face_matches(img, confirm_anchors, faces) if faces else {}
    text_panels = [_support_text_panel_position(img, a["y"]) for a in confirm_anchors]
    rejected: set[float] = set()

    # Skip identity OCR only when every visible row is already resolved and
    # neither conflicting labels, selected forms nor filter details need text.
    portraits_only = (
        bool(confirm_anchors) and len(scores) == len(confirm_anchors)
        and "competitorSizes" in faces and not faces["competitorSizes"]
        and not (excluded_name_candidates or faces.get("variant") or include_support_details)
        and all(score.confirms_target for score in scores.values())
    )
    raw = []
    retry = False
    if not portraits_only:
        ocr = ocr_service.get_ocr()
        if ocr is None:
            return {"supports": [], "diagnostics": diag, "error": "RapidOCR not available"}
        raw = _support_recognize_anchor_rows(
            img, ocr, confirm_anchors, text_panels, crop_origin=(rx, ry), list_bottom=ry + rh,
        )
        if raw:
            retry = support_full_list_ocr_fallback and not match_any_servant
        else:
            # Missing buttons and layouts without usable strips still support full-list OCR.
            raw, _ = _support_full_list_ocr(ocr, crop)

    while True:
        name_cands, np_cands, fragments = _score_fragments(
            raw or [], (rx, ry), (w, h), expected_name_candidates, excluded_name_candidates,
            expected_np_names, name_threshold, np_threshold,
        )
        if match_any_servant:
            rows = _rows_from_anchors(confirm_anchors, text_panels, fragments, list_region) if raw else []
            _support_attach_score_anchors(store, img, rows, confirm_anchors)
            break

        rows = _pair_candidates(name_cands, np_cands, pair_dy, list_region)
        # A form with a distinct name but no unique NP (Olga) may inherit the
        # base NP. An NP on the next row must not suppress the full name here.
        variant = faces.get("variant") or {}
        name_identifies_form = variant.get("names") and not variant.get("npNames")
        if not require_np_match and (not np_cands or name_identifies_form):
            paired = [r["nameRegion"] for r in rows]
            rows.extend(_name_only_row(c, list_region) for c in name_cands if c["region"] not in paired)
            rows.sort(key=lambda r: r["rowRegion"]["y"])
        _support_attach_score_anchors(store, img, rows, confirm_anchors)
        if faces:
            visible = _rows_from_anchors(
                confirm_anchors, text_panels, fragments, list_region, use_ocr_scores=True,
            )
            rows = _merge_support_rows(rows, visible, scores, faces, excluded_name_candidates, np_threshold, rejected)
        if rows or not retry:
            # The warning describes the whole page. A form-specific name may
            # identify just one row even when another row has a matching NP.
            if not np_cands and any(row["nameRegion"] == row["npRegion"] for row in rows):
                diag["nameOnlyFallback"] = True
                diag["nameOnlyReason"] = "noNpExpected" if not expected_np_names else "noNpAboveThreshold"
            elif require_np_match and name_cands and not np_cands and not rows:
                diag["nameOnlyReason"] = "npMatchRequired"
            break
        retry = False
        raw, _ = _support_full_list_ocr(ocr, crop)

    diag["fragmentCount"] = len(fragments)
    for field, candidates in (("nameCandidates", name_cands), ("npCandidates", np_cands)):
        diag[field] = [{key: value for key, value in c.items() if key != "yc"} for c in candidates]
    diag["fragments"] = fragments
    if include_support_details:
        _support_add_details(ocr_service, store, img, rows, fragments)
    return {"supports": rows, "diagnostics": diag}


def _support_add_details(
    ocr_service: OcrService, store: TemplateStore, img: np.ndarray, rows: list[dict], fragments: list[dict]
) -> None:
    for row in rows:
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

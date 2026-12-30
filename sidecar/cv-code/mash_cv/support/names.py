import re
from difflib import SequenceMatcher
from typing import Optional

import numpy as np

from mash_cv.core.text import _fuzzy_score, _normalize_jp_text, _poly_to_norm_rect

# NP text sits on the lower line of a support row. This keeps servants whose
# display name equals their NP name from pairing the same OCR fragment with
# itself as both "name" and "NP".
SUPPORT_NP_BELOW_NAME_MIN_DY = 0.005


def _expected_names_or_single(expected_name: str, expected_names: Optional[list[str]]) -> list[str]:
    names: list[str] = []
    fallback = str(expected_name).strip()
    if fallback:
        names.append(fallback)
    for name in expected_names or []:
        text = str(name).strip()
        if text and text not in names:
            names.append(text)
    return names


def _best_fuzzy_name(text: str, expected_names: list[str]) -> tuple[float, str]:
    best_score = 0.0
    best_name = ""
    candidate = _normalize_support_name_text(text)
    for name in expected_names:
        score = 1.0 if _matches_catalog_name(candidate, name) else _fuzzy_score(candidate, name)
        if score > best_score:
            best_score = float(score)
            best_name = name
    return best_score, best_name


def _normalize_support_name_text(text: str) -> str:
    """Remove stable UI labels before matching a servant display name."""
    normalized = _normalize_jp_text(text)
    for prefix in ("从者", "從者", "サーヴァント"):
        if normalized.startswith(prefix):
            return normalized[len(prefix) :]
    return normalized


def _matches_catalog_name(normalized_text: str, catalog_name: str) -> bool:
    """Match the whole label, allowing OCR 一 or ー only at a catalog hyphen."""
    if not normalized_text:
        return False
    if normalized_text == _normalize_support_name_text(catalog_name):
        return True
    if "－" not in catalog_name and "-" not in catalog_name:
        return False
    if "一" not in normalized_text and "ー" not in normalized_text:
        return False
    # Split before normalization drops hyphens. Literal 一 and kana ー stay intact.
    parts = re.split("[-－]", catalog_name)
    pattern = "[一ー]?".join(re.escape(_normalize_jp_text(part)) for part in parts)
    return re.fullmatch(pattern, normalized_text) is not None


def _variant_evidence(row: dict, variant: dict, np_threshold: float) -> bool | None:
    """Only a distinctive label on this row can establish a selected battle form."""
    name = _normalize_support_name_text(row["nameText"])
    if any(_matches_catalog_name(name, n) for n in variant.get("excludedNames", [])):
        return False
    own_name = any(_matches_catalog_name(name, n) for n in variant.get("names", []))

    def np_score(field):
        return max((_fuzzy_score(row["npText"], n) for n in variant.get(field, [])), default=0.0)

    own_np, other_np = np_score("npNames"), np_score("excludedNpNames")
    if other_np >= np_threshold and other_np > own_np:
        return False
    if own_name or (own_np >= np_threshold and own_np > other_np):
        return True
    return None


def _name_matches_excluded_variant(
    text: str,
    matched_name: str,
    positive_score: float,
    excluded_names: list[str],
) -> tuple[bool, float, str]:
    """Reject text that identifies another servant or variant more strongly.

    Some servants share one collection id while their variants have
    different display names and skills. The ordinary sliding-window score
    intentionally accepts extra OCR text, but that also lets a short name
    such as ``Ｕ－オルガマリー`` match inside the longer sibling name
    ``オルガマリー・アニムスフィア``. Negative candidates preserve the
    tolerant OCR behavior while requiring evidence unique to the selected
    variant whenever the OCR fragment is common to both names.
    """
    if not excluded_names:
        return False, 0.0, ""

    excluded_score, excluded_name = _best_fuzzy_name(text, excluded_names)
    normalized_text = _normalize_support_name_text(text)
    normalized_match = _normalize_support_name_text(matched_name)
    if _matches_catalog_name(normalized_text, matched_name):
        return False, excluded_score, excluded_name
    if _matches_catalog_name(normalized_text, excluded_name):
        return True, excluded_score, excluded_name
    if normalized_text and normalized_text in normalized_match:
        for name in excluded_names:
            normalized_excluded = _normalize_support_name_text(name)
            if normalized_excluded != normalized_match and normalized_text in normalized_excluded:
                return True, excluded_score, name

    # A sliding window gives "BB" a perfect score even on "BB宇宙". Compare
    # whole labels for nested names so "BB宇" still favours the longer alias.
    other = _normalize_support_name_text(excluded_name)
    if other and normalized_match and (other in normalized_match or normalized_match in other):
        target_ratio = SequenceMatcher(None, normalized_text, normalized_match).ratio()
        other_ratio = SequenceMatcher(None, normalized_text, other).ratio()
        return other_ratio > target_ratio, excluded_score, excluded_name
    return excluded_score > positive_score + 1e-6, excluded_score, excluded_name


def _support_np_can_pair_with_name(name_cand: dict, np_cand: dict) -> bool:
    """Return whether an NP OCR fragment can belong to a name fragment's row."""
    nr = name_cand["region"]
    npr = np_cand["region"]
    same_box = (
        abs(nr["x"] - npr["x"]) < 1e-6
        and abs(nr["y"] - npr["y"]) < 1e-6
        and abs(nr["w"] - npr["w"]) < 1e-6
        and abs(nr["h"] - npr["h"]) < 1e-6
    )
    if same_box:
        return False
    return np_cand["yc"] > name_cand["yc"] + SUPPORT_NP_BELOW_NAME_MIN_DY


def _score_fragments(
    raw,
    origin: tuple[int, int],
    image_size: tuple[int, int],
    expected_name_candidates: list[str],
    excluded_name_candidates: list[str],
    expected_np_names: list[str],
    name_threshold: float,
    np_threshold: float,
) -> tuple[list[dict], list[dict], list[dict]]:
    rx, ry = origin
    w, h = image_size
    name_cands: list[dict] = []
    np_cands: list[dict] = []
    fragments: list[dict] = []
    for box, text, conf in raw:
        # Map crop-local polygon to full-image normalized rect.
        pts = np.asarray(box, dtype=np.float32) + np.array([rx, ry], dtype=np.float32)
        region = _poly_to_norm_rect(pts, w, h)

        ns, matched_name = _best_fuzzy_name(text, expected_name_candidates)
        is_excluded, excluded_score, excluded_name = _name_matches_excluded_variant(
            str(text),
            matched_name,
            ns,
            excluded_name_candidates,
        )
        if ns >= name_threshold and not is_excluded:
            name_cands.append(
                {
                    "text": str(text),
                    "score": float(ns),
                    "matchedName": matched_name,
                    "region": region,
                    "yc": region["y"] + region["h"] / 2.0,
                }
            )

        # Track the best NP fuzzy score for *every* fragment, not just
        # the ones above threshold. Sub-threshold scores are what the
        # debug UI renders to surface "OCR read this text and its best
        # NP match was 0.42 against '业已无法抵达的理想乡'" — the typical
        # smoking gun for bad mooncell translations vs. live game text.
        best_np_text: str = ""
        best_np_score: float = 0.0
        for npn in expected_np_names:
            if not npn:
                continue
            s = _fuzzy_score(text, npn)
            if s > best_np_score:
                best_np_score = float(s)
                best_np_text = npn
        if best_np_score >= np_threshold:
            np_cands.append(
                {
                    "text": str(text),
                    "score": best_np_score,
                    "matchedName": best_np_text,
                    "region": region,
                    "yc": region["y"] + region["h"] / 2.0,
                }
            )

        fragments.append(
            {
                "text": str(text),
                "region": region,
                "ocrConfidence": float(conf) if conf is not None else 0.0,
                "nameScore": float(ns),
                "matchedName": matched_name,
                "excludedNameScore": float(excluded_score),
                "excludedMatchedName": excluded_name,
                "excludedVariant": bool(is_excluded),
                "bestNpScore": float(best_np_score),
                "bestNpName": best_np_text,
            }
        )

    return name_cands, np_cands, fragments


def _pair_candidates(
    name_cands: list[dict],
    np_cands: list[dict],
    pair_dy: float,
    list_region: dict,
) -> list[dict]:
    # Greedy proximity pairing. Sort name candidates strongest-first so the
    # most confident name wins its NP if two names compete for the same one.
    name_cands_sorted = sorted(name_cands, key=lambda c: -c["score"])
    used_np: set[int] = set()
    supports: list[dict] = []
    for nc in name_cands_sorted:
        best_idx = -1
        best_dy = pair_dy
        best_score = -1.0
        for i, npc in enumerate(np_cands):
            if i in used_np:
                continue
            if not _support_np_can_pair_with_name(nc, npc):
                continue
            dy = abs(npc["yc"] - nc["yc"])
            if dy > pair_dy:
                continue
            # Prefer the closer fragment, breaking ties by NP score.
            if dy < best_dy - 1e-6 or (abs(dy - best_dy) <= 1e-6 and npc["score"] > best_score):
                best_idx = i
                best_dy = dy
                best_score = npc["score"]
        if best_idx < 0:
            continue
        npc = np_cands[best_idx]
        used_np.add(best_idx)

        # Synthesize the row bbox: union of the two fragment rects,
        # expanded horizontally to the full list_region width so the tap
        # point lands on the visual row, not just on the text.
        nr = nc["region"]
        npr = npc["region"]
        y0 = min(nr["y"], npr["y"])
        y1 = max(nr["y"] + nr["h"], npr["y"] + npr["h"])
        row_x = list_region["x"]
        row_w = list_region["w"]
        row_region = {
            "x": float(row_x),
            "y": float(y0),
            "w": float(row_w),
            "h": float(y1 - y0),
        }
        tap = {
            "x": float(row_x + row_w / 2.0),
            "y": float((y0 + y1) / 2.0),
        }
        supports.append(
            {
                "rowRegion": row_region,
                "tap": tap,
                "nameText": nc["text"],
                "nameScore": float(nc["score"]),
                "nameMatchedName": nc["matchedName"],
                "nameRegion": nr,
                "npText": npc["text"],
                "npScore": float(npc["score"]),
                "npRegion": npr,
                "npMatchedName": npc["matchedName"],
            }
        )

    # Stable order: top-down so the runner can pick "first visible match".
    supports.sort(key=lambda s: s["rowRegion"]["y"])
    return supports

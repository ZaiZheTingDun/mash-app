import re
import unicodedata
from typing import Optional

import numpy as np

from mash_cv.core.catalog import ServantCatalog
from mash_cv.core.config import ScreenConfig
from mash_cv.core.geometry import (
    DEFAULT_REGION,
    DIGIT_REFERENCE_HEIGHT,
    DIGIT_REFERENCE_WIDTH,
    _clamp_norm_rect,
)
from mash_cv.core.matching import (
    BOND_LEVEL_TEMPLATE_SCALES,
    _match_template_region_multiscale,
)
from mash_cv.core.resampling import (
    _crop_aligned_reference_region,
    _needs_low_resolution_compensation,
)
from mash_cv.core.sampling import _nms_candidates
from mash_cv.core.templates import TemplateStore
from mash_cv.core.text import _fuzzy_score, _ocr_region
from mash_cv.ocr.service import OcrService

BOND_LEVEL_UP_SCREEN = "BattleResultBondLevelUp"


BOND_LEVEL_DIGIT_TEMPLATE_PREFIX = "digit/digit_"


BOND_LEVEL_DIGIT_THRESHOLD = 0.85
BOND_LEVEL_DIGIT_SCORE_MARGIN = 0.12
BOND_LEVEL_DIGIT_MIN_HEIGHT = 0.04
BOND_LEVEL_SERVANT_MATCH_THRESHOLD = 0.72


def _bond_level_read_config(settings: ScreenConfig) -> Optional[dict]:
    screen = settings.config.get("screens", {}).get(BOND_LEVEL_UP_SCREEN)
    if not isinstance(screen, dict):
        return None
    read = screen.get("read")
    return read if isinstance(read, dict) else None


def _bond_search_image(img: np.ndarray, region: dict) -> tuple[np.ndarray, Optional[tuple[int, int]]]:
    if not _needs_low_resolution_compensation(img.shape[:2]):
        return img, None
    origin = (round(region["x"] * DIGIT_REFERENCE_WIDTH), round(region["y"] * DIGIT_REFERENCE_HEIGHT))
    return _crop_aligned_reference_region(img, region), origin


def _bond_level_digit_candidates(
    store: TemplateStore, img: np.ndarray, region: dict
) -> tuple[list[dict], list[int]]:
    refs: list[tuple[int, np.ndarray]] = []
    missing: list[int] = []
    for digit in range(10):
        tmpl = store.get_template(f"{BOND_LEVEL_DIGIT_TEMPLATE_PREFIX}{digit}")
        if tmpl is None:
            missing.append(digit)
        else:
            refs.append((digit, tmpl))
    if missing:
        return [], missing

    search_img, origin = _bond_search_image(img, region)
    candidates: list[dict] = []
    for digit, tmpl in refs:
        pending_regions = [region]
        while pending_regions:
            search_region = pending_regions.pop()
            match = _match_template_region_multiscale(
                search_img,
                tmpl,
                search_region,
                BOND_LEVEL_DIGIT_THRESHOLD,
                scales=BOND_LEVEL_TEMPLATE_SCALES,
                reference_origin=origin,
            )
            if not match["found"]:
                continue
            matched_region = match["region"]
            if float(matched_region["h"]) < BOND_LEVEL_DIGIT_MIN_HEIGHT:
                continue
            candidates.append(
                {
                    "digit": digit,
                    "score": float(match["score"]),
                    "x": float(matched_region["x"]),
                    "y": float(matched_region["y"]),
                    "w": float(matched_region["w"]),
                    "h": float(matched_region["h"]),
                    "region": matched_region,
                    "scale": float(match.get("scale", 1.0)),
                }
            )
            # Exclude this glyph and search both sides for repeated digits such as 11.
            left_width = float(matched_region["x"]) - float(search_region["x"])
            if left_width > 0:
                pending_regions.append({**search_region, "w": left_width})
            right_x = float(matched_region["x"]) + float(matched_region["w"])
            right_width = float(search_region["x"]) + float(search_region["w"]) - right_x
            if right_width > 0:
                pending_regions.append({**search_region, "x": right_x, "w": right_width})
    return candidates, []


def _read_bond_level_after(store: TemplateStore, img: np.ndarray, region: dict, debug: bool) -> dict:
    candidates, missing = _bond_level_digit_candidates(store, img, region)
    diag = {
        "region": dict(region),
        "missingDigitTemplates": missing,
        "candidates": candidates,
        "digits": [],
        "failReason": None,
    }
    if missing:
        diag["failReason"] = "missing_digit_templates"
        return {
            "found": False,
            "value": None,
            "score": 0.0,
            "failReason": diag["failReason"],
            **({"diagnostics": diag} if debug else {}),
        }
    if not candidates:
        diag["failReason"] = "no_digit_candidates"
        return {
            "found": False,
            "value": None,
            "score": 0.0,
            "failReason": diag["failReason"],
            **({"diagnostics": diag} if debug else {}),
        }

    kept = _nms_candidates(candidates, overlap_w=0.018, overlap_h=0.08)
    best_score = max(float(c["score"]) for c in kept)
    kept = [c for c in kept if float(c["score"]) >= best_score - BOND_LEVEL_DIGIT_SCORE_MARGIN]
    kept.sort(key=lambda c: float(c["x"]))
    diag["digits"] = [
        {"value": int(c["digit"]), "score": float(c["score"]), "region": c["region"]} for c in kept
    ]
    if not kept:
        diag["failReason"] = "no_digits_after_filter"
        return {
            "found": False,
            "value": None,
            "score": 0.0,
            "failReason": diag["failReason"],
            **({"diagnostics": diag} if debug else {}),
        }

    value = int("".join(str(int(c["digit"])) for c in kept))
    result = {
        "found": True,
        "value": value,
        "score": min(float(c["score"]) for c in kept),
    }
    if debug:
        result["diagnostics"] = diag
    return result


def _bond_normalize_text(text: str) -> str:
    text = unicodedata.normalize("NFKC", str(text))
    drop = " \t\n\r\u3000・·.,。、;:!?-_／/|()（）[]【】「」『』〔〕×xX+"
    return "".join(ch for ch in text if ch not in drop).lower()


def _ocr_rows(fragments: list[dict]) -> list[dict]:
    rows: list[dict] = []
    for frag in sorted(fragments, key=lambda f: (float(f["region"]["y"]), float(f["region"]["x"]))):
        region = frag.get("region") or {}
        cy = float(region.get("y", 0.0)) + float(region.get("h", 0.0)) / 2.0
        row = next((r for r in rows if abs(float(r["cy"]) - cy) <= 0.03), None)
        if row is None:
            row = {"cy": cy, "fragments": []}
            rows.append(row)
        row["fragments"].append(frag)
        row["cy"] = sum(
            float(f["region"]["y"]) + float(f["region"]["h"]) / 2.0 for f in row["fragments"]
        ) / len(row["fragments"])
    for row in rows:
        row["fragments"].sort(key=lambda f: float(f["region"]["x"]))
        row["text"] = "".join(str(f.get("text", "")) for f in row["fragments"])
        row["confidence"] = min((float(f.get("ocrConfidence", 0.0)) for f in row["fragments"]), default=0.0)
    return rows


def _row_matches_keyword(row_text: str, keywords: list[str]) -> bool:
    normalized = _bond_normalize_text(row_text)
    for keyword in keywords:
        key = _bond_normalize_text(keyword)
        if key and (key in normalized or _fuzzy_score(normalized, key) >= 0.72):
            return True
    return False


def _extract_bond_servant_name(row_text: str, keywords: list[str]) -> str:
    text = unicodedata.normalize("NFKC", str(row_text))
    for keyword in keywords:
        text = text.replace(unicodedata.normalize("NFKC", keyword), "")
    # The overlay is translucent, so the result page behind it can leak into the
    # end of the row. Left in, it would match a shorter name of another servant.
    text = re.sub(r"[xX×]\s*\d+.*$", "", text)
    text = re.sub(r"(?:获得|獲得|取得).*$", "", text)
    text = re.sub(r"サーヴァントコイ[ン]?|从者币", "", text)
    text = text.strip(" \t\n\r()（）[]【】「」『』")
    return text.strip()


def _best_servant_match(catalogs: ServantCatalog, candidate_text: str, name_field: str) -> dict:
    catalog = catalogs.load_servant_catalog()
    best = {"name": "", "id": None, "collectionNo": None, "score": 0.0}
    candidate = _bond_normalize_text(candidate_text)
    if not candidate:
        return best
    for servant in catalog:
        if not isinstance(servant, dict):
            continue
        name = servant.get(name_field)
        if not name and name_field == "nameCN":
            name = servant.get("nameCNServer")
        if not name:
            continue
        normalized_name = _bond_normalize_text(str(name))
        score = _fuzzy_score(candidate, normalized_name)
        # A substring can also score 1.0. Prefer a complete exact name over
        # an earlier catalog entry for a shorter servant variant.
        if candidate == normalized_name:
            return {
                "name": str(name),
                "id": servant.get("id"),
                "collectionNo": servant.get("collectionNo"),
                "score": 1.0,
            }
        if score > float(best["score"]):
            best = {
                "name": str(name),
                "id": servant.get("id"),
                "collectionNo": servant.get("collectionNo"),
                "score": float(score),
            }
    return best


def _servants_named(catalogs: ServantCatalog, name: str, name_field: str) -> list[int]:
    """Every servant the coin row can mean: it omits the class, and many share a name."""
    wanted = _bond_normalize_text(name)
    return [
        int(servant["collectionNo"])
        for servant in catalogs.load_servant_catalog()
        if isinstance(servant, dict)
        and servant.get("collectionNo") is not None
        and _bond_normalize_text(
            str(servant.get(name_field) or (name_field == "nameCN" and servant.get("nameCNServer")) or "")
        )
        == wanted
    ]


def _read_bond_level_up(
    catalogs: ServantCatalog,
    ocr_service: OcrService,
    settings: ScreenConfig,
    store: TemplateStore,
    img: np.ndarray,
    debug: bool = False,
) -> dict:
    read = _bond_level_read_config(settings)
    diag: dict = {"failReason": None}
    if read is None:
        return {"ok": False, "reason": "missing_read_config", **({"diagnostics": diag} if debug else {})}

    anchor_cfg = read.get("anchor") or {}
    anchor_key = str(anchor_cfg.get("template", ""))
    anchor_tmpl = store.get_template(anchor_key)
    anchor_region = anchor_cfg.get("region", DEFAULT_REGION)
    anchor_img, origin = _bond_search_image(img, anchor_region)
    anchor = _match_template_region_multiscale(
        anchor_img,
        anchor_tmpl,
        anchor_region,
        float(anchor_cfg.get("threshold", 0.9)),
        reference_origin=origin,
    )
    diag["anchor"] = anchor
    if not anchor.get("found"):
        diag["failReason"] = "anchor_not_found"
        return {"ok": False, "reason": diag["failReason"], **({"diagnostics": diag} if debug else {})}

    after_cfg = read.get("afterLevelRegion") or {}
    after_region = _clamp_norm_rect(
        {
            "x": float(after_cfg.get("x", 0.84)),
            "y": float(anchor["y"]) + float(after_cfg.get("yOffsetFromAnchor", -0.065)),
            "w": float(after_cfg.get("w", 0.073)),
            "h": float(after_cfg.get("h", 0.13)),
        }
    )
    level = _read_bond_level_after(store, img, after_region, debug)
    diag["afterLevelRegion"] = after_region
    if debug and "diagnostics" in level:
        diag["bondLevelAfter"] = level["diagnostics"]
    if not level.get("found"):
        diag["failReason"] = "bond_level_not_found"
        return {"ok": False, "reason": diag["failReason"], **({"diagnostics": diag} if debug else {})}

    # The level itself is the only datum required to apply the max-level
    # stopping rule. Name OCR is useful context for logs/debugging but must
    # not turn a correctly read level into a failed result: coin rows can be
    # absent while their reveal animation is still running.
    out = {
        "ok": True,
        "bondLevelAfter": int(level["value"]),
        "confidence": {
            "anchor": float(anchor["score"]),
            "bondLevelAfter": float(level["score"]),
        },
    }

    ocr = _ocr_region(ocr_service, img, read.get("servantOcrRegion", DEFAULT_REGION))
    diag["ocr"] = ocr
    keywords = [str(k) for k in read.get("servantCoinKeywords", []) if k]
    name_field = str(read.get("servantNameField", "nameJP"))
    rows = _ocr_rows(ocr.get("fragments", []))
    diag["ocrRows"] = rows
    coin_rows = [row for row in rows if _row_matches_keyword(str(row.get("text", "")), keywords)]
    if not coin_rows:
        diag["servantReadReason"] = "servant_coin_row_not_found"
        if debug:
            out["diagnostics"] = diag
        return out

    best_candidate: Optional[dict] = None
    for row in coin_rows:
        raw_name = _extract_bond_servant_name(str(row.get("text", "")), keywords)
        match = _best_servant_match(catalogs, raw_name, name_field)
        candidate = {
            "rowText": row.get("text", ""),
            "rawName": raw_name,
            "ocrConfidence": float(row.get("confidence", 0.0)),
            "match": match,
        }
        if best_candidate is None or float(match["score"]) > float(best_candidate["match"]["score"]):
            best_candidate = candidate
    diag["servantCandidates"] = [best_candidate] if best_candidate else []
    if best_candidate is None or float(best_candidate["match"]["score"]) < BOND_LEVEL_SERVANT_MATCH_THRESHOLD:
        diag["servantReadReason"] = "servant_match_low_confidence"
        if debug:
            out["diagnostics"] = diag
        return out

    match = best_candidate["match"]
    out.update(
        {
            "servantName": best_candidate["rawName"],
            "servantNameMatched": match["name"],
            "servantId": match["id"],
            "servantCollectionNo": match["collectionNo"],
            "servantCollectionNos": _servants_named(catalogs, match["name"], name_field),
            "servantMatchScore": float(match["score"]),
        }
    )
    out["confidence"]["servantOcr"] = float(best_candidate["ocrConfidence"])
    if debug:
        out["diagnostics"] = diag
    return out

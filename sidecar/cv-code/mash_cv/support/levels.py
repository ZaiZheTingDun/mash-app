import re
import unicodedata
from typing import Any, Optional

import numpy as np

from mash_cv.ocr.service import OcrService

# The servant's current level is rendered above the portrait, to the left of
# the name/NP strips. The y-position is derived from the matched name row so
# it remains valid after scrolling.
SUPPORT_ROW_LEVEL_REGION_X = 0.030
SUPPORT_ROW_LEVEL_REGION_Y_OFFSET = -0.140
SUPPORT_ROW_LEVEL_REGION_W = 0.140
SUPPORT_ROW_LEVEL_REGION_H = 0.125
SUPPORT_SERVANT_LEVEL_MAX = 120


def _support_parse_np_level_text(text: str) -> Optional[int]:
    normalized = unicodedata.normalize("NFKC", text)
    m = re.search(r"等级\s*([1-5])", normalized)
    if not m:
        # JP renders NP levels as ``Lv.5``. Whole-list OCR may lose the
        # narrow ``v``, read it as ``y``, or turn the dot into a comma.
        # Accept those observed variants while requiring a level prefix
        # and a final single digit (apart from NP-strength decorations).
        m = re.search(
            r"L\s*(?:[VY]\s*)?[.,]?\s*([1-5])(?=\D*$)",
            normalized,
            flags=re.IGNORECASE,
        )
    if m:
        return int(m.group(1))
    return None


def _support_parse_servant_level_text(text: str) -> Optional[int]:
    """Read the current level from ``Lv.120/120`` or ``等级120/120`` text.

    The crop is dedicated to the portrait's level label, so accepting the
    slash-less ``120`` fallback helps with OCR that drops ``Lv`` while the
    range guard prevents unrelated large numbers from becoming levels.
    """
    normalized = unicodedata.normalize("NFKC", str(text))
    match = re.search(
        r"(?:等级|L(?:V)?)\s*\.?\s*(\d{1,3})(?:\s*/\s*\d{1,3})?",
        normalized,
        flags=re.IGNORECASE,
    )
    if not match:
        # The recognition-only model can drop the leading ``等级``/``Lv`` glyph
        # (e.g. ``级100/100``). Chinese labels and digits are both word
        # characters, so use digit boundaries to avoid matching a longer
        # number (``2120/120`` -> None instead of ``120/120``).
        match = re.search(r"(?<!\d)(\d{1,3})\s*/\s*\d{1,3}(?!\d)", normalized)
    if not match:
        match = re.fullmatch(r"\s*(\d{1,3})\s*", normalized)
    if not match:
        return None
    level = int(match.group(1))
    return level if 1 <= level <= SUPPORT_SERVANT_LEVEL_MAX else None


# Tight single-line band around the CN/JP level label (`等级100/100`), measured
# relative to the row's top edge on both servers' support lists. Reading only
# this crop with the recognition-only model costs ~20 ms per row instead of the
# ~540 ms full detector pass.
SUPPORT_ROW_LEVEL_TIGHT_X = 0.055
SUPPORT_ROW_LEVEL_TIGHT_DY = -0.115
SUPPORT_ROW_LEVEL_TIGHT_W = 0.115
SUPPORT_ROW_LEVEL_TIGHT_H = 0.072


def _support_level_candidates(results: Any) -> list[tuple[float, int]]:
    candidates: list[tuple[float, int]] = []
    for result in results or []:
        if len(result) >= 3:
            text, confidence = str(result[1]), float(result[2] or 0.0)
        elif len(result) == 2:
            text, confidence = str(result[0]), float(result[1] or 0.0)
        else:
            continue
        level = _support_parse_servant_level_text(text)
        if level is not None:
            candidates.append((confidence, level))
    return candidates


def _support_extract_servant_level(
    ocr_service: OcrService, img: np.ndarray, row_region: dict
) -> Optional[int]:
    """Read the level label above the portrait for one matched support row."""
    ocr = ocr_service.get_ocr()
    if ocr is None:
        return None
    h, w = img.shape[:2]
    row_y = float(row_region.get("y", 0.0))

    def crop_of(x: float, y: float, cw: float, ch: float) -> Optional[np.ndarray]:
        x0 = max(0, int(round(x * w)))
        y0 = max(0, int(round(y * h)))
        x1 = min(w, int(round((x + cw) * w)))
        y1 = min(h, int(round((y + ch) * h)))
        if x1 <= x0 or y1 <= y0:
            return None
        crop = img[y0:y1, x0:x1]
        return crop if crop.size else None

    recognizer = getattr(ocr, "text_recognizer", None)
    if callable(recognizer):
        tight = crop_of(
            SUPPORT_ROW_LEVEL_TIGHT_X,
            row_y + SUPPORT_ROW_LEVEL_TIGHT_DY,
            SUPPORT_ROW_LEVEL_TIGHT_W,
            SUPPORT_ROW_LEVEL_TIGHT_H,
        )
        if tight is not None:
            try:
                results, _elapsed = recognizer([tight])
            except Exception:  # noqa: BLE001 - fall through to the full OCR
                results = []
            candidates = _support_level_candidates(results)
            if candidates:
                return max(candidates, key=lambda item: item[0])[1]

    # Fallback for locales/layouts where the tight crop misses the label (or an
    # OCR backend without a recognition-only entry point).
    crop = crop_of(
        SUPPORT_ROW_LEVEL_REGION_X,
        row_y + SUPPORT_ROW_LEVEL_REGION_Y_OFFSET,
        SUPPORT_ROW_LEVEL_REGION_W,
        SUPPORT_ROW_LEVEL_REGION_H,
    )
    if crop is None:
        return None
    try:
        results, _elapsed = ocr(crop)
    except Exception:  # noqa: BLE001 - level OCR is an optional filter detail
        return None
    candidates = _support_level_candidates(results)
    if not candidates:
        return None
    return max(candidates, key=lambda item: item[0])[1]


def _support_extract_np_level(fragments: list[dict], row_region: dict, np_text: str = "") -> Optional[int]:
    from_np_text = _support_parse_np_level_text(np_text)
    if from_np_text is not None:
        return from_np_text
    y0 = float(row_region["y"]) - 0.02
    y1 = float(row_region["y"]) + float(row_region["h"]) + 0.04
    for fragment in fragments:
        region = fragment.get("region") or {}
        yc = float(region.get("y", 0.0)) + float(region.get("h", 0.0)) / 2.0
        if yc < y0 or yc > y1:
            continue
        text = str(fragment.get("text", ""))
        level = _support_parse_np_level_text(text)
        if level is not None:
            return level
    return None

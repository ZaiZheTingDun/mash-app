from typing import Optional

import cv2
import numpy as np

from mash_cv.core.geometry import (
    DIGIT_REFERENCE_HEIGHT,
    DIGIT_REFERENCE_WIDTH,
    _norm_rect_from_px,
)
from mash_cv.core.resampling import _needs_low_resolution_compensation
from mash_cv.core.templates import TemplateStore
from mash_cv.digits.settings import _digit_template_key

LEVEL_DIGIT_TEMPLATE_PREFIX = "digit_v2/digit_"


LEVEL_DIGIT_TEMPLATE_SUFFIX = "_v2"


LEVEL_DIGIT_BRIGHT_THRESHOLD = 220
LEVEL_DIGIT_MIN_COMPONENT_AREA = 80
LEVEL_DIGIT_MIN_SCORE = 0.30
LEVEL_DIGIT_SEPARATOR_GAP_RATIO = 0.6


def _load_digit_template_masks(
    store: TemplateStore, prefix: str, suffix: str
) -> tuple[list[tuple[int, np.ndarray]], list[int]]:
    loaded: list[tuple[int, np.ndarray]] = []
    missing: list[int] = []
    for digit in range(10):
        tmpl = store.get_template(_digit_template_key(digit, prefix, suffix))
        _, mask = cv2.threshold(tmpl, 10, 255, cv2.THRESH_BINARY)
        if mask.size == 0:
            missing.append(digit)
            continue
        loaded.append((digit, mask))
    return loaded, missing


def _classify_digit_glyph(
    glyph: np.ndarray, refs: list[tuple[int, np.ndarray]]
) -> tuple[Optional[int], float]:
    best_digit: Optional[int] = None
    best_score = 0.0
    for digit, ref in refs:
        resized = cv2.resize(glyph, (ref.shape[1], ref.shape[0]), interpolation=cv2.INTER_AREA)
        _, resized = cv2.threshold(resized, 127, 255, cv2.THRESH_BINARY)
        inter = np.logical_and(resized > 0, ref > 0).sum()
        union = np.logical_or(resized > 0, ref > 0).sum()
        score = float(inter / union) if union else 0.0
        if score > best_score:
            best_digit = digit
            best_score = score
    return best_digit, best_score


def _read_level_digits(
    store: TemplateStore,
    img: np.ndarray,
    region: dict,
    debug: bool = False,
    *,
    prefix: str = LEVEL_DIGIT_TEMPLATE_PREFIX,
    suffix: str = LEVEL_DIGIT_TEMPLATE_SUFFIX,
    bright_threshold: int = LEVEL_DIGIT_BRIGHT_THRESHOLD,
    min_score: float = LEVEL_DIGIT_MIN_SCORE,
) -> dict:
    """Read a ``current/max`` level pair using segmented digit templates.

    The level glyphs are white digits with a dark outline on a pale panel.
    Direct grayscale template matching is brittle because the bundled v2
    templates contain only the white digit body. This reader therefore
    thresholds the bright digit fill inside a tight ROI, segments components,
    maps each component to ``digit_v2/digit_0_v2``..``digit_v2/digit_9_v2``
    by binary IoU, and splits the surviving digits at the slash gap.
    """

    diag: dict = {
        "region": dict(region),
        "templatePrefix": prefix,
        "templateSuffix": suffix,
        "brightThreshold": int(bright_threshold),
        "minScore": float(min_score),
        "missingDigitTemplates": [],
        "components": [],
        "digits": [],
        "splitAt": None,
        "bestGap": 0.0,
        "avgWidth": 0.0,
        "failReason": None,
    }

    def _wrap(
        found: bool, current=None, max_level=None, text: str = "", *, fail: Optional[str] = None
    ) -> dict:
        if fail is not None:
            diag["failReason"] = fail
        out: dict = {
            "found": bool(found),
            "current": current,
            "max": max_level,
            "text": text,
        }
        if fail is not None:
            out["failReason"] = fail
        if debug:
            out["diagnostics"] = diag
        return out

    refs, missing = _load_digit_template_masks(store, prefix, suffix)
    diag["missingDigitTemplates"] = missing
    if missing:
        return _wrap(False, fail="missing_digit_templates")

    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    roi = img[ry : ry + rh, rx : rx + rw]
    if roi.size == 0:
        return _wrap(False, fail="empty_region")

    if _needs_low_resolution_compensation(img.shape[:2]):
        # Component limits and digit masks were calibrated on 1080p glyphs.
        # Keep the original normalized origin and extent for diagnostics.
        size = (
            max(1, round(rw * DIGIT_REFERENCE_WIDTH / w)),
            max(1, round(rh * DIGIT_REFERENCE_HEIGHT / h)),
        )
        roi = cv2.resize(roi, size, interpolation=cv2.INTER_CUBIC)
    crop_h, crop_w = roi.shape[:2]
    source_per_x, source_per_y = rw / crop_w, rh / crop_h

    gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    mask = cv2.inRange(gray, int(bright_threshold), 255)
    count, _labels, stats, _centroids = cv2.connectedComponentsWithStats(mask, 8)

    candidates: list[dict] = []
    for idx in range(1, count):
        x, y, cw, ch, area = [int(v) for v in stats[idx]]
        if area < LEVEL_DIGIT_MIN_COMPONENT_AREA:
            continue
        if cw < 8 or cw > max(48, int(crop_w * 0.25)):
            continue
        if ch < 24 or ch > max(72, int(crop_h * 0.9)):
            continue
        # Slash fragments are much thinner and score poorly against all digit
        # refs; keep them in diagnostics but not in the digit stream.
        glyph = mask[y : y + ch, x : x + cw]
        digit, score = _classify_digit_glyph(glyph, refs)
        digit_region = _norm_rect_from_px(
            rx + x * source_per_x,
            ry + y * source_per_y,
            cw * source_per_x,
            ch * source_per_y,
            w,
            h,
        )
        comp = {
            **digit_region,
            "area": area,
            "digit": digit,
            "score": float(score),
        }
        diag["components"].append(comp)
        if digit is None or score < min_score:
            continue
        candidates.append(
            {
                "digit": int(digit),
                "score": float(score),
                "x": x,
                "y": y,
                "w": cw,
                "h": ch,
                "region": digit_region,
            }
        )

    if not candidates:
        return _wrap(False, fail="no_digit_candidates")

    candidates.sort(key=lambda c: -float(c["score"]))
    kept: list[dict] = []
    for cand in candidates:
        cx = float(cand["x"]) + float(cand["w"]) / 2.0
        cy = float(cand["y"]) + float(cand["h"]) / 2.0
        if any(
            abs(cx - (float(k["x"]) + float(k["w"]) / 2.0)) < max(float(cand["w"]), float(k["w"])) * 0.55
            and abs(cy - (float(k["y"]) + float(k["h"]) / 2.0)) < max(float(cand["h"]), float(k["h"])) * 0.65
            for k in kept
        ):
            continue
        kept.append(cand)
    kept.sort(key=lambda c: int(c["x"]))
    diag["digits"] = [
        {
            "value": int(c["digit"]),
            "score": float(c["score"]),
            "region": c["region"],
        }
        for c in kept
    ]

    if len(kept) < 2:
        return _wrap(False, fail="fewer_than_two_digits")

    avg_w = sum(float(c["w"]) for c in kept) / len(kept)
    diag["avgWidth"] = float(avg_w)
    best_gap = 0.0
    split_at = -1
    for i in range(len(kept) - 1):
        gap = float(kept[i + 1]["x"]) - (float(kept[i]["x"]) + float(kept[i]["w"]))
        if gap > best_gap:
            best_gap = gap
            split_at = i + 1
    diag["bestGap"] = float(best_gap)
    diag["splitAt"] = int(split_at) if split_at >= 1 else None
    if split_at < 1 or best_gap < avg_w * LEVEL_DIGIT_SEPARATOR_GAP_RATIO:
        return _wrap(False, fail="no_separator_gap")

    left = kept[:split_at]
    right = kept[split_at:]
    if not left or not right:
        return _wrap(False, fail="empty_side")

    try:
        current = int("".join(str(c["digit"]) for c in left))
        max_level = int("".join(str(c["digit"]) for c in right))
    except ValueError:
        return _wrap(False, fail="parse_error")
    return _wrap(True, current, max_level, f"{current}/{max_level}")


def _read_integer_digits(
    store: TemplateStore,
    img: np.ndarray,
    region: dict,
    *,
    prefix: str = LEVEL_DIGIT_TEMPLATE_PREFIX,
    suffix: str = LEVEL_DIGIT_TEMPLATE_SUFFIX,
    bright_threshold: int = LEVEL_DIGIT_BRIGHT_THRESHOLD,
    min_score: float = LEVEL_DIGIT_MIN_SCORE,
) -> Optional[int]:
    """Read a small integer from a tight digit ROI.

    Used for support skill levels, where the game renders only ``1``..``10``
    on top of the skill icon rather than a ``current/max`` pair.
    """
    refs, missing = _load_digit_template_masks(store, prefix, suffix)
    if missing:
        refs, missing = _load_digit_template_masks(store, "digit/digit_", "")
        if missing:
            return None
    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    roi = img[ry : ry + rh, rx : rx + rw]
    if roi.size == 0:
        return None

    gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    mask = cv2.inRange(gray, int(bright_threshold), 255)
    count, _labels, stats, _centroids = cv2.connectedComponentsWithStats(mask, 8)
    candidates: list[dict] = []
    for idx in range(1, count):
        x, y, cw, ch, area = [int(v) for v in stats[idx]]
        if area < max(16, int(rw * rh * 0.01)):
            continue
        if cw < 3 or ch < 8:
            continue
        glyph = mask[y : y + ch, x : x + cw]
        digit, score = _classify_digit_glyph(glyph, refs)
        if digit is None or score < min_score:
            continue
        candidates.append({"digit": int(digit), "score": float(score), "x": x, "w": cw})

    if not candidates:
        return None
    candidates.sort(key=lambda c: -float(c["score"]))
    kept: list[dict] = []
    for cand in candidates:
        cx = float(cand["x"]) + float(cand["w"]) / 2.0
        if any(
            abs(cx - (float(k["x"]) + float(k["w"]) / 2.0)) < max(float(cand["w"]), float(k["w"])) * 0.6
            for k in kept
        ):
            continue
        kept.append(cand)
    kept.sort(key=lambda c: int(c["x"]))
    try:
        value = int("".join(str(c["digit"]) for c in kept))
    except ValueError:
        return None
    if value < 1 or value > 10:
        return None
    return value

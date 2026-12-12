from typing import Optional

import cv2
import numpy as np

from mash_cv.core.resampling import _needs_low_resolution_compensation
from mash_cv.core.templates import TemplateStore
from mash_cv.digits.settings import _digit_template_key
from mash_cv.support.anchors import _support_find_skill_slots
from mash_cv.support.crop import _support_crop

SUPPORT_SKILL_LEVEL_MIN_SCORE = 0.34
SUPPORT_SKILL_LEVEL_TEN_MIN_SCORE = 0.56
SUPPORT_SKILL_LEVEL_DEDICATED_MIN_SCORE = 0.62
SUPPORT_SKILL_LEVEL_DEDICATED_MIN_MARGIN = 0.06
SUPPORT_SKILL_LEVEL_ZERO_MIN_SCORE = 0.70
SUPPORT_SKILL_LEVEL_GENERIC_MIN_MARGIN = 0.12
SUPPORT_SKILL_LEVEL_ZERO_ROI = {"x": 0.323, "y": 0.431, "w": 0.431, "h": 0.569}


SUPPORT_SKILL_LEVEL_ZERO_WIDE_ROI = {"x": 0.25, "y": 0.431, "w": 0.55, "h": 0.569}


SUPPORT_SKILL_LEVEL_DIGIT_ROI = {"x": 0.015, "y": 0.462, "w": 0.446, "h": 0.538}


def _support_level_template_refs(store: TemplateStore) -> list[tuple[int, np.ndarray]]:
    refs: list[tuple[int, np.ndarray]] = []
    for digit in range(1, 10):
        tmpl = store.get_template(_digit_template_key(digit, "digit/digit_", ""))
        _, mask = cv2.threshold(tmpl, 180, 255, cv2.THRESH_BINARY)
        refs.append((digit, mask))
    return refs


def _support_dedicated_level_template_refs(store: TemplateStore) -> list[tuple[int, np.ndarray]]:
    refs: list[tuple[int, np.ndarray]] = []
    for level in range(1, 10):
        tmpl = store.get_template(f"digit-type-3/{level}")
        if len(tmpl.shape) == 3:
            tmpl = cv2.cvtColor(tmpl, cv2.COLOR_BGR2GRAY)
        _, mask = cv2.threshold(tmpl, 180, 255, cv2.THRESH_BINARY)
        refs.append((level, mask))
    return refs


def _support_dedicated_digit_template(store: TemplateStore, digit: int) -> Optional[np.ndarray]:
    tmpl = store.get_template(f"digit-type-3/{digit}")
    if len(tmpl.shape) == 3:
        tmpl = cv2.cvtColor(tmpl, cv2.COLOR_BGR2GRAY)
    _, mask = cv2.threshold(tmpl, 180, 255, cv2.THRESH_BINARY)
    return mask


def _support_digit_template_mask(store: TemplateStore, digit: int) -> Optional[np.ndarray]:
    tmpl = store.get_template(_digit_template_key(digit, "digit/digit_", ""))
    _, mask = cv2.threshold(tmpl, 180, 255, cv2.THRESH_BINARY)
    return mask


def _support_template_match_score(glyph: np.ndarray, ref: np.ndarray) -> float:
    best_score = 0.0
    for scale in np.linspace(0.35, 1.25, 19):
        tw = max(3, int(round(ref.shape[1] * scale)))
        th = max(6, int(round(ref.shape[0] * scale)))
        if tw > glyph.shape[1] or th > glyph.shape[0]:
            continue
        resized = cv2.resize(ref, (tw, th), interpolation=cv2.INTER_AREA)
        score = float(cv2.matchTemplate(glyph, resized, cv2.TM_CCOEFF_NORMED).max())
        if score > best_score:
            best_score = score
    return best_score


def _support_skill_level_glyph(
    icon: np.ndarray, roi: dict = SUPPORT_SKILL_LEVEL_DIGIT_ROI
) -> Optional[np.ndarray]:
    if icon.size == 0:
        return None
    ih, iw = icon.shape[:2]
    x0 = max(0, int(round(roi["x"] * iw)))
    y0 = max(0, int(round(roi["y"] * ih)))
    x1 = min(iw, int(round((roi["x"] + roi["w"]) * iw)))
    y1 = min(ih, int(round((roi["y"] + roi["h"]) * ih)))
    if x1 <= x0 or y1 <= y0:
        return None
    crop = icon[y0:y1, x0:x1]
    hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
    mask = ((hsv[:, :, 1] < 95) & (hsv[:, :, 2] > 150)).astype("uint8") * 255
    ys, xs = np.where(mask > 0)
    if len(xs) == 0:
        return None
    return mask[
        max(0, int(ys.min()) - 1) : min(mask.shape[0], int(ys.max()) + 2),
        max(0, int(xs.min()) - 1) : min(mask.shape[1], int(xs.max()) + 2),
    ]


def _support_match_level_refs(
    glyph: np.ndarray, refs: list[tuple[int, np.ndarray]]
) -> tuple[Optional[int], float, float]:
    best_level: Optional[int] = None
    best_score = 0.0
    second_score = 0.0
    for level, ref in refs:
        score = _support_template_match_score(glyph, ref)
        if score > best_score:
            second_score = best_score
            best_level = level
            best_score = score
        elif score > second_score:
            second_score = score
    return best_level, float(best_score), float(second_score)


def _support_ten_template_score(store: TemplateStore, glyph: np.ndarray) -> float:
    one = _support_digit_template_mask(store, 1)
    zero = _support_digit_template_mask(store, 0)
    if one is None or zero is None:
        return 0.0
    h = max(one.shape[0], zero.shape[0])
    one = cv2.resize(one, (one.shape[1], h), interpolation=cv2.INTER_NEAREST)
    zero = cv2.resize(zero, (zero.shape[1], h), interpolation=cv2.INTER_NEAREST)
    best_score = 0.0
    for gap in range(0, 11):
        ref = np.concatenate([one, np.zeros((h, gap), dtype="uint8"), zero], axis=1)
        best_score = max(best_score, _support_template_match_score(glyph, ref))
    return best_score


def _support_has_zero_component(mask: np.ndarray) -> bool:
    count, _labels, stats, _centroids = cv2.connectedComponentsWithStats(mask, 8)
    min_x = mask.shape[1] * 0.32
    min_w = mask.shape[1] * 0.10
    min_h = mask.shape[0] * 0.22
    for idx in range(1, count):
        x, _y, w, h, area = [int(v) for v in stats[idx]]
        if x >= min_x and w >= min_w and h >= min_h and area >= 24:
            return True
    return False


def _read_support_skill_level_info_from_icon(store: TemplateStore, icon: np.ndarray) -> dict:
    info = {"level": None, "score": 0.0, "source": ""}
    if icon.size == 0:
        return info

    glyph = _support_skill_level_glyph(icon, SUPPORT_SKILL_LEVEL_DIGIT_ROI)
    dedicated_refs = _support_dedicated_level_template_refs(store)

    zero_ref = _support_dedicated_digit_template(store, 0)
    zero_glyphs = [
        _support_skill_level_glyph(icon, SUPPORT_SKILL_LEVEL_ZERO_ROI),
        _support_skill_level_glyph(icon, SUPPORT_SKILL_LEVEL_ZERO_WIDE_ROI),
    ]
    if zero_ref is not None and dedicated_refs and glyph is not None:
        zero_score = max(
            (
                _support_template_match_score(zero_glyph, zero_ref)
                for zero_glyph in zero_glyphs
                if zero_glyph is not None
            ),
            default=0.0,
        )
        level, score, second_score = _support_match_level_refs(glyph, dedicated_refs)
        if (
            zero_score >= SUPPORT_SKILL_LEVEL_ZERO_MIN_SCORE
            and level == 1
            and score >= SUPPORT_SKILL_LEVEL_DEDICATED_MIN_SCORE
            and score - second_score >= SUPPORT_SKILL_LEVEL_DEDICATED_MIN_MARGIN
        ):
            return {"level": 10, "score": float(zero_score), "source": "support_template10"}

    if glyph is None:
        return info

    if dedicated_refs:
        level, score, second_score = _support_match_level_refs(glyph, dedicated_refs)
        if (
            level is not None
            and score >= SUPPORT_SKILL_LEVEL_DEDICATED_MIN_SCORE
            and score - second_score >= SUPPORT_SKILL_LEVEL_DEDICATED_MIN_MARGIN
        ):
            return {"level": level, "score": float(score), "source": "support_template"}

    ten_score = _support_ten_template_score(store, glyph)
    if ten_score >= SUPPORT_SKILL_LEVEL_TEN_MIN_SCORE and _support_has_zero_component(glyph):
        return {"level": 10, "score": float(ten_score), "source": "template10"}

    best_digit, best_score, second_score = _support_match_level_refs(
        glyph, _support_level_template_refs(store)
    )
    if (
        best_digit is not None
        and best_score >= SUPPORT_SKILL_LEVEL_MIN_SCORE
        and best_score - second_score >= SUPPORT_SKILL_LEVEL_GENERIC_MIN_MARGIN
    ):
        return {"level": best_digit, "score": float(best_score), "source": "template"}
    return {"level": None, "score": float(best_score), "source": "template"}


def _support_read_skill_level_info(store: TemplateStore, img: np.ndarray, slot_region: dict) -> dict:
    icon = _support_crop(img, slot_region)
    info = _read_support_skill_level_info_from_icon(store, icon)
    if _needs_low_resolution_compensation(img.shape[:2]) and icon.size and info["level"] in (None, 1):
        enlarged = cv2.resize(icon, None, fx=2, fy=2, interpolation=cv2.INTER_CUBIC)
        retry = _read_support_skill_level_info_from_icon(store, enlarged)
        # Both ten matchers require independent evidence for the trailing zero.
        if retry["level"] == 10 or (info["level"] is None and retry["level"] is not None):
            info = {**retry, "source": retry["source"] + "_2x"}
    return {
        "level": info["level"],
        "score": info["score"],
        "source": info["source"],
        "region": dict(slot_region),
    }


def _support_extract_skill_details(
    store: TemplateStore, img: np.ndarray, row_region: dict
) -> tuple[Optional[str], list[Optional[int]], list[Optional[int]]]:
    panel, skill_levels, append_levels, _diagnostics = _support_extract_skill_details_with_diagnostics(
        store, img, row_region
    )
    return panel, skill_levels, append_levels


def _support_extract_skill_details_with_diagnostics(
    store: TemplateStore, img: np.ndarray, row_region: dict
) -> tuple[Optional[str], list[Optional[int]], list[Optional[int]], list[dict]]:
    slots = _support_find_skill_slots(store, img, row_region)
    if not slots:
        return None, [], [], []
    # ``_support_find_skill_slots`` already resolved the panel kind via
    # ``_support_panel_kind_from_anchor`` and emitted the matching
    # number of slots (3 owned / 5 append), so the slot count is the
    # source of truth here — that keeps panel and slot count from ever
    # disagreeing while still letting tests monkey-patch the slot
    # finder to inject canned slot lists.
    panel = "append" if len(slots) == 5 else "owned"

    expected = 5 if panel == "append" else 3
    infos = [_support_read_skill_level_info(store, img, slot) for slot in slots[:expected]]
    while len(infos) < expected:
        infos.append({"level": None, "score": 0.0, "source": "missing", "region": {}})
    levels = [info["level"] for info in infos]
    if panel == "append":
        return "append", [], levels, infos
    return "owned", levels, [], infos

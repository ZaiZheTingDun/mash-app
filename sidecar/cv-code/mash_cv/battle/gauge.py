from typing import Optional

import cv2
import numpy as np

from mash_cv.battle import predictions
from mash_cv.battle.critical import (
    _best_crit_digit_in_region,
    _load_crit_digit_templates,
)
from mash_cv.battle.predictions import (
    DigitRecognitionMismatch,
)
from mash_cv.core.geometry import _child_norm_rect
from mash_cv.core.resampling import (
    _crop_aligned_reference_region,
    _needs_low_resolution_compensation,
)
from mash_cv.core.templates import TemplateStore
from mash_cv.digits.classifier import DigitPrediction, get_digit_classifier
from mash_cv.digits.regions import DEFAULT_NP_GAUGE_DIGIT_SLOT_REGIONS
from mash_cv.digits.sequence import SequencePrediction, get_sequence_classifier
from mash_cv.digits.settings import DigitSettings

NP_GAUGE_HUNDREDS_TEMPLATE_MIN_SCORE = 0.20


# The glyph occupies roughly 22 of the 30 slot pixels in a 1080p frame.
NP_GAUGE_HUNDREDS_GLYPH_HEIGHT_RATIOS = (0.68, 0.72, 0.76, 0.80)


NP_GAUGE_GLOW_OFFSET_X = 0.05329166666666668
NP_GAUGE_GLOW_OFFSET_Y = 0.026814814814814736
NP_GAUGE_GLOW_W = 0.00625
NP_GAUGE_GLOW_H = 0.011111111111111112
NP_GAUGE_GLOW_READY_THRESHOLD = 0.5


def _np_gauge_digit_slot_visible(img: np.ndarray, region: dict) -> bool:
    """Return whether one fixed NP-gauge digit slot contains a digit body."""
    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    roi = img[ry : ry + rh, rx : rx + rw]
    if roi.size == 0:
        return False

    gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    min_width = max(2, int(rw * 0.07))
    min_height = max(10, int(rh * 0.45))
    max_height = max(min_height, int(rh * 1.05))
    min_area = max(18, int(rw * rh * 0.065))
    max_area = int(rw * rh * 0.75)
    max_top_y = int(rh * 0.42)
    min_bottom_y = int(rh * 0.45)

    for threshold in (100, 120, 140, 160):
        mask = cv2.inRange(gray, threshold, 255)
        count, _labels, stats, _centroids = cv2.connectedComponentsWithStats(mask, 8)
        for idx in range(1, count):
            x, y, cw, ch, area = [int(v) for v in stats[idx]]
            if cw < min_width:
                continue
            if ch < min_height or ch > max_height:
                continue
            if area < min_area or area > max_area:
                continue
            if y > max_top_y:
                continue
            if y + ch < min_bottom_y:
                continue
            return True
    return False


def _np_gauge_hundreds_slot_visible_legacy(store: TemplateStore, img: np.ndarray, region: dict) -> bool:
    if not _np_gauge_digit_slot_visible(img, region):
        return False

    template_refs = _load_crit_digit_templates(store, "digit/digit_", "")

    digit, score = _best_crit_digit_in_region(
        img,
        region,
        template_refs,
        glyph_height_ratios=NP_GAUGE_HUNDREDS_GLYPH_HEIGHT_RATIOS,
    )
    return digit is not None and 1 <= digit <= 5 and score >= NP_GAUGE_HUNDREDS_TEMPLATE_MIN_SCORE


def _predict_np_gauge_sequence(img: np.ndarray, region: dict) -> SequencePrediction:
    if not _needs_low_resolution_compensation(img.shape[:2]):
        return predictions._predict_sequence_in_region(img, region)
    digits = _crop_aligned_reference_region(img, region)
    classifier = get_sequence_classifier()
    prediction = classifier.predict(digits)
    # A two-digit reading can straddle the confidence threshold across platforms.
    # A tighter left margin may confirm it, but must never change its value.
    if not prediction.accepted and len(prediction.value) == 2:
        retry = classifier.predict(digits[:, 1:])
        if retry.accepted and retry.value == prediction.value:
            return retry
    return prediction


def _format_shadow_battle_digit_summary(
    turn_count: str,
    gauge_digits: list[list[str]],
) -> str:
    gauges = "；".join(
        f"宝具{index + 1}[百={digits[0]} 十={digits[1]} 个={digits[2]}]"
        for index, digits in enumerate(gauge_digits)
        if len(digits) == 3
    )
    return f"影子模式数字验证：回合={turn_count}；{gauges}"


def _np_gauge_hundreds_slot_visible_model(
    img: np.ndarray, region: dict
) -> tuple[Optional[bool], DigitPrediction]:
    prediction = predictions._predict_digit_in_region(img, region)
    if prediction.digit is not None:
        return prediction.digit in (1, 2, 3), prediction
    classifier = get_digit_classifier()
    confidently_invalid = (
        prediction.label == classifier.invalid_label
        and prediction.confidence >= classifier.minimum_confidence
        and prediction.margin >= classifier.minimum_margin
    )
    return (False if confidently_invalid else None), prediction


def _np_gauge_hundreds_slot_visible(
    digits: DigitSettings, store: TemplateStore, img: np.ndarray, region: dict
) -> Optional[bool]:
    visible, _prediction, mismatch = _np_gauge_hundreds_slot_read(digits, store, img, region)
    if mismatch is not None:
        raise DigitRecognitionMismatch(mismatch)
    return visible


def _np_gauge_hundreds_slot_read(
    digits: DigitSettings, store: TemplateStore, img: np.ndarray, region: dict
) -> tuple[Optional[bool], Optional[DigitPrediction], Optional[str]]:
    legacy = _np_gauge_hundreds_slot_visible_legacy(store, img, region)
    if digits.digit_recognition_mode == "disabled":
        return legacy, None, None

    model, prediction = _np_gauge_hundreds_slot_visible_model(img, region)
    if digits.digit_recognition_mode == "shadow" and model != legacy:
        return (
            model,
            prediction,
            (
                "图像识别影子模式不一致：宝具百位 "
                f"现有={'有' if legacy else '无'}，"
                f"模型={'未识别' if model is None else '有' if model else '无'} "
                f"(类别={prediction.label}, 置信度={prediction.confidence:.3f}, "
                f"差值={prediction.margin:.3f})"
            ),
        )
    return model, prediction, None


def _np_gauge_glow_region(region: dict) -> dict:
    return {
        "x": region["x"] + NP_GAUGE_GLOW_OFFSET_X,
        "y": region["y"] + NP_GAUGE_GLOW_OFFSET_Y,
        "w": NP_GAUGE_GLOW_W,
        "h": NP_GAUGE_GLOW_H,
    }


def _np_gauge_glow_score(img: np.ndarray, region: dict) -> Optional[float]:
    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    if rx >= w or ry >= h:
        return None
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    roi = img[ry : ry + rh, rx : rx + rw]
    if roi.size == 0:
        return None

    gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    return float(gray.mean() / 255.0)


def _read_np_gauge_digit_count(
    img: np.ndarray,
    region: dict,
    hundreds_visible: Optional[bool],
) -> Optional[int]:
    """Return the stable two- or three-digit shape of one NP gauge.

    The bottom gauge uses fixed right-aligned digit slots. Values below
    100 populate tens + ones, while 100% and overcharge values also populate
    the hundreds slot. Any partial or contradictory pattern is reported as
    unknown so the runner can retry after transient overlays disappear.
    """
    digit_regions = [
        _child_norm_rect(region, digit_region) for digit_region in DEFAULT_NP_GAUGE_DIGIT_SLOT_REGIONS
    ]
    digits = [
        hundreds_visible,
        _np_gauge_digit_slot_visible(img, digit_regions[1]),
        _np_gauge_digit_slot_visible(img, digit_regions[2]),
    ]
    if all(digits):
        return 3
    if not digits[0] and digits[1] and digits[2]:
        return 2
    return None

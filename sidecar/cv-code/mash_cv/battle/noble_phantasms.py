import sys
from typing import Optional

import cv2
import numpy as np

from mash_cv.battle import predictions
from mash_cv.battle.digit_policy import compare_np_sequence, decode_np_gauge
from mash_cv.battle.gauge import (
    NP_GAUGE_GLOW_READY_THRESHOLD,
    _format_shadow_battle_digit_summary,
    _np_gauge_glow_region,
    _np_gauge_glow_score,
    _np_gauge_hundreds_slot_read,
    _predict_np_gauge_sequence,
    _read_np_gauge_digit_count,
)
from mash_cv.battle.predictions import (
    _model_digit_label,
    _read_turn_count_model_label,
)
from mash_cv.core.geometry import _child_norm_rect, _slot_to_pixels
from mash_cv.core.templates import TemplateStore
from mash_cv.digits.regions import (
    BATTLE_SEQUENCE_REGIONS,
    DEFAULT_NP_GAUGE_DIGIT_REGIONS,
    DEFAULT_NP_GAUGE_DIGIT_SLOT_REGIONS,
    TW_NP_GAUGE_SEQUENCE_REGIONS,
)
from mash_cv.digits.sequence import SequencePrediction
from mash_cv.digits.settings import DigitSettings

# ---------------------------------------------------------------------------
# Noble-Phantasm (NP) card layout
# ---------------------------------------------------------------------------
# The three NP card slots sit in the upper band of the attack screen and
# remain the tap targets once a slot is ready. Readiness itself is decided
# from the bottom NP-gauge percentage regions below.
DEFAULT_NP_CARD_SLOTS: tuple[dict, ...] = (
    {"x": 0.241, "y": 0.097, "w": 0.187, "h": 0.396},
    {"x": 0.410, "y": 0.097, "w": 0.187, "h": 0.396},
    {"x": 0.603, "y": 0.097, "w": 0.187, "h": 0.396},
)


NP_READY_EDGE_HIGH = 0.07
NP_READY_EDGE_LOW = 0.035
NP_EMPTY_EDGE_HINT = 0.03
NP_READY_BASELINE_RATIO = 2.0
NP_READY_STD_BGR = 60.0
NP_READY_BRIGHT_MIN = 0.08
NP_CANNY_LOW = 80
NP_CANNY_HIGH = 160
NP_READY_EDGE_THRESHOLD = NP_READY_EDGE_HIGH


def _decide_np_card_ready(
    edge_fracs: list[float],
    std_bgrs: list[float],
    bright_fracs: Optional[list[float]] = None,
    edge_threshold: float | None = None,
) -> tuple[list[bool], float]:
    if edge_threshold is not None:
        return ([e >= edge_threshold for e in edge_fracs], edge_threshold)

    if not edge_fracs:
        return ([], NP_READY_EDGE_HIGH)
    if bright_fracs is None:
        bright_fracs = [1.0 for _ in edge_fracs]

    baseline = min(edge_fracs)
    if baseline < NP_EMPTY_EDGE_HINT:
        edge_thr = max(NP_READY_EDGE_LOW, baseline * NP_READY_BASELINE_RATIO)
    else:
        edge_thr = NP_READY_EDGE_HIGH

    flags = [
        ((e >= edge_thr) or (s >= NP_READY_STD_BGR)) and (b >= NP_READY_BRIGHT_MIN)
        for e, s, b in zip(edge_fracs, std_bgrs, bright_fracs)
    ]
    return (flags, edge_thr)


def _find_noble_phantasms(
    digits: DigitSettings,
    store: TemplateStore,
    img: np.ndarray,
    np_regions: list[dict],
    np_gauge_regions: Optional[list[dict]] = None,
    include_digit_model_debug: bool = False,
    include_sequence_recognition: bool = False,
    *,
    server: str = "",
) -> dict:
    """Measure each fixed NP slot for the runner's chosen readiness rule.

    The default ``ready`` flag represents the gauge glow. Battle HUD reads
    also use the full percentage to populate ``gaugeHundredsVisible`` for
    pre-attack sampling, with fixed-slot recognition as the fallback.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0 or not np_regions:
        return {"slots": [], "edgeThreshold": 0.0}

    gauge_regions = np_gauge_regions or list(DEFAULT_NP_GAUGE_DIGIT_REGIONS)

    measurements: list[tuple[int, int, int, int, float, float, float]] = []
    for region in np_regions:
        sx, sy, sw, sh = _slot_to_pixels(region, w, h)
        roi = img[sy : sy + sh, sx : sx + sw]
        if roi.size == 0:
            edge_frac = 0.0
            std_bgr = 0.0
            bright_frac = 0.0
        else:
            gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
            edges = cv2.Canny(gray, NP_CANNY_LOW, NP_CANNY_HIGH)
            edge_frac = float((edges > 0).mean())
            std_bgr = float(roi.std())
            bright_frac = float((gray > 200).mean())
        measurements.append((sx, sy, sw, sh, edge_frac, std_bgr, bright_frac))

    edge_fracs = [m[4] for m in measurements]
    std_bgrs = [m[5] for m in measurements]
    bright_fracs = [m[6] for m in measurements]
    card_ready_flags, edge_thr = _decide_np_card_ready(edge_fracs, std_bgrs, bright_fracs, None)

    sequence_mode = digits.sequence_recognition_mode if include_sequence_recognition else "disabled"
    sequence_debug = sequence_mode != "disabled" or include_digit_model_debug
    prefer_sequence = (
        include_sequence_recognition
        and sequence_mode == "disabled"
        and digits.digit_recognition_mode == "disabled"
    )
    collect_model_digits = (
        digits.digit_recognition_mode == "shadow" or sequence_mode == "shadow" or include_digit_model_debug
    )
    gauge_sequences: list[SequencePrediction] = []
    if prefer_sequence or sequence_debug:
        gauge_count = min(len(measurements), len(gauge_regions))
        sequence_regions = (
            TW_NP_GAUGE_SEQUENCE_REGIONS
            if server.lower() == "tw"
            else BATTLE_SEQUENCE_REGIONS["np_gauge"]
        )
        try:
            gauge_sequences = [
                _predict_np_gauge_sequence(img, region)
                for region in sequence_regions[:gauge_count]
            ]
        except (OSError, ValueError, RuntimeError, cv2.error) as error:
            if not prefer_sequence or sequence_debug:
                raise
            print(
                f"[mash-cv] NP sequence recognition failed; using fixed digit slots: {error}",
                file=sys.stderr,
            )
    slots: list[dict] = []
    shadow_turn_count = _read_turn_count_model_label(img) if collect_model_digits else None
    sequence_turn = (
        predictions._predict_sequence_in_region(img, BATTLE_SEQUENCE_REGIONS["turn_count"][0])
        if sequence_debug
        else None
    )
    shadow_gauge_digit_labels: list[list[str]] = []
    shadow_mismatches: list[str] = []
    for slot, (measurement, card_ready) in enumerate(zip(measurements, card_ready_flags)):
        sx, sy, sw, sh, edge_frac, std_bgr, _bright_frac = measurement
        gauge_digit_count: Optional[int] = None
        gauge_hundreds_visible: Optional[bool] = None
        gauge_digit_model_labels: Optional[list[str]] = None
        gauge_sequence = gauge_sequences[slot] if slot < len(gauge_sequences) else None
        gauge_candidate = decode_np_gauge(gauge_sequence) if gauge_sequence is not None else None
        use_sequence = gauge_candidate is not None and (
            sequence_mode == "enabled" or (prefer_sequence and gauge_candidate.usable)
        )
        gauge_region = None
        if slot < len(gauge_regions):
            gauge_region = gauge_regions[slot]
            if not use_sequence or collect_model_digits:
                digit_regions = [
                    _child_norm_rect(gauge_region, digit_region)
                    for digit_region in DEFAULT_NP_GAUGE_DIGIT_SLOT_REGIONS
                ]
                gauge_hundreds_visible, prediction, mismatch = _np_gauge_hundreds_slot_read(
                    digits, store, img, digit_regions[0]
                )
                if collect_model_digits:
                    if prediction is None:
                        prediction = predictions._predict_digit_in_region(img, digit_regions[0])
                    gauge_digit_model_labels = [
                        _model_digit_label(prediction),
                        _model_digit_label(predictions._predict_digit_in_region(img, digit_regions[1])),
                        _model_digit_label(predictions._predict_digit_in_region(img, digit_regions[2])),
                    ]
                    shadow_gauge_digit_labels.append(gauge_digit_model_labels)
                if mismatch is not None:
                    shadow_mismatches.append(f"槽位{slot + 1}: {mismatch}")

            if use_sequence:
                gauge_hundreds_visible = gauge_candidate.hundreds_visible
                gauge_digit_count = gauge_candidate.digit_count
            else:
                gauge_digit_count = _read_np_gauge_digit_count(
                    img,
                    gauge_region,
                    gauge_hundreds_visible,
                )

            if sequence_mode == "shadow" and gauge_candidate is not None:
                comparison = compare_np_sequence(
                    gauge_digit_model_labels,
                    gauge_hundreds_visible,
                    gauge_candidate,
                )
                if comparison.mismatch_kind == "full":
                    shadow_mismatches.append(
                        f"槽位{slot + 1}: CNN-CTC 影子模式不一致：宝具完整数字 "
                        f"单字={comparison.single_value}，序列={gauge_candidate.value or '未识别'} "
                        f"(置信度={gauge_sequence.confidence:.3f})"
                    )
                elif comparison.mismatch_kind == "hundreds":
                    shadow_mismatches.append(
                        f"槽位{slot + 1}: CNN-CTC 影子模式不一致：宝具百位 "
                        f"现有={gauge_hundreds_visible}，序列={gauge_candidate.hundreds_visible} "
                        f"(原始={gauge_sequence.value or '未识别'}, "
                        f"置信度={gauge_sequence.confidence:.3f})"
                    )
        glow_region = _np_gauge_glow_region(gauge_region) if gauge_region else None
        glow_score = _np_gauge_glow_score(img, glow_region) if glow_region is not None else None
        glow_ready = glow_score >= NP_GAUGE_GLOW_READY_THRESHOLD if glow_score is not None else None
        slots.append(
            {
                "slot": slot,
                "cardRegion": {
                    "x": sx / w,
                    "y": sy / h,
                    "w": sw / w,
                    "h": sh / h,
                },
                "ready": bool(glow_ready),
                "edgeFrac": edge_frac,
                "stdBgr": std_bgr,
                "edgeThreshold": edge_thr,
                "cardReady": bool(card_ready),
                "readySource": "glow" if glow_ready is not None else "unknown",
                "gaugeDigitCount": gauge_digit_count,
                "gaugeHundredsVisible": gauge_hundreds_visible,
                "gaugeDigitModelLabels": gauge_digit_model_labels,
                "turnCountModelLabel": shadow_turn_count,
                "gaugeSequenceValue": gauge_sequence.value if gauge_sequence else None,
                "gaugeSequenceConfidence": gauge_sequence.confidence if gauge_sequence else None,
                "gaugeSequenceAccepted": gauge_candidate.usable if gauge_candidate is not None else None,
                "turnSequenceValue": sequence_turn.value if sequence_turn else None,
                "turnSequenceConfidence": sequence_turn.confidence if sequence_turn else None,
                "turnSequenceAccepted": sequence_turn.accepted if sequence_turn else None,
                "gaugeRegion": gauge_region,
                "npGlowRegion": glow_region,
                "npGlowScore": glow_score,
                "npGlowReady": glow_ready,
            }
        )

    if shadow_mismatches:
        summary = _format_shadow_battle_digit_summary(
            shadow_turn_count or "未识别",
            shadow_gauge_digit_labels,
        )
        if gauge_sequences:
            sequence_summary = "；".join(
                f"宝具{slot['slot'] + 1}={slot['gaugeSequenceValue'] or '未识别'}"
                f"({slot['gaugeSequenceConfidence'] or 0.0:.3f}"
                f"{' 已接受' if slot['gaugeSequenceAccepted'] else ' 拒绝'})"
                for slot in slots
            )
            summary += (
                f"；CNN-CTC 数字验证：回合="
                f"{sequence_turn.value if sequence_turn and sequence_turn.value else '未识别'}"
                f"；{sequence_summary}"
            )
        return {
            "slots": [],
            "edgeThreshold": edge_thr,
            "error": summary + "；" + "；".join(shadow_mismatches),
        }

    return {"slots": slots, "edgeThreshold": edge_thr}


# Atlas JP 506200/card_servant_np.png. At 720p the title floats by 9 px.
TOUKO_TITLE = "battle/np_touko"
TOUKO_TITLE_THRESHOLD = 0.85


def find_touko_np_slots(store: TemplateStore, img: np.ndarray, slots: list[int]) -> list[int]:
    """Search only the requested zero-NP slots on the Attack screen."""
    template = store.get_template(TOUKO_TITLE)
    alpha = store.template_masks.get(TOUKO_TITLE)
    if alpha is None:
        return []

    # Normalize the search windows to the measured 1280x720 layout. Ignore
    # translucent edges so the card colour and glow do not dominate the score.
    title = cv2.resize(template, (224, 224), interpolation=cv2.INTER_AREA)
    mask = (cv2.resize(alpha, (224, 224), interpolation=cv2.INTER_AREA) > 155).astype(np.uint8)
    x, y, w, h = cv2.boundingRect(mask)
    if not w or not h:
        return []
    title = title[y:y+h, x:x+w]
    mask = mask[y:y+h, x:x+w]
    height, width = img.shape[:2]
    matches = []
    for slot, center in enumerate((405, 640, 875)):
        if slot not in slots:
            continue
        left = round((center - 143) * width / 1280)
        right = round((center + 143) * width / 1280)
        roi = img[round(180 * height / 720):round(335 * height / 720), left:right]
        if not roi.size:
            continue
        gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
        gray = cv2.resize(gray, (286, 155), interpolation=cv2.INTER_AREA)
        scores = cv2.matchTemplate(gray, title, cv2.TM_CCOEFF_NORMED, mask=mask)
        if np.any(np.isfinite(scores) & (scores >= TOUKO_TITLE_THRESHOLD)):
            matches.append(slot)
    return matches

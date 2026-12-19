from typing import Optional

import cv2
import numpy as np

from mash_cv.core.templates import TemplateStore
from mash_cv.digits.settings import _digit_template_key

# The crit percentage is rendered right-aligned with each digit pinned to a
# fixed slot-relative x position. Reading each digit inside its own tight
# ROI is much more robust than scanning the whole strip — neighbouring
# digits, the trailing "%" glyph, and the gold "暴击星" subtitle below can
# no longer collide via NMS, and an empty hundreds slot just falls through
# to the 2-digit interpretation at validation time. Slot order is
# (hundreds, tens, ones); only "100" populates the narrow hundreds slot.
COMMAND_CARD_CRIT_DIGIT_REGIONS: tuple[dict, ...] = (
    {"x": 0.23, "y": 0.09, "w": 0.08, "h": 0.118},
    {"x": 0.311, "y": 0.09, "w": 0.117, "h": 0.118},
    {"x": 0.428, "y": 0.09, "w": 0.105, "h": 0.118},
)


# Valid crit chances: 10, 20, ..., 100. Always multiples of 10, so the
# ones slot is always "0" in a real reading and the hundreds slot is
# only ever "1" (or empty). This set is used to reject false-positive
# combinations of per-slot reads.
COMMAND_CARD_VALID_CRIT_CHANCES = frozenset(range(10, 101, 10))


def _load_crit_digit_templates(
    store: TemplateStore, prefix: str, suffix: str
) -> list[tuple[int, np.ndarray, Optional[np.ndarray]]]:
    """Return all 10 required crit-digit templates with their alpha masks.

    The masks come from ``template_masks`` (populated once by
    ``load_templates``) instead of re-reading every PNG from disk. Callers
    run this per card, so the old disk round-trip dominated the crit read on
    an otherwise hot path.
    """
    refs: list[tuple[int, np.ndarray, Optional[np.ndarray]]] = []
    for digit in range(10):
        key = _digit_template_key(digit, prefix, suffix)
        tmpl = store.get_template(key)
        raw_mask = store.template_masks.get(key)
        mask: Optional[np.ndarray] = None
        if raw_mask is not None:
            mask = (raw_mask > 32).astype(np.uint8) * 255
        refs.append((digit, tmpl, mask))
    return refs


def _best_crit_digit_in_region(
    img: np.ndarray,
    region: dict,
    template_refs: list[tuple[int, np.ndarray, Optional[np.ndarray]]],
    *,
    glyph_height_ratios: tuple[float, ...] = (),
) -> tuple[Optional[int], float]:
    """Best-matching digit (0..9) inside ``region`` and its raw score.

    Each slot region is sized to fit a single digit glyph plus a small
    margin, so we don't need NMS — we just pick the single best score
    across all (digit, scale) combinations. Returns ``(None, 0.0)`` only
    when the ROI is empty or no template can fit at any scale; otherwise
    returns ``(digit, score)`` and leaves threshold decisions to the
    caller so the raw signal can be surfaced in debug logs.
    """
    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    roi = img[ry : ry + rh, rx : rx + rw]
    if roi.size == 0:
        return None, 0.0
    gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)

    best_digit: Optional[int] = None
    best_score = -1.0
    for digit, tmpl, mask in template_refs:
        scales = (
            tuple(rh * ratio / tmpl.shape[0] for ratio in glyph_height_ratios)
            if glyph_height_ratios
            else (1.8, 1.7, 1.6, 1.5, 1.4, 1.3, 1.2, 1.1, 1.0, 0.9, 0.8)
        )
        for scale in scales:
            tw = max(1, int(round(tmpl.shape[1] * scale)))
            th = max(1, int(round(tmpl.shape[0] * scale)))
            if tw > rw or th > rh:
                continue
            resized = cv2.resize(tmpl, (tw, th), interpolation=cv2.INTER_AREA)
            resized_mask = None
            if mask is not None:
                resized_mask = cv2.resize(mask, (tw, th), interpolation=cv2.INTER_AREA)
                resized_mask = (resized_mask > 32).astype(np.uint8) * 255
            res = cv2.matchTemplate(gray, resized, cv2.TM_CCOEFF_NORMED, mask=resized_mask)
            _min_val, max_val, _min_loc, _max_loc = cv2.minMaxLoc(res)
            score = float(max_val)
            if not np.isfinite(score):
                continue
            if score > best_score:
                best_score = score
                best_digit = int(digit)
    if best_digit is None:
        return None, 0.0
    return best_digit, max(0.0, best_score)


def _read_crit_digits(
    store: TemplateStore,
    img: np.ndarray,
    slot_regions: list[dict],
    *,
    prefix: str = "digit-type-crit/",
    suffix: str = "",
    min_score: float = 0.58,
) -> tuple[Optional[int], list[dict]]:
    """Read a command-card critical percentage by examining each digit slot
    independently.

    ``slot_regions`` is the per-card pixel-relative (hundreds, tens, ones)
    triple. Each slot ROI is small enough that whichever digit is rendered
    inside it dominates template matching, so we don't need to NMS across
    a wide strip. The combined value is validated against
    :data:`COMMAND_CARD_VALID_CRIT_CHANCES` — a 3-digit read that isn't
    100 (e.g. a spurious hundreds-slot hit on top of "70") is rejected,
    and we fall back to the 2-digit reading.

    Returns ``(value, reads)`` where ``reads`` is a per-slot list of
    ``{"digit": int | None, "score": float, "kept": bool}`` so callers
    can surface the raw recognition signal in debug logs even when the
    final assembled value is rejected. ``digit`` is the best-scoring
    template (always set when the slot ROI is non-empty);
    ``kept`` indicates whether it passed ``min_score`` and contributed
    to the assembled value.
    """
    empty_reads = [{"digit": None, "score": 0.0, "kept": False} for _ in slot_regions]
    if len(slot_regions) != 3:
        return None, empty_reads
    template_refs = _load_crit_digit_templates(store, prefix, suffix)

    reads: list[dict] = []
    kept_digits: list[Optional[int]] = []
    for region in slot_regions:
        digit, score = _best_crit_digit_in_region(img, region, template_refs)
        passed = digit is not None and score >= min_score
        reads.append(
            {
                "digit": digit,
                "score": float(score),
                "kept": bool(passed),
            }
        )
        kept_digits.append(digit if passed else None)

    value: Optional[int] = None
    # Prefer the 3-digit reading when every slot is confidently filled
    # (only valid combination is "100").
    if all(d is not None for d in kept_digits):
        candidate = kept_digits[0] * 100 + kept_digits[1] * 10 + kept_digits[2]
        if candidate in COMMAND_CARD_VALID_CRIT_CHANCES:
            value = candidate
    # Otherwise fall back to the 2-digit reading from the tens + ones
    # slots — the hundreds slot is empty for any value below 100.
    if value is None and kept_digits[1] is not None and kept_digits[2] is not None:
        candidate = kept_digits[1] * 10 + kept_digits[2]
        if candidate in COMMAND_CARD_VALID_CRIT_CHANCES:
            value = candidate
    return value, reads

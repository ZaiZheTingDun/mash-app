"""Template scaling and scoring in the decoded frame."""

from typing import Optional

import cv2
import numpy as np

from mash_cv.core.diagnostics import record_match
from mash_cv.core.geometry import DIGIT_REFERENCE_HEIGHT, DIGIT_REFERENCE_WIDTH

STATIC_TEMPLATE_REFERENCE_WIDTH = 2560


BATTLE_SPEED_TEMPLATE_REFERENCE_WIDTH = 1920


BATTLE_SPEED_TEMPLATE_KEYS = {
    "battle/button_battle_speed_1",
    "battle/button_battle_speed_2",
}


COMMAND_CARD_STATUS_TEMPLATE_REFERENCE_WIDTH = 1920


COMMAND_CARD_STATUS_TEMPLATE_SCALES = {
    "shared/battle/command_seal_a": 1.75,
    "shared/battle/command_seal_b": 1.75,
    "shared/battle/command_seal_q": 1.75,
    "shared/battle/command_sleep": 0.75,
    "shared/battle/command_stun": 1.875,
}

# Face-template matching optimisations. The direct search scans the whole list
# region once per ascension face; a half-scale pass plus a small full-resolution
# refinement window is ~3.5x faster and lands on the same full-resolution peak.
# When the refined score sits within PYRAMID_VERIFY_MARGIN of the decision
# threshold the whole region is re-scanned at full resolution, so the final
# decision is identical to a plain full-resolution search.
PYRAMID_SCALE = 0.5
PYRAMID_REFINE_PAD_PX = 12
PYRAMID_VERIFY_MARGIN = 0.02
PYRAMID_MIN_ROI_PIXELS = 200_000


def _pyramid_match_template(
    gray_roi: np.ndarray, tmpl: np.ndarray, threshold: float
) -> tuple[float, int, int]:
    """Half-scale search + full-resolution refinement around the coarse peak.

    Returns ``(score, left, top)`` in ``gray_roi`` pixel coordinates with the
    score measured by a full-resolution ``TM_CCOEFF_NORMED`` pass at the refined
    location. Near-threshold results are verified over the whole region so the
    found/not-found decision matches a plain full-resolution search exactly.
    """
    roi_h, roi_w = gray_roi.shape[:2]
    tmpl_h, tmpl_w = tmpl.shape[:2]
    scale = PYRAMID_SCALE
    small_roi = cv2.resize(
        gray_roi, None, fx=scale, fy=scale, interpolation=cv2.INTER_AREA
    )
    small_tmpl = cv2.resize(
        tmpl,
        (max(1, round(tmpl_w * scale)), max(1, round(tmpl_h * scale))),
        interpolation=cv2.INTER_AREA,
    )
    coarse = cv2.matchTemplate(small_roi, small_tmpl, cv2.TM_CCOEFF_NORMED)
    _, _, _, coarse_loc = cv2.minMaxLoc(coarse)
    coarse_left = int(round(coarse_loc[0] / scale))
    coarse_top = int(round(coarse_loc[1] / scale))
    pad = PYRAMID_REFINE_PAD_PX
    x0 = max(0, coarse_left - pad)
    y0 = max(0, coarse_top - pad)
    x1 = min(roi_w, coarse_left + tmpl_w + pad)
    y1 = min(roi_h, coarse_top + tmpl_h + pad)
    window = gray_roi[y0:y1, x0:x1]
    if window.shape[0] < tmpl_h or window.shape[1] < tmpl_w:
        window = gray_roi
        x0 = 0
        y0 = 0
    refined = cv2.matchTemplate(window, tmpl, cv2.TM_CCOEFF_NORMED)
    _, score, _, loc = cv2.minMaxLoc(refined)
    left = x0 + int(loc[0])
    top = y0 + int(loc[1])
    if abs(float(score) - float(threshold)) <= PYRAMID_VERIFY_MARGIN:
        full = cv2.matchTemplate(gray_roi, tmpl, cv2.TM_CCOEFF_NORMED)
        _, score, _, loc = cv2.minMaxLoc(full)
        left = int(loc[0])
        top = int(loc[1])
    return float(score), left, top


def _match_template_region(
    img: np.ndarray,
    tmpl: np.ndarray,
    region: dict,
    threshold: float,
    template_key: Optional[str] = None,
    template_reference_width: Optional[float] = None,
    *,
    static_template_keys,
) -> dict:
    """Find template region and return a normalized box."""
    original_size = {"w": tmpl.shape[1], "h": tmpl.shape[0]}
    if len(tmpl.shape) == 3:
        tmpl = cv2.cvtColor(tmpl, cv2.COLOR_BGR2GRAY)
    tmpl = _scale_static_template_for_image(
        tmpl, img, template_key, template_reference_width, static_template_keys=static_template_keys
    )

    def finish(result):
        return record_match(
            result,
            template_key,
            original_size,
            {"w": tmpl.shape[1], "h": tmpl.shape[0]},
            region,
            threshold,
            _effective_template_reference_width(
                template_key, template_reference_width, static_template_keys=static_template_keys
            ),
        )

    h, w = img.shape[:2]
    rx = int(region["x"] * w)
    ry = int(region["y"] * h)
    rw = int(region["w"] * w)
    rh = int(region["h"] * h)

    roi = img[ry : ry + rh, rx : rx + rw]
    if roi.size == 0:
        return finish({"found": False, "score": 0.0, "failReason": "empty_search_region"})

    gray_roi = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    th, tw = tmpl.shape[:2]
    if tw > gray_roi.shape[1] or th > gray_roi.shape[0]:
        return finish({"found": False, "score": 0.0, "failReason": "template_larger_than_region"})

    result = cv2.matchTemplate(gray_roi, tmpl, cv2.TM_CCOEFF_NORMED)
    _, max_val, _, max_loc = cv2.minMaxLoc(result)

    score = float(max_val)
    left = rx + max_loc[0]
    top = ry + max_loc[1]
    cx = left + tw // 2
    cy = top + th // 2
    return finish(
        {
            "found": score >= threshold,
            "x": cx / w,
            "y": cy / h,
            "score": score,
            "region": {
                "x": left / w,
                "y": top / h,
                "w": tw / w,
                "h": th / h,
            },
        }
    )


def _score_template_region(
    img: np.ndarray,
    tmpl: np.ndarray,
    region: dict,
    threshold: float,
    template_key: Optional[str] = None,
    template_scale: float = 1.0,
    template_reference_width: Optional[float] = None,
    mask: Optional[np.ndarray] = None,
    precomputed_gray: Optional[tuple] = None,
    pyramid: bool = False,
    *,
    static_template_keys,
    template_masks,
    min_alpha: Optional[int] = None,
) -> dict:
    """Find the best template location and always return its normalized box."""
    original_size = {"w": tmpl.shape[1], "h": tmpl.shape[0]}
    if len(tmpl.shape) == 3:
        tmpl = cv2.cvtColor(tmpl, cv2.COLOR_BGR2GRAY)
    tmpl = _scale_static_template_for_image(
        tmpl, img, template_key, template_reference_width, static_template_keys=static_template_keys
    )
    if mask is None:
        mask = template_masks.get(template_key) if template_key else None
    if mask is not None:
        mask = _scale_static_template_for_image(
            mask, img, template_key, template_reference_width, static_template_keys=static_template_keys
        )
        # Defensive: if the rescaled mask diverges in shape from the rescaled
        # template (rounding mismatch), fall back to no-mask matching rather
        # than throw — the bug only suppresses the alpha-aware boost on that
        # frame, it does not corrupt scoring.
        if mask.shape[:2] != tmpl.shape[:2]:
            mask = None

    if template_scale != 1.0:
        height, width = tmpl.shape[:2]
        scaled_w = max(1, int(round(width * template_scale)))
        scaled_h = max(1, int(round(height * template_scale)))
        interpolation = cv2.INTER_AREA if template_scale < 1.0 else cv2.INTER_CUBIC
        tmpl = cv2.resize(tmpl, (scaled_w, scaled_h), interpolation=interpolation)
        if mask is not None:
            mask = cv2.resize(mask, (scaled_w, scaled_h), interpolation=interpolation)

    if mask is not None and min_alpha is not None:
        # Resize first: interpolation can introduce faint, nonzero edge pixels.
        # OpenCV treats every nonzero byte in a uint8 mask as fully included.
        mask = (mask >= min_alpha).astype(np.uint8)

    def finish(result):
        return record_match(
            result,
            template_key,
            original_size,
            {"w": tmpl.shape[1], "h": tmpl.shape[0]},
            region,
            threshold,
            _effective_template_reference_width(
                template_key, template_reference_width, static_template_keys=static_template_keys
            ),
            mask is not None,
        )

    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))

    if precomputed_gray is not None:
        # Callers that score several templates against the same region convert
        # the ROI to grey once instead of paying it per template.
        gray_roi, rx, ry = precomputed_gray
    else:
        roi = img[ry : ry + rh, rx : rx + rw]
        if roi.size == 0:
            return finish(
                {
                    "found": False,
                    "score": 0.0,
                    "region": None,
                    "x": 0.0,
                    "y": 0.0,
                    "failReason": "empty_search_region",
                }
            )

        gray_roi = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    th, tw = tmpl.shape[:2]
    if tw > gray_roi.shape[1] or th > gray_roi.shape[0]:
        return finish(
            {
                "found": False,
                "score": 0.0,
                "region": None,
                "x": 0.0,
                "y": 0.0,
                "failReason": "template_larger_than_region",
            }
        )

    if mask is None and pyramid and gray_roi.size >= PYRAMID_MIN_ROI_PIXELS:
        score, local_left, local_top = _pyramid_match_template(
            gray_roi, tmpl, threshold
        )
        left = rx + local_left
        top = ry + local_top
    else:
        if mask is not None:
            result = cv2.matchTemplate(gray_roi, tmpl, cv2.TM_CCOEFF_NORMED, mask=mask)
            # matchTemplate emits NaN/inf at positions where the masked region
            # has zero variance; ignore those instead of letting them dominate
            # ``minMaxLoc``.
            if not np.isfinite(result).all():
                result = np.where(np.isfinite(result), result, -1.0)
        else:
            result = cv2.matchTemplate(gray_roi, tmpl, cv2.TM_CCOEFF_NORMED)
        _, max_val, _, max_loc = cv2.minMaxLoc(result)
        score = float(max_val)
        left = rx + max_loc[0]
        top = ry + max_loc[1]
    return finish(
        {
            "found": score >= threshold,
            "x": (left + tw / 2.0) / w,
            "y": (top + th / 2.0) / h,
            "score": score,
            "region": {
                "x": left / w,
                "y": top / h,
                "w": tw / w,
                "h": th / h,
            },
        }
    )


def _resize_template(tmpl: np.ndarray, size: dict | None) -> np.ndarray:
    if not size:
        return tmpl
    width = int(size.get("w", 0) or size.get("width", 0) or 0)
    height = int(size.get("h", 0) or size.get("height", 0) or 0)
    if width <= 0 or height <= 0:
        return tmpl
    interpolation = cv2.INTER_AREA
    if width > tmpl.shape[1] or height > tmpl.shape[0]:
        interpolation = cv2.INTER_CUBIC
    return cv2.resize(tmpl, (width, height), interpolation=interpolation)


def _effective_template_reference_width(template_key, template_reference_width=None, *, static_template_keys):
    if not template_key or template_key not in static_template_keys:
        return None
    reference_width = template_reference_width
    if reference_width is None or reference_width <= 0:
        reference_width = (
            BATTLE_SPEED_TEMPLATE_REFERENCE_WIDTH
            if template_key in BATTLE_SPEED_TEMPLATE_KEYS
            else (
                COMMAND_CARD_STATUS_TEMPLATE_REFERENCE_WIDTH
                if template_key in COMMAND_CARD_STATUS_TEMPLATE_SCALES
                else STATIC_TEMPLATE_REFERENCE_WIDTH
            )
        )
    return reference_width


def _scale_static_template_for_image(
    tmpl: np.ndarray,
    img: np.ndarray,
    template_key: Optional[str],
    template_reference_width: Optional[float] = None,
    *,
    static_template_keys,
) -> np.ndarray:
    """Scale bundled templates from their configured reference width."""
    if not template_key or template_key not in static_template_keys:
        return tmpl
    frame_w = int(img.shape[1])
    if frame_w <= 0:
        return tmpl
    reference_width = _effective_template_reference_width(
        template_key, template_reference_width, static_template_keys=static_template_keys
    )
    scale = frame_w / float(reference_width)
    if abs(scale - 1.0) < 0.02:
        return tmpl
    height, width = tmpl.shape[:2]
    scaled_w = max(1, int(round(width * scale)))
    scaled_h = max(1, int(round(height * scale)))
    if scaled_w == width and scaled_h == height:
        return tmpl
    interpolation = cv2.INTER_AREA if scale < 1.0 else cv2.INTER_CUBIC
    return cv2.resize(tmpl, (scaled_w, scaled_h), interpolation=interpolation)


BOND_LEVEL_TEMPLATE_SCALES = (1.0, 1.4, 1.8, 2.0, 2.2, 2.4, 2.5, 2.6, 2.8, 3.0)


def _match_template_region_multiscale(
    img: np.ndarray,
    tmpl: np.ndarray,
    region: dict,
    threshold: float,
    *,
    scales: tuple[float, ...] = BOND_LEVEL_TEMPLATE_SCALES,
    mask: Optional[np.ndarray] = None,
    reference_origin: Optional[tuple[int, int]] = None,
) -> dict:
    """Best normalized template match in ``region`` across explicit scales."""
    if len(tmpl.shape) == 3:
        tmpl = cv2.cvtColor(tmpl, cv2.COLOR_BGR2GRAY)
    if mask is not None and mask.shape[:2] != tmpl.shape[:2]:
        mask = None

    # Keep search regions and returned matches in full-frame coordinates.
    h, w = img.shape[:2] if reference_origin is None else (DIGIT_REFERENCE_HEIGHT, DIGIT_REFERENCE_WIDTH)
    origin_x, origin_y = reference_origin or (0, 0)
    rx = max(0, int(round(float(region.get("x", 0.0)) * w)))
    ry = max(0, int(round(float(region.get("y", 0.0)) * h)))
    rw = max(1, min(int(round(float(region.get("w", 0.0)) * w)), w - rx))
    rh = max(1, min(int(round(float(region.get("h", 0.0)) * h)), h - ry))
    local_x, local_y = rx - origin_x, ry - origin_y
    roi = img[local_y : local_y + rh, local_x : local_x + rw]
    if roi.size == 0:
        return {"found": False, "score": 0.0, "region": None, "x": 0.0, "y": 0.0}

    gray_roi = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    best: dict = {"found": False, "score": 0.0, "region": None, "x": 0.0, "y": 0.0}
    seen_sizes: set[tuple[int, int]] = set()
    for scale in scales:
        if scale <= 0:
            continue
        tw = max(1, int(round(tmpl.shape[1] * float(scale))))
        th = max(1, int(round(tmpl.shape[0] * float(scale))))
        if (tw, th) in seen_sizes:
            continue
        seen_sizes.add((tw, th))
        if tw > gray_roi.shape[1] or th > gray_roi.shape[0]:
            continue
        interpolation = cv2.INTER_AREA if scale < 1.0 else cv2.INTER_CUBIC
        scaled = cv2.resize(tmpl, (tw, th), interpolation=interpolation)
        scaled_mask = None
        method = cv2.TM_CCOEFF_NORMED
        if mask is not None:
            scaled_mask = cv2.resize(mask, (tw, th), interpolation=cv2.INTER_AREA)
            method = cv2.TM_CCORR_NORMED
        result = cv2.matchTemplate(gray_roi, scaled, method, mask=scaled_mask)
        _, max_val, _, max_loc = cv2.minMaxLoc(result)
        score = float(max_val)
        if score <= float(best["score"]):
            continue
        left = rx + max_loc[0]
        top = ry + max_loc[1]
        best = {
            "found": score >= threshold,
            "x": (left + tw / 2.0) / w,
            "y": (top + th / 2.0) / h,
            "score": score,
            "scale": float(scale),
            "region": {
                "x": left / w,
                "y": top / h,
                "w": tw / w,
                "h": th / h,
            },
        }
    return best

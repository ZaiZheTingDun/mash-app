import cv2
import numpy as np

from mash_cv.core.geometry import DIGIT_REFERENCE_HEIGHT, DIGIT_REFERENCE_WIDTH


def _needs_low_resolution_compensation(frame_shape: tuple[int, int]) -> bool:
    """Rust checks stream eligibility. Here we only select the CV calibration."""
    height, width = frame_shape
    return 720 <= height < DIGIT_REFERENCE_HEIGHT and width >= 1280


_CUBIC_RADIUS = 2
_ORIGIN_SEARCH_PIXELS = 16


def _aligned_crop_origin(start: int, scale: float) -> int:
    # Keep cubic interpolation neighbors and minimize the output pixel offset.
    last = max(0, int(start / scale) - _CUBIC_RADIUS)
    origins = range(last, max(-1, last - _ORIGIN_SEARCH_PIXELS), -1)
    return min(origins, key=lambda x: abs(x * scale - round(x * scale)))


def _crop_aligned_reference_region(img: np.ndarray, region: dict) -> np.ndarray:
    """Approximate resizing the full frame to 1080p before cropping the digits."""
    height, width = img.shape[:2]
    sx, sy = DIGIT_REFERENCE_WIDTH / width, DIGIT_REFERENCE_HEIGHT / height
    x = round(region["x"] * DIGIT_REFERENCE_WIDTH)
    y = round(region["y"] * DIGIT_REFERENCE_HEIGHT)
    right = round((region["x"] + region["w"]) * DIGIT_REFERENCE_WIDTH)
    bottom = round((region["y"] + region["h"]) * DIGIT_REFERENCE_HEIGHT)
    left, top = _aligned_crop_origin(x, sx), _aligned_crop_origin(y, sy)
    # Include the full cubic kernel beyond the rounded bottom/right edges.
    padding = 2 * _CUBIC_RADIUS
    patch = img[top : int(bottom / sy) + padding, left : int(right / sx) + padding]
    scaled = cv2.resize(patch, None, fx=sx, fy=sy, interpolation=cv2.INTER_CUBIC)
    dx, dy = round(left * sx), round(top * sy)
    return scaled[y - dy : bottom - dy, x - dx : right - dx]

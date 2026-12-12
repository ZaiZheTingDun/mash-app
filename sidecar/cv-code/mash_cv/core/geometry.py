"""Conversions between normalized, reference and decoded image coordinates."""
import numpy as np


DEFAULT_REGION = {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0}
DIGIT_REFERENCE_WIDTH = 1920
DIGIT_REFERENCE_HEIGHT = 1080


def _crop_template(tmpl: np.ndarray, crop: dict | None) -> np.ndarray:
    if not crop:
        return tmpl
    h, w = tmpl.shape[:2]
    x = max(0, int(float(crop.get("x", 0.0)) * w))
    y = max(0, int(float(crop.get("y", 0.0)) * h))
    cw = max(1, int(float(crop.get("w", 1.0)) * w))
    ch = max(1, int(float(crop.get("h", 1.0)) * h))
    return tmpl[y : min(h, y + ch), x : min(w, x + cw)]


def _norm_rect_from_px(x: float, y: float, width: float, height: float, img_w: int, img_h: int) -> dict:
    return {"x": x / img_w, "y": y / img_h, "w": width / img_w, "h": height / img_h}


def _clamp_norm_rect(region: dict) -> dict:
    x = max(0.0, min(1.0, float(region.get("x", 0.0))))
    y = max(0.0, min(1.0, float(region.get("y", 0.0))))
    w = max(0.0, min(float(region.get("w", 0.0)), 1.0 - x))
    h = max(0.0, min(float(region.get("h", 0.0)), 1.0 - y))
    return {"x": x, "y": y, "w": w, "h": h}


def _slot_to_pixels(
    slot: dict, img_w: int, img_h: int
) -> tuple[int, int, int, int]:
    """Convert a normalized slot bbox to integer pixel ``(x, y, w, h)``,
    clipped to the image bounds and guaranteed to be at least 1x1."""
    sx = max(0, min(int(round(slot["x"] * img_w)), img_w - 1))
    sy = max(0, min(int(round(slot["y"] * img_h)), img_h - 1))
    sw = max(1, min(int(round(slot["w"] * img_w)), img_w - sx))
    sh = max(1, min(int(round(slot["h"] * img_h)), img_h - sy))
    return sx, sy, sw, sh


def _relative_region_bbox(
    slot_px: tuple[int, int, int, int],
    rel: dict,
    *,
    img_w: int,
    img_h: int,
    pad_y_screen: float = 0.0,
    offset_x_screen: float = 0.0,
) -> tuple[int, int, int, int]:
    """Convert a slot-relative subregion to clipped image pixels."""
    sx, sy, sw, sh = slot_px
    pad_y = int(round(pad_y_screen * img_h))
    offset_x = int(round(offset_x_screen * img_w))
    x = sx + int(round(float(rel["x"]) * sw)) + offset_x
    y = sy + int(round(float(rel["y"]) * sh)) - pad_y
    width = max(1, int(round(float(rel["w"]) * sw)))
    height = max(1, int(round(float(rel["h"]) * sh))) + pad_y * 2
    x = max(0, min(x, img_w - 1))
    y = max(0, min(y, img_h - 1))
    width = max(1, min(width, img_w - x))
    height = max(1, min(height, img_h - y))
    return x, y, width, height


def _norm_rect_from_pixels(
    bbox: tuple[int, int, int, int], img_w: int, img_h: int
) -> dict:
    x, y, width, height = bbox
    return {
        "x": x / img_w,
        "y": y / img_h,
        "w": width / img_w,
        "h": height / img_h,
    }


def _child_norm_rect(parent: dict, child: dict) -> dict:
    return {
        "x": parent["x"] + parent["w"] * child["x"],
        "y": parent["y"] + parent["h"] * child["y"],
        "w": parent["w"] * child["w"],
        "h": parent["h"] * child["h"],
    }

import numpy as np

LIST_TOP = 260
LIST_BOTTOM = 1063


def support_avatar(img: np.ndarray, anchor_y: float, row_bottom: int | None = None) -> np.ndarray | None:
    """Visible face above the CE strip, relative to the row's confirm button."""
    h, w = img.shape[:2]
    sx, sy = w / 1920, h / 1080
    y = round(anchor_y * h)
    top = max(round(LIST_TOP * sy), y - round(19 * sy))
    bottom = y + round(170 * sy)
    limit = row_bottom if row_bottom is not None else round(LIST_BOTTOM * sy)
    if bottom > limit or bottom <= top:
        return None
    return img[top:bottom, round(77 * sx):round(313 * sx)]


def _support_crop(img: np.ndarray, region: dict) -> np.ndarray:
    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    return img[ry : ry + rh, rx : rx + rw]

import numpy as np


def _support_crop(img: np.ndarray, region: dict) -> np.ndarray:
    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    return img[ry : ry + rh, rx : rx + rw]

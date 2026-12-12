"""Region statistics and candidate suppression."""

import cv2
import numpy as np


def _read_region_luma(img: np.ndarray, region: dict) -> dict:
    h, w = img.shape[:2]
    rx = max(0, int(round(float(region.get("x", 0.0)) * w)))
    ry = max(0, int(round(float(region.get("y", 0.0)) * h)))
    rw = max(1, min(int(round(float(region.get("w", 0.0)) * w)), w - rx))
    rh = max(1, min(int(round(float(region.get("h", 0.0)) * h)), h - ry))
    roi = img[ry : ry + rh, rx : rx + rw]
    if roi.size == 0:
        return {
            "ok": False,
            "error": "empty_region",
            "meanLuma": 0.0,
            "meanSaturation": 0.0,
            "meanValue": 0.0,
        }

    gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    hsv = cv2.cvtColor(roi, cv2.COLOR_BGR2HSV)
    return {
        "ok": True,
        "meanLuma": float(np.mean(gray)),
        "meanSaturation": float(np.mean(hsv[:, :, 1])),
        "meanValue": float(np.mean(hsv[:, :, 2])),
        "region": {
            "x": rx / w,
            "y": ry / h,
            "w": rw / w,
            "h": rh / h,
        },
    }


def _nms_candidates(candidates: list[dict], overlap_w: float, overlap_h: float) -> list[dict]:
    candidates.sort(key=lambda c: (-float(c["score"]), float(c["y"]), float(c["x"])))
    kept: list[dict] = []
    for cand in candidates:
        cx = float(cand["x"]) + float(cand["w"]) / 2.0
        cy = float(cand["y"]) + float(cand["h"]) / 2.0
        if any(
            abs(cx - (float(k["x"]) + float(k["w"]) / 2.0)) < overlap_w
            and abs(cy - (float(k["y"]) + float(k["h"]) / 2.0)) < overlap_h
            for k in kept
        ):
            continue
        kept.append(cand)
    kept.sort(key=lambda c: (float(c["y"]), float(c["x"])))
    return kept

import difflib
import unicodedata
from typing import Any

import cv2
import numpy as np

from mash_cv.ocr.service import OcrService


def _normalize_jp_text(s: str) -> str:
    """Aggressively normalize an OCR fragment for fuzzy comparison.

    NFKC folds full-width / half-width forms (the JP rec model emits both
    "Lv" and "Ｌv" interchangeably), then we drop whitespace and a few
    cosmetic separators that shift between captures.
    """
    s = unicodedata.normalize("NFKC", s)
    drop = " \t\u3000・·.,。、;:!?-_／/|·()（）[]【】「」『』〔〕"
    return "".join(ch for ch in s if ch not in drop).lower()


def _fuzzy_score(haystack: str, needle: str) -> float:
    """Return the best substring-similarity score of ``needle`` against
    ``haystack``. We use the maximum of the full-string ratio and the
    sliding-window ratio so a longer OCR fragment that contains the needle
    plus extra noise (e.g. a trailing ``Lv.2``) still scores high.
    """
    h = _normalize_jp_text(haystack)
    n = _normalize_jp_text(needle)
    if not h or not n:
        return 0.0
    full = difflib.SequenceMatcher(None, h, n).ratio()
    if len(h) <= len(n):
        return full
    best = full
    step = max(1, (len(h) - len(n)) // 8)
    for start in range(0, len(h) - len(n) + 1, step):
        window = h[start : start + len(n)]
        score = difflib.SequenceMatcher(None, window, n).ratio()
        if score > best:
            best = score
    return best


def _poly_to_norm_rect(box: Any, img_w: int, img_h: int) -> dict:
    """Convert a RapidOCR 4-point polygon to a normalized {x,y,w,h}."""
    pts = np.asarray(box, dtype=np.float32)
    x0 = float(pts[:, 0].min())
    y0 = float(pts[:, 1].min())
    x1 = float(pts[:, 0].max())
    y1 = float(pts[:, 1].max())
    return {
        "x": max(0.0, x0 / img_w),
        "y": max(0.0, y0 / img_h),
        "w": max(0.0, (x1 - x0) / img_w),
        "h": max(0.0, (y1 - y0) / img_h),
    }


def _ocr_region(ocr_service: OcrService, img: np.ndarray, region: dict, *, scale: float = 1.0) -> dict:
    """Run OCR inside ``region`` and return raw fragments + joined text."""
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return {"fragments": [], "fullText": ""}

    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    crop = img[ry : ry + rh, rx : rx + rw]
    if crop.size == 0:
        return {"fragments": [], "fullText": ""}

    ocr = ocr_service.get_ocr()
    if ocr is None:
        return {
            "fragments": [],
            "fullText": "",
            "error": "RapidOCR not available",
        }

    scale = max(1.0, float(scale))
    ocr_crop = (
        cv2.resize(crop, None, fx=scale, fy=scale, interpolation=cv2.INTER_CUBIC) if scale > 1.0 else crop
    )
    raw, _ = ocr(ocr_crop)
    if not raw:
        return {"fragments": [], "fullText": ""}

    fragments: list[dict] = []
    texts: list[str] = []
    for box, text, conf in raw:
        pts = np.asarray(box, dtype=np.float32) / scale
        pts += np.array([rx, ry], dtype=np.float32)
        norm_region = _poly_to_norm_rect(pts, w, h)
        text_str = str(text).strip()
        if text_str:
            texts.append(text_str)
        fragments.append(
            {
                "text": text_str,
                "region": norm_region,
                "ocrConfidence": float(conf) if conf is not None else 0.0,
            }
        )

    return {"fragments": fragments, "fullText": "\n".join(texts)}


def _recognize_strips(ocr_service: OcrService, img: np.ndarray, regions: list[dict]) -> dict:
    """Recognize a batch of small text strips with the recognition-only model."""
    regions = regions or []
    ocr = ocr_service.get_ocr()
    recognizer = getattr(ocr, "text_recognizer", None)
    if not callable(recognizer) or not regions:
        return {"texts": ["" for _ in regions]}
    h, w = img.shape[:2]
    crops = []
    for region in regions:
        x0 = max(0, int(round(float(region.get("x", 0.0)) * w)))
        y0 = max(0, int(round(float(region.get("y", 0.0)) * h)))
        x1 = min(w, int(round((float(region.get("x", 0.0)) + float(region.get("w", 1.0))) * w)))
        y1 = min(h, int(round((float(region.get("y", 0.0)) + float(region.get("h", 1.0))) * h)))
        crops.append(img[y0:y1, x0:x1])
    try:
        results, elapsed = recognizer(crops)
    except Exception:  # noqa: BLE001 - strips are best-effort
        results, elapsed = [], 0.0
    texts = []
    for index in range(len(regions)):
        if index < len(results) and results[index]:
            texts.append(str(results[index][0]).strip())
        else:
            texts.append("")
    return {"texts": texts, "elapsed": elapsed}

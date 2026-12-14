import cv2
import numpy as np

from mash_cv.core.sampling import _read_region_luma
from mash_cv.core.templates import TemplateStore

# The in-battle Order Change screen draws a bright SELECT marker at these
# server-independent detection centers in the 2560x1440 reference frame.
ORDER_CHANGE_SELECTION_POINT_Y = 368 / 1440
ORDER_CHANGE_SELECTION_SAMPLE_W = 10 / 2560
ORDER_CHANGE_SELECTION_SAMPLE_H = 10 / 1440
ORDER_CHANGE_SELECTION_GLOW_LUMA = 90.0


def _probe_order_change_selection(
    img: np.ndarray,
    slot_x: float,
    slot_y: float = ORDER_CHANGE_SELECTION_POINT_Y,
    server: str | None = None,
) -> dict:
    """Check the exact server-independent SELECT marker center."""
    sample = _read_region_luma(
        img,
        {
            "x": float(slot_x) - ORDER_CHANGE_SELECTION_SAMPLE_W / 2,
            "y": float(slot_y) - ORDER_CHANGE_SELECTION_SAMPLE_H / 2,
            "w": ORDER_CHANGE_SELECTION_SAMPLE_W,
            "h": ORDER_CHANGE_SELECTION_SAMPLE_H,
        },
    )
    if not sample.get("ok"):
        return {
            "ok": False,
            "selected": False,
            "brightCount": 0,
            "sampleLumas": [],
            "error": sample.get("error", "empty_region"),
        }
    samples = [float(sample["meanLuma"])]

    bright_count = sum(luma >= ORDER_CHANGE_SELECTION_GLOW_LUMA for luma in samples)
    selected = bright_count >= 1
    return {
        "ok": True,
        "selected": selected,
        "brightCount": bright_count,
        "sampleLumas": samples,
    }


def _order_change_confirm_enabled(img: np.ndarray) -> bool | None:
    """Sample both ends of the button, clear of the localized label."""
    levels = []
    for x in (0.40, 0.57):
        sample = _read_region_luma(img, {"x": x, "y": 0.85, "w": 0.03, "h": 0.03})
        if not sample["ok"]:
            return None
        levels.append(sample["meanLuma"])
    # CN and JP captures measure ~215 when enabled and ~108 when disabled.
    # Mixed readings and fades are inconclusive.
    if min(levels) >= 180:
        return True
    if all(80 <= value <= 140 for value in levels):
        return False
    return None


def _probe_skill_use_dialog(
    store: TemplateStore,
    img: np.ndarray,
    template_key: str,
    dialog_region: dict,
    dialog_threshold: float,
    confirm_region: dict,
) -> dict:
    tmpl = store.get_template(template_key)

    match = store.match_template_region(
        img,
        tmpl,
        dialog_region,
        dialog_threshold,
        template_key,
    )
    if not match.get("found"):
        return {
            "found": False,
            "score": float(match.get("score", 0.0)),
            "meanLuma": 0.0,
            "region": match.get("region"),
        }

    luma = _read_region_luma(img, confirm_region)
    return {
        "found": True,
        "score": float(match.get("score", 0.0)),
        "meanLuma": float(luma.get("meanLuma", 0.0)),
        "region": match.get("region"),
        "lumaRegion": luma.get("region"),
    }


def _master_panel_open(img: np.ndarray) -> bool | None:
    """Check the horizontal frames of the three icons, independent of their artwork."""
    h, w = img.shape[:2]
    # Normalize only the strip containing the icons to an 800 x 450 reference.
    strip = img[round(h * 165 / 450):round(h * 225 / 450),
                round(w * 540 / 800):round(w * 704 / 800)]
    if not strip.size:
        return None
    gray = cv2.cvtColor(cv2.resize(strip, (164, 60), interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2GRAY)
    edges = cv2.Canny(gray, 50, 100) > 0
    borders = sum(
        edges[y-4:y+5, x-18:x+18].sum(axis=1).max() >= 26
        for x in (27, 82, 137) for y in (9, 51)
    )
    if borders >= 5:
        return True
    if borders <= 1:
        return False
    return None


def _selection_sample(img: np.ndarray) -> list[int]:
    """Compare option contents only to guard against retrying a changed choice."""
    h, w = img.shape[:2]
    content = img[int(h * .36):int(h * .66), int(w * .23):int(w * .79)]
    gray = cv2.cvtColor(content, cv2.COLOR_BGR2GRAY)
    return cv2.resize(gray, (8, 4), interpolation=cv2.INTER_AREA).flatten().tolist()

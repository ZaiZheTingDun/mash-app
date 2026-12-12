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

    bright_count = sum(
        luma >= ORDER_CHANGE_SELECTION_GLOW_LUMA for luma in samples
    )
    selected = bright_count >= 1
    return {
        "ok": True,
        "selected": selected,
        "brightCount": bright_count,
        "sampleLumas": samples,
    }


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

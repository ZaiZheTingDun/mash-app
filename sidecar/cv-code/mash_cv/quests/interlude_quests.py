"""Anchor-based interlude quest list rows and dialogue choice detection."""

import cv2
import numpy as np

from mash_cv.core.templates import TemplateStore
from mash_cv.detection.elements import _find_all_template_matches

# ---------------------------------------------------------------------------
# Interlude quest list rows (02 list / 03-1 stage list)
# ---------------------------------------------------------------------------

INTERLUDE_COST_ANCHOR_TEMPLATE = "interlude/text_cost_label"
INTERLUDE_QUICK_LINK_ANCHOR_TEMPLATE = "interlude/text_quick_link"
INTERLUDE_FREE_QUEST_ANCHOR_TEMPLATE = "interlude/text_free_quest_label"
INTERLUDE_LIST_REGION = {"x": 0.48, "y": 0.10, "w": 0.49, "h": 0.86}
INTERLUDE_COST_ANCHOR_THRESHOLD = 0.90
INTERLUDE_QUICK_LINK_ANCHOR_THRESHOLD = 0.90
INTERLUDE_FREE_QUEST_ANCHOR_THRESHOLD = 0.90
INTERLUDE_TEMPLATE_REFERENCE_WIDTH = 1920.0
INTERLUDE_ROW_ANCHOR_SCALES = (1.0, 0.95, 0.9, 0.85)
INTERLUDE_ACTIONABLE_LUMA = 100.0
# Anchor-relative geometry, calibrated on the 1920x1080 CN capture.
INTERLUDE_NORMAL_ROW = {
    "rowX": -0.080,
    "rowY": -0.100,
    "rowW": 0.470,
    "rowH": 0.200,
    "titleX": -0.002,
    "titleY": -0.062,
    "titleW": 0.205,
    "titleH": 0.034,
}
INTERLUDE_QUICK_ROW = {
    "rowX": -0.070,
    "rowY": -0.137,
    "rowW": 0.470,
    "rowH": 0.190,
    "titleX": 0.020,
    "titleY": -0.085,
    "titleW": 0.205,
    "titleH": 0.034,
}


def _find_interlude_dialogue_choices(img: np.ndarray) -> list[dict]:
    """Return click targets in the dark boxes above the blue bottom borders."""
    h, w = img.shape[:2]
    top, bottom = round(0.19 * h), round(0.62 * h)
    left, right = round(0.19 * w), round(0.75 * w)
    if bottom <= top or right <= left:
        return []
    b, g, r = img[top:bottom, left:right].astype(np.int16).transpose(2, 0, 1)
    blue_edge = ((b > 120) & (b - g > 33) & (g - r > 20)).mean(axis=1) > 0.93
    dark_box = (np.maximum(np.maximum(b, g), r) < 40).mean(axis=1) > 0.8
    rows = np.flatnonzero(blue_edge)
    bands = np.split(rows, np.flatnonzero(np.diff(rows) != 1) + 1)
    points = []
    for band in bands:
        if not max(2, round(0.003 * h)) <= len(band) <= round(0.015 * h):
            continue
        end = int(band[0])
        start = end - round(0.035 * h)
        if start < 0 or dark_box[start : end - max(1, round(0.010 * h))].mean() <= 0.5:
            continue
        points.append({"x": 0.5, "y": (top + end) / h - 0.045})
    return points[:3]


def _interlude_title_signature(gray: np.ndarray, region: dict) -> str:
    """Return a compact 128-bit visual fingerprint for a title region."""
    h, w = gray.shape[:2]
    x0 = max(0, min(w - 1, int(round(region["x"] * w))))
    y0 = max(0, min(h - 1, int(round(region["y"] * h))))
    x1 = max(x0 + 1, min(w, int(round((region["x"] + region["w"]) * w))))
    y1 = max(y0 + 1, min(h, int(round((region["y"] + region["h"]) * h))))
    crop = gray[y0:y1, x0:x1]
    if crop.size == 0:
        return "0" * 32
    crop = cv2.resize(crop, (16, 8), interpolation=cv2.INTER_AREA)
    crop = cv2.equalizeHist(crop)
    mean = float(crop.mean())
    value = 0
    for bit in (crop > mean).flatten():
        value = (value << 1) | int(bool(bit))
    return f"{value:032x}"


def _interlude_row_region(anchor: dict, spec: dict) -> dict:
    return {
        "x": anchor["x"] + spec["rowX"],
        "y": anchor["y"] + spec["rowY"],
        "w": spec["rowW"],
        "h": spec["rowH"],
    }


def _interlude_title_region(anchor: dict, spec: dict) -> dict:
    return {
        "x": anchor["x"] + spec["titleX"],
        "y": anchor["y"] + spec["titleY"],
        "w": spec["titleW"],
        "h": spec["titleH"],
    }


def _find_interlude_quest_rows(store: TemplateStore, img: np.ndarray) -> dict:
    """Find interlude rows in the 02 list / 03-1 stage list.

    Normal rows are anchored on the ``消耗`` label; quick-link rows on the
    ``前往故事的舞台`` banner. Free-quest rows are dropped via their
    ``自由关卡`` label so the runner never selects them.
    """
    cost_anchors: list[dict] = []
    quick_anchors: list[dict] = []
    for scale in INTERLUDE_ROW_ANCHOR_SCALES:
        cost_anchors.extend(
            _find_all_template_matches(
                store,
                img,
                INTERLUDE_COST_ANCHOR_TEMPLATE,
                INTERLUDE_LIST_REGION,
                INTERLUDE_COST_ANCHOR_THRESHOLD,
                template_scale=scale,
                template_reference_width=INTERLUDE_TEMPLATE_REFERENCE_WIDTH,
            )
        )
        quick_anchors.extend(
            _find_all_template_matches(
                store,
                img,
                INTERLUDE_QUICK_LINK_ANCHOR_TEMPLATE,
                INTERLUDE_LIST_REGION,
                INTERLUDE_QUICK_LINK_ANCHOR_THRESHOLD,
                template_scale=scale,
                template_reference_width=INTERLUDE_TEMPLATE_REFERENCE_WIDTH,
            )
        )
    free_anchors = _find_all_template_matches(
        store,
        img,
        INTERLUDE_FREE_QUEST_ANCHOR_TEMPLATE,
        INTERLUDE_LIST_REGION,
        INTERLUDE_FREE_QUEST_ANCHOR_THRESHOLD,
        template_reference_width=INTERLUDE_TEMPLATE_REFERENCE_WIDTH,
    )

    candidates: list[dict] = []
    for match in cost_anchors:
        if any(abs(match["y"] - free["y"]) < 0.12 for free in free_anchors):
            continue
        candidates.append({"kind": "normal", "anchor": match, "spec": INTERLUDE_NORMAL_ROW})
    for match in quick_anchors:
        candidates.append({"kind": "quickLink", "anchor": match, "spec": INTERLUDE_QUICK_ROW})

    candidates.sort(key=lambda item: float(item["anchor"]["score"]), reverse=True)
    kept: list[dict] = []
    for candidate in candidates:
        ay = candidate["anchor"]["y"]
        if any(abs(ay - existing["anchor"]["y"]) < 0.05 for existing in kept):
            continue
        kept.append(candidate)

    gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY) if img.ndim == 3 else img
    h, w = gray.shape[:2]
    rows: list[dict] = []
    for candidate in sorted(kept, key=lambda item: item["anchor"]["y"]):
        anchor = candidate["anchor"]
        spec = candidate["spec"]
        row = _interlude_row_region(anchor, spec)
        title = _interlude_title_region(anchor, spec)
        if row["y"] < 0.08 or row["y"] + row["h"] > 0.97:
            continue
        if title["y"] < 0.06 or title["y"] + title["h"] > 0.96:
            continue
        tx0 = max(0, min(w - 1, int(round(title["x"] * w))))
        ty0 = max(0, min(h - 1, int(round(title["y"] * h))))
        tx1 = max(tx0 + 1, min(w, int(round((title["x"] + title["w"]) * w))))
        ty1 = max(ty0 + 1, min(h, int(round((title["y"] + title["h"]) * h))))
        title_crop = gray[ty0:ty1, tx0:tx1]
        mean_luma = float(title_crop.mean()) if title_crop.size else 0.0
        actionable = mean_luma >= INTERLUDE_ACTIONABLE_LUMA
        signature = _interlude_title_signature(gray, title)
        rows.append(
            {
                "candidateId": f"interlude-row-{len(rows)}",
                "region": row,
                "titleRegion": title,
                "titleSignature": signature,
                "kind": candidate["kind"],
                "actionable": actionable,
                "anchorScore": float(anchor["score"]),
                "meanLuma": mean_luma,
                "meanSaturation": 0.0,
                "meanValue": 0.0,
            }
        )
    return {
        "rows": rows,
        "diagnostics": {
            "normalAnchorCount": len(cost_anchors),
            "quickLinkAnchorCount": len(quick_anchors),
            "freeQuestAnchorCount": len(free_anchors),
            "pairedRowCount": len(rows),
        },
    }

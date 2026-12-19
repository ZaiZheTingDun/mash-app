from typing import Optional

import cv2
import numpy as np

from mash_cv.core.sampling import _nms_candidates
from mash_cv.core.templates import TemplateStore

ITEM_GRID_DEFAULT_ANCHOR_TEMPLATE = "text_servant_avatar_bottom_line"


ITEM_GRID_COLUMNS = 7
ITEM_GRID_COL_PITCH = 266.25 / 2560.0
ITEM_GRID_ROW_PITCH = 284.0 / 1440.0


ITEM_GRID_ANCHOR_COL0_X = 157.0 / 2560.0
ITEM_GRID_CARD_W = 234.0 / 2560.0
ITEM_GRID_CARD_H = 258.0 / 1440.0
ITEM_GRID_ANCHOR_OFFSET_X = 9.0 / 2560.0
ITEM_GRID_ANCHOR_OFFSET_Y = 234.0 / 1440.0
ITEM_GRID_DEFAULT_REGION = {"x": 0.055, "y": 0.251, "w": 0.755, "h": 0.747}


CE_GRID_ANCHOR_TEMPLATE = "enhancement_ce/item_ce_bar_bronze"


def _detect_item_grid_anchors(
    store: TemplateStore,
    img: np.ndarray,
    anchor_template_key: str,
    region: dict,
    edge_threshold: float,
    gray_threshold: float,
    template_reference_width: Optional[float] = None,
) -> tuple[list[dict], Optional[str]]:
    tmpl = store.get_template(anchor_template_key)

    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    roi = img[ry : ry + rh, rx : rx + rw]
    if roi.size == 0:
        return [], "empty_region"

    gray_roi = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    tgray = tmpl if len(tmpl.shape) == 2 else cv2.cvtColor(tmpl, cv2.COLOR_BGR2GRAY)
    tgray = store.scale_static_template_for_image(tgray, img, anchor_template_key, template_reference_width)
    th, tw = tgray.shape[:2]
    if tw > gray_roi.shape[1] or th > gray_roi.shape[0]:
        return [], "region_smaller_than_anchor"

    if anchor_template_key == CE_GRID_ANCHOR_TEMPLATE and th > 2:
        # The scaled CE bar's outer rows blend with the card. Trim both inputs
        # equally so hits still point to the full bar's top, with its original th.
        gray_roi = gray_roi[1:-1]
        tgray = tgray[1:-1]
        edge_res = None
    else:
        edge_roi = cv2.Canny(gray_roi, 80, 160)
        edge_tmpl = cv2.Canny(tgray, 80, 160)
        edge_res = cv2.matchTemplate(edge_roi, edge_tmpl, cv2.TM_CCOEFF_NORMED)
    gray_res = cv2.matchTemplate(gray_roi, tgray, cv2.TM_CCOEFF_NORMED)

    hits = gray_res >= gray_threshold
    if edge_res is not None:
        hits |= edge_res >= edge_threshold
    ys, xs = np.where(hits)
    candidates: list[dict] = []
    for y, x in zip(ys, xs):
        edge_score = float(edge_res[y, x]) if edge_res is not None else 0.0
        gray_score = float(gray_res[y, x])
        score = max(edge_score, gray_score)
        candidates.append(
            {
                "x": (rx + int(x)) / w,
                "y": (ry + int(y)) / h,
                "w": tw / w,
                "h": th / h,
                "score": score,
                "edgeScore": edge_score,
                "grayScore": gray_score,
                "source": "edge" if edge_score >= edge_threshold or edge_score >= gray_score else "gray",
            }
        )
    anchors = _nms_candidates(candidates, (tw / w) * 0.5, (th / h) * 2.0)
    return anchors, None


def _infer_item_grid_cells(
    anchors: list[dict],
    region: dict,
    img_w: int,
    img_h: int,
    *,
    clamp_to_list_top: bool = False,
) -> tuple[list[dict], Optional[dict], Optional[str]]:
    if not anchors:
        return [], None, "no_anchors"

    stable_refs = [
        anchor
        for anchor in anchors
        if float(anchor.get("edgeScore", 0.0)) >= 0.8 or float(anchor.get("grayScore", 0.0)) >= 0.9
    ]
    ref_candidates = stable_refs or anchors
    ref = min(ref_candidates, key=lambda a: (float(a["y"]), float(a["x"])))
    ref_col = int(round((float(ref["x"]) - ITEM_GRID_ANCHOR_COL0_X) / ITEM_GRID_COL_PITCH))
    ref_col = max(0, min(ITEM_GRID_COLUMNS - 1, ref_col))
    ref_card_x = float(ref["x"]) - ITEM_GRID_ANCHOR_OFFSET_X
    ref_card_y = float(ref["y"]) - ITEM_GRID_ANCHOR_OFFSET_Y
    list_top = float(region["y"])
    # The CN anchor is the card's bottom bar, not the same vertical offset as
    # the JP "Servant" bar. Clamp a reference that computes above the visible
    # list to the list top instead of skipping a whole row.
    if ref_card_y < list_top:
        ref_card_y = list_top if clamp_to_list_top else ref_card_y + ITEM_GRID_ROW_PITCH

    row0_y = ref_card_y
    col0_x = ref_card_x - ref_col * ITEM_GRID_COL_PITCH
    cells: list[dict] = []
    row = 0
    while (
        row0_y + row * ITEM_GRID_ROW_PITCH + ITEM_GRID_CARD_H
        <= float(region["y"]) + float(region["h"]) + 0.002
    ):
        y = row0_y + row * ITEM_GRID_ROW_PITCH
        if y < float(region["y"]) - 0.001:
            row += 1
            continue
        for col in range(ITEM_GRID_COLUMNS):
            x = col0_x + col * ITEM_GRID_COL_PITCH
            if x + ITEM_GRID_CARD_W < float(region["x"]) or x > float(region["x"]) + float(region["w"]):
                continue
            cells.append(
                {
                    "row": row,
                    "col": col,
                    "region": {
                        "x": max(0.0, x),
                        "y": max(0.0, y),
                        "w": ITEM_GRID_CARD_W,
                        "h": ITEM_GRID_CARD_H,
                    },
                }
            )
        row += 1
        if row > 8:
            break

    ref_out = dict(ref)
    ref_out["row"] = 0
    ref_out["col"] = ref_col
    return cells, ref_out, None


def _find_item_grid(
    store: TemplateStore, img: np.ndarray, cmd: dict, *, extra_anchor: Optional[dict] = None
) -> dict:
    """Detect a seven-column inventory grid from a caller-provided row anchor."""
    region = cmd.get("region", ITEM_GRID_DEFAULT_REGION)
    anchor_key = str(cmd.get("anchorTemplateKey", ITEM_GRID_DEFAULT_ANCHOR_TEMPLATE))
    edge_threshold = float(cmd.get("anchorEdgeThreshold", 0.50))
    gray_threshold = float(cmd.get("anchorGrayThreshold", 0.85))
    reference_width = cmd.get("anchorTemplateReferenceWidth")

    h, w = img.shape[:2]
    anchors, anchor_error = _detect_item_grid_anchors(
        store,
        img,
        anchor_key,
        region,
        edge_threshold,
        gray_threshold,
        reference_width,
    )
    if extra_anchor is not None:
        anchors.append(extra_anchor)
    cells, reference_anchor, grid_error = _infer_item_grid_cells(
        anchors,
        region,
        w,
        h,
        clamp_to_list_top=anchor_key == ITEM_GRID_DEFAULT_ANCHOR_TEMPLATE,
    )
    fail_reason = anchor_error or grid_error
    return {
        "found": bool(cells),
        "anchors": anchors,
        "referenceAnchor": reference_anchor,
        "gridCells": cells,
        "diagnostics": {
            "failReason": fail_reason,
            "anchorTemplateKey": anchor_key,
            "anchorTemplateReferenceWidth": reference_width,
            "anchorEdgeThreshold": edge_threshold,
            "anchorGrayThreshold": gray_threshold,
            "region": dict(region),
            "anchorCount": len(anchors),
            "gridCellCount": len(cells),
        },
    }

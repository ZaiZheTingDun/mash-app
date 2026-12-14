import os
from typing import Optional

import cv2
import numpy as np

from mash_cv.core.geometry import _crop_template
from mash_cv.core.matching import _resize_template
from mash_cv.core.templates import TemplateStore, _read_template_image
from mash_cv.enhancement.grid import (
    ITEM_GRID_DEFAULT_ANCHOR_TEMPLATE,
    ITEM_GRID_DEFAULT_REGION,
    _find_item_grid,
)


def _find_enhancement_servant_grid(store: TemplateStore, img: np.ndarray, cmd: dict) -> dict:
    region = cmd.get("region", ITEM_GRID_DEFAULT_REGION)
    anchor_key = str(cmd.get("anchorTemplateKey", ITEM_GRID_DEFAULT_ANCHOR_TEMPLATE))
    edge_threshold = float(cmd.get("anchorEdgeThreshold", 0.50))
    gray_threshold = float(cmd.get("anchorGrayThreshold", 0.85))
    face_threshold = float(cmd.get("faceThreshold", cmd.get("threshold", 0.85)))
    template_paths = [str(p) for p in cmd.get("faceTemplatePaths", []) if p]
    template_size = cmd.get("templateSize")
    template_crop = cmd.get("templateCrop")

    grid = _find_item_grid(store, img, cmd)
    anchors = grid["anchors"]
    cells = grid["gridCells"]
    reference_anchor = grid["referenceAnchor"]
    grid_fail_reason = grid["diagnostics"].get("failReason")

    matches: list[dict] = []
    best: Optional[dict] = None
    if not grid_fail_reason and template_paths:
        for template_path in template_paths:
            raw = _read_template_image(template_path, cv2.IMREAD_GRAYSCALE)
            tmpl = _resize_template(raw, template_size)
            tmpl = _crop_template(tmpl, template_crop)
            for cell in cells:
                scored = store.score_template_region(img, tmpl, cell["region"], face_threshold)
                item = {
                    "template": os.path.basename(template_path),
                    "templatePath": template_path,
                    "row": int(cell["row"]),
                    "col": int(cell["col"]),
                    "found": bool(scored["found"]),
                    "score": float(scored["score"]),
                    "x": float(scored["x"]),
                    "y": float(scored["y"]),
                    "region": scored["region"],
                }
                matches.append(item)
                if best is None:
                    best = item
                    continue
                # Score first, then row-major order, then template order.
                if item["score"] > float(best["score"]) + 1e-9:
                    best = item
                elif abs(item["score"] - float(best["score"])) <= 1e-9:
                    if (int(item["row"]), int(item["col"])) < (int(best["row"]), int(best["col"])):
                        best = item

    found = bool(best and best.get("found"))
    fail_reason = None
    if grid_fail_reason:
        fail_reason = grid_fail_reason
    elif not template_paths:
        fail_reason = "no_face_templates"
    elif not found:
        fail_reason = "face_below_threshold"

    return {
        "found": found,
        "x": float(best["x"]) if best else 0.0,
        "y": float(best["y"]) if best else 0.0,
        "score": float(best["score"]) if best else 0.0,
        "best": best if found else best,
        "anchors": anchors,
        "referenceAnchor": reference_anchor,
        "gridCells": cells,
        "matches": matches,
        "diagnostics": {
            "failReason": fail_reason,
            "anchorTemplateKey": anchor_key,
            "anchorEdgeThreshold": edge_threshold,
            "anchorGrayThreshold": gray_threshold,
            "faceThreshold": face_threshold,
            "region": dict(region),
            "anchorCount": len(anchors),
            "gridCellCount": len(cells),
        },
    }

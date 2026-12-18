import os
import time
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


def _build_mask_for_template_region(width: int, height: int, region: dict) -> np.ndarray:
    """Build a 0/255 matching mask covering a normalized template region.

    The enhancement list masks the 2EXP badge area so the underlying card art
    is ignored instead of being mistaken for a mismatch. A zero pixel tells
    ``cv2.matchTemplate`` to ignore that location.
    """
    mask = np.full((height, width), 255, dtype=np.uint8)
    x = max(0, min(width - 1, int(round(float(region.get("x", 0.0)) * width))))
    y = max(0, min(height - 1, int(round(float(region.get("y", 0.0)) * height))))
    w = max(1, min(width - x, int(round(float(region.get("w", 0.0)) * width))))
    h = max(1, min(height - y, int(round(float(region.get("h", 0.0)) * height))))
    mask[y : y + h, x : x + w] = 0
    return mask


_ENHANCEMENT_FACE_TEMPLATE_CACHE_LIMIT = 64


def _enhancement_face_template(
    store: TemplateStore, path: str, template_size: dict, template_crop: dict | None
) -> np.ndarray:
    crop = template_crop or {}
    key = (
        str(path),
        int(template_size.get("w", 0) or 0),
        int(template_size.get("h", 0) or 0),
        round(float(crop.get("x", 0.0)), 4),
        round(float(crop.get("y", 0.0)), 4),
        round(float(crop.get("w", 1.0)), 4),
        round(float(crop.get("h", 1.0)), 4),
    )
    cached = store.enhancement_face_cache.get(key)
    if cached is not None:
        return cached
    raw = _read_template_image(path, cv2.IMREAD_GRAYSCALE)
    tmpl = _crop_template(_resize_template(raw, template_size), template_crop)
    if len(store.enhancement_face_cache) >= _ENHANCEMENT_FACE_TEMPLATE_CACHE_LIMIT:
        store.enhancement_face_cache.clear()
    store.enhancement_face_cache[key] = tmpl
    return tmpl


def _find_enhancement_servant_grid(
    store: TemplateStore,
    img: np.ndarray,
    cmd: dict,
    *,
    server: str = "JP",
) -> dict:
    region = cmd.get("region", ITEM_GRID_DEFAULT_REGION)
    anchor_key = str(cmd.get("anchorTemplateKey", ITEM_GRID_DEFAULT_ANCHOR_TEMPLATE))
    edge_threshold = float(cmd.get("anchorEdgeThreshold", 0.50))
    gray_threshold = float(cmd.get("anchorGrayThreshold", 0.85))
    face_threshold = float(cmd.get("faceThreshold", cmd.get("threshold", 0.85)))
    template_paths = [str(p) for p in cmd.get("faceTemplatePaths", []) if p]
    template_size = cmd.get("templateSize")
    if not template_size:
        # Match the desktop runner: the face assets are authored at the 2560
        # reference width, so derive the pixel size from the frame actually
        # being recognised instead of assuming the reference resolution.
        frame_h, frame_w = img.shape[:2]
        template_size = {
            "w": max(64, int(round(frame_w * 223 / 2560))),
            "h": max(64, int(round(frame_h * 223 / 1440))),
        }
    template_crop = cmd.get("templateCrop")
    mask_region = cmd.get("maskRegion")
    direct_search_threshold = cmd.get("directSearchThreshold")
    collect_timings = bool(cmd.get("timings"))
    skip_grid = bool(cmd.get("skipGrid"))
    use_pyramid = not bool(cmd.get("disablePyramid"))
    started_total = time.monotonic() if collect_timings else 0.0

    if skip_grid:
        # The CN enhancement picker never exposes the avatar bottom-bar anchor
        # (the state overlay covers it), so callers that know the grid cannot
        # contribute skip the ~110ms anchor scan and go straight to the direct
        # portrait search.
        grid_ms = 0.0
        anchors = []
        cells = []
        reference_anchor = None
        grid_fail_reason = "skipped"
    else:
        grid_started = time.monotonic() if collect_timings else 0.0
        grid = _find_item_grid(store, img, cmd)
        grid_ms = (time.monotonic() - grid_started) * 1000.0 if collect_timings else 0.0
        anchors = grid["anchors"]
        cells = grid["gridCells"]
        reference_anchor = grid["referenceAnchor"]
        grid_fail_reason = grid["diagnostics"].get("failReason")
    template_ms = 0.0
    match_ms = 0.0

    matches: list[dict] = []
    best: Optional[dict] = None
    if not grid_fail_reason and template_paths:
        for template_path in template_paths:
            template_started = time.monotonic() if collect_timings else 0.0
            tmpl = _enhancement_face_template(store, template_path, template_size, template_crop)
            template_mask = (
                _build_mask_for_template_region(tmpl.shape[1], tmpl.shape[0], mask_region)
                if mask_region
                else None
            )
            if collect_timings:
                template_ms += (time.monotonic() - template_started) * 1000.0
            for cell in cells:
                match_started = time.monotonic() if collect_timings else 0.0
                scored = store.score_template_region(
                    img, tmpl, cell["region"], face_threshold, mask=template_mask
                )
                elapsed_ms = (
                    (time.monotonic() - match_started) * 1000.0
                    if collect_timings
                    else 0.0
                )
                if collect_timings:
                    match_ms += elapsed_ms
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
                if collect_timings:
                    item["elapsedMs"] = round(elapsed_ms, 1)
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
    # CN card bars vary with rarity/selection state, and a partially visible
    # last row has no complete bottom-bar anchor. Search the actual portrait
    # crop across the list when grid matching misses; keep a stricter threshold
    # than the filtered grid because this searches many more candidate pixels.
    direct_attempted = server == "CN" and not found and bool(template_paths)
    if direct_search_threshold is None:
        direct_threshold = max(0.85, face_threshold)
    else:
        # Debug / tuning callers may search below the production floor.
        direct_threshold = max(0.0, min(1.0, float(direct_search_threshold)))
    direct_ms = 0.0
    if direct_attempted:
        direct_started = time.monotonic() if collect_timings else 0.0
        frame_h, frame_w = img.shape[:2]
        direct_rx = max(0, int(round(region["x"] * frame_w)))
        direct_ry = max(0, int(round(region["y"] * frame_h)))
        direct_rw = max(1, min(int(round(region["w"] * frame_w)), frame_w - direct_rx))
        direct_rh = max(1, min(int(round(region["h"] * frame_h)), frame_h - direct_ry))
        direct_gray = (
            cv2.cvtColor(
                img[direct_ry : direct_ry + direct_rh, direct_rx : direct_rx + direct_rw],
                cv2.COLOR_BGR2GRAY,
            ),
            direct_rx,
            direct_ry,
        )
        for template_path in template_paths:
            direct_template_started = time.monotonic() if collect_timings else 0.0
            tmpl = _enhancement_face_template(store, template_path, template_size, template_crop)
            template_mask = (
                _build_mask_for_template_region(tmpl.shape[1], tmpl.shape[0], mask_region)
                if mask_region
                else None
            )
            scored = store.score_template_region(
                img,
                tmpl,
                region,
                direct_threshold,
                mask=template_mask,
                precomputed_gray=direct_gray,
                pyramid=use_pyramid,
            )
            item = {
                "template": os.path.basename(template_path),
                "templatePath": template_path,
                "row": None,
                "col": None,
                "found": bool(scored["found"]),
                "score": float(scored["score"]),
                "x": float(scored["x"]),
                "y": float(scored["y"]),
                "region": scored["region"],
            }
            if collect_timings:
                item["elapsedMs"] = round(
                    (time.monotonic() - direct_template_started) * 1000.0, 1
                )
            matches.append(item)
            if best is None or item["score"] > float(best["score"]) + 1e-9:
                best = item
        found = bool(best and best.get("found"))
        if collect_timings:
            direct_ms = (time.monotonic() - direct_started) * 1000.0

    fail_reason = None
    if not found:
        if grid_fail_reason:
            fail_reason = grid_fail_reason
        elif not template_paths:
            fail_reason = "no_face_templates"
        else:
            fail_reason = "face_below_threshold"

    diagnostics = {
        "failReason": fail_reason,
        "anchorTemplateKey": anchor_key,
        "anchorEdgeThreshold": edge_threshold,
        "anchorGrayThreshold": gray_threshold,
        "faceThreshold": face_threshold,
        "directSearchAttempted": direct_attempted,
        "directSearchThreshold": direct_threshold if direct_attempted else None,
        "matchMethod": "direct" if best and best["row"] is None else "grid",
        "gridFailReason": grid_fail_reason,
        "gridSkipped": skip_grid,
        "pyramid": use_pyramid,
        "region": dict(region),
        "anchorCount": len(anchors),
        "gridCellCount": len(cells),
    }
    if collect_timings:
        diagnostics["timings"] = {
            "gridMs": round(grid_ms, 1),
            "templateMs": round(template_ms, 1),
            "matchMs": round(match_ms, 1),
            "directSearchMs": round(direct_ms, 1),
            "totalMs": round((time.monotonic() - started_total) * 1000.0, 1),
        }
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
        "templateSize": template_size,
        "diagnostics": diagnostics,
    }

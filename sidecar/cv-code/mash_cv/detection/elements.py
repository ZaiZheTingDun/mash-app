import re
from typing import Optional

import cv2
import numpy as np

from mash_cv.core.config import ScreenConfig
from mash_cv.core.geometry import DEFAULT_REGION
from mash_cv.core.templates import TemplateStore
from mash_cv.core.text import _ocr_region
from mash_cv.ocr.service import OcrService

AP_RECOVERY_ENABLED_ROW_X = 0.35
AP_RECOVERY_ENABLED_ROW_W = 0.40
AP_RECOVERY_ENABLED_ROW_HALF_H = 0.055
AP_RECOVERY_DISABLED_DARK_LUMA = 95
AP_RECOVERY_DISABLED_DARK_FRACTION = 0.55


def _ap_recovery_row_enabled(img: np.ndarray, match: dict) -> dict:
    """Classify whether the AP recovery row around a matched icon is enabled.

    Depleted rows keep the item icon on screen, but the game covers the whole
    row with a stable dark overlay. Looking at the text/description band avoids
    false positives from the icon artwork itself and works for both CN/JP text.
    """
    region = match.get("region") or {}
    h, w = img.shape[:2]
    cy = float(region.get("y", match.get("y", 0.0))) + float(region.get("h", 0.0)) / 2.0
    x1 = max(0, int(round(AP_RECOVERY_ENABLED_ROW_X * w)))
    x2 = min(w, int(round((AP_RECOVERY_ENABLED_ROW_X + AP_RECOVERY_ENABLED_ROW_W) * w)))
    y1 = max(0, int(round((cy - AP_RECOVERY_ENABLED_ROW_HALF_H) * h)))
    y2 = min(h, int(round((cy + AP_RECOVERY_ENABLED_ROW_HALF_H) * h)))
    roi = img[y1:y2, x1:x2]
    if roi.size == 0:
        return {"enabled": False, "darkFraction": 1.0, "meanLuma": 0.0}

    gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    dark_fraction = float(np.mean(gray < AP_RECOVERY_DISABLED_DARK_LUMA))
    mean_luma = float(np.mean(gray))
    return {
        "enabled": dark_fraction < AP_RECOVERY_DISABLED_DARK_FRACTION,
        "darkFraction": dark_fraction,
        "meanLuma": mean_luma,
        "region": {
            "x": x1 / w,
            "y": y1 / h,
            "w": (x2 - x1) / w,
            "h": (y2 - y1) / h,
        },
    }


def _find_element(
    store: TemplateStore,
    img: np.ndarray,
    template_key: str,
    region: dict,
    threshold: float,
    require_ap_recovery_enabled: bool = False,
    template_reference_width: Optional[float] = None,
) -> dict:
    tmpl = store.get_template(template_key)
    result = store.match_template_region(
        img,
        tmpl,
        region,
        threshold,
        template_key,
        template_reference_width,
    )
    if result.get("found") and require_ap_recovery_enabled:
        enabled = _ap_recovery_row_enabled(img, result)
        result["apRecoveryRow"] = enabled
        if not enabled["enabled"]:
            result["found"] = False
    return result


def _find_all_template_matches(
    store: TemplateStore,
    img: np.ndarray,
    template_key: str,
    region: dict,
    threshold: float,
    template_scale: float = 1.0,
    width_scales: tuple[float, ...] = (1.0,),
    template_reference_width: Optional[float] = None,
) -> list[dict]:
    """Return vertically distinct matches for one static UI label."""
    tmpl = store.get_template(template_key)
    tmpl = store.scale_static_template_for_image(tmpl, img, template_key, template_reference_width)
    if abs(template_scale - 1.0) > 1e-6:
        tmpl = cv2.resize(
            tmpl,
            None,
            fx=template_scale,
            fy=template_scale,
            interpolation=cv2.INTER_AREA if template_scale < 1.0 else cv2.INTER_CUBIC,
        )
    h, w = img.shape[:2]
    rx = max(0, int(round(float(region["x"]) * w)))
    ry = max(0, int(round(float(region["y"]) * h)))
    rw = max(1, min(int(round(float(region["w"]) * w)), w - rx))
    rh = max(1, min(int(round(float(region["h"]) * h)), h - ry))
    crop = img[ry : ry + rh, rx : rx + rw]
    if crop.size == 0:
        return []
    gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY) if crop.ndim == 3 else crop
    matches: list[dict] = []
    for scale in width_scales:
        th, base_w = tmpl.shape[:2]
        tw = max(1, round(base_w * scale))
        if tw > gray.shape[1] or th > gray.shape[0]:
            continue
        scaled = (
            tmpl
            if tw == base_w
            else cv2.resize(
                tmpl,
                (tw, th),
                interpolation=cv2.INTER_AREA if scale < 1.0 else cv2.INTER_CUBIC,
            )
        )
        result = cv2.matchTemplate(gray, scaled, cv2.TM_CCOEFF_NORMED)
        while True:
            _, max_val, _, max_loc = cv2.minMaxLoc(result)
            score = float(max_val)
            if score < threshold:
                break
            x, y = max_loc
            matches.append(
                {
                    "x": (rx + x) / w,
                    "y": (ry + y) / h,
                    "w": tw / w,
                    "h": th / h,
                    "score": score,
                }
            )
            x0 = max(0, x - tw // 2)
            y0 = max(0, y - th)
            x1 = min(result.shape[1], x + tw // 2)
            y1 = min(result.shape[0], y + th)
            result[y0:y1, x0:x1] = -1.0
    if len(width_scales) == 1:
        return sorted(matches, key=lambda match: (match["y"], match["x"]))
    # Different title widths can match the same row. Keep its strongest match.
    distinct: list[dict] = []
    for match in sorted(matches, key=lambda match: match["score"], reverse=True):
        if not any(abs(match["y"] - other["y"]) < match["h"] for other in distinct):
            distinct.append(match)
    return sorted(distinct, key=lambda match: (match["y"], match["x"]))


def _probe_template(store: TemplateStore, img: np.ndarray, cmd: dict) -> dict:
    """Match one UI template inside a small region for fast polling loops.

    The scaled template is cached per store so repeated 10-30 ms probes do not
    re-read and rescale the PNG each call.
    """
    h, w = img.shape[:2]
    region = cmd.get("region") or {}
    region = {
        "x": float(region.get("x", 0.0)),
        "y": float(region.get("y", 0.0)),
        "w": float(region.get("w", 1.0)),
        "h": float(region.get("h", 1.0)),
    }
    threshold = float(cmd.get("threshold", 0.80))
    template_key = str(cmd.get("templateKey", ""))
    template_path = cmd.get("templatePath")
    if not template_key and not template_path:
        return {"found": False, "score": 0.0, "error": "missing template"}
    if not template_path:
        path = store.template_path_for_key(template_key)
        if path is None:
            return {"found": False, "score": 0.0, "error": f"template not found: {template_key}"}
    else:
        path = str(template_path)
    reference_width = cmd.get("templateReferenceWidth")
    cache_key = (path, w, h, float(reference_width or 0.0))
    template = store.probe_cache.get(cache_key)
    if template is None:
        raw = cv2.imread(path, cv2.IMREAD_GRAYSCALE)
        if raw is None:
            return {"found": False, "score": 0.0, "error": f"template load failed: {path}"}
        if reference_width:
            scale = w / float(reference_width)
            if abs(scale - 1.0) > 1e-3:
                raw = cv2.resize(
                    raw,
                    (max(1, round(raw.shape[1] * scale)), max(1, round(raw.shape[0] * scale))),
                    interpolation=cv2.INTER_AREA,
                )
        template = raw
        if len(store.probe_cache) > 64:
            store.probe_cache.clear()
        store.probe_cache[cache_key] = template
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    roi = img[ry : ry + rh, rx : rx + rw]
    if roi.size == 0:
        return {"found": False, "score": 0.0, "error": "empty region"}
    gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY) if roi.ndim == 3 else roi
    th, tw = template.shape[:2]
    if th > gray.shape[0] or tw > gray.shape[1]:
        return {"found": False, "score": 0.0, "error": "template larger than region"}
    result = cv2.matchTemplate(gray, template, cv2.TM_CCOEFF_NORMED)
    _, score, _, loc = cv2.minMaxLoc(result)
    left = rx + int(loc[0])
    top = ry + int(loc[1])
    return {
        "found": float(score) >= threshold,
        "score": float(score),
        "x": (left + tw / 2.0) / w,
        "y": (top + th / 2.0) / h,
        "region": {
            "x": left / w,
            "y": top / h,
            "w": tw / w,
            "h": th / h,
        },
        "templateSize": {"w": tw, "h": th},
    }


def _named_targets(screen: dict) -> list[tuple[str, dict]]:
    targets: list[tuple[str, dict]] = []
    detect = screen.get("detect")
    if isinstance(detect, dict):
        targets.append(("detect", detect))
        template = detect.get("template")
        if template:
            targets.append((str(template), detect))
    for element_name, element in screen.get("elements", {}).items():
        if isinstance(element, dict):
            targets.append((str(element_name), element))

    for variant_name, variant in screen.get("variants", {}).items():
        if not isinstance(variant, dict):
            continue
        prefix = f"variants.{variant_name}"
        variant_detect = variant.get("detect")
        if isinstance(variant_detect, dict):
            targets.append((f"{prefix}.detect", variant_detect))
            template = variant_detect.get("template")
            if template:
                targets.append((str(template), variant_detect))
                targets.append((f"{prefix}.{template}", variant_detect))
        for element_name, element in variant.get("elements", {}).items():
            if isinstance(element, dict):
                targets.append((str(element_name), element))
                targets.append((f"{prefix}.{element_name}", element))
                targets.append((f"{prefix}.elements.{element_name}", element))
    return targets


def _find_named_target(screen: dict, element_name: str) -> dict | None:
    matches = [target for name, target in _named_targets(screen) if name == element_name]
    if matches:
        return matches[0]
    return None


def _find_element_by_name(
    ocr_service: OcrService,
    settings: ScreenConfig,
    store: TemplateStore,
    img: np.ndarray,
    screen_name: str,
    element_name: str,
) -> dict:
    screen = settings.config.get("screens", {}).get(screen_name)
    if not screen:
        return {"found": False, "error": f"unknown screen: {screen_name}"}
    element = _find_named_target(screen, element_name)
    if not element:
        return {
            "found": False,
            "error": f"unknown element: {screen_name}.{element_name}",
        }
    if pattern := element.get("textPattern"):
        fragments = _ocr_region(ocr_service, img, element["region"]).get("fragments", [])
        for fragment in fragments:
            content = re.sub(r"\s+", "", fragment["text"])
            score = fragment["ocrConfidence"]
            if score >= 0.8 and re.fullmatch(pattern, content):
                box = fragment["region"]
                return {
                    "found": True,
                    "score": score,
                    "x": box["x"] + box["w"] / 2,
                    "y": box["y"] + box["h"] / 2,
                    "region": box,
                }
        return {"found": False}
    template_key = element.get("template")
    if not template_key:
        return {"found": False, "error": "element missing 'template'"}
    if screen_name == "FriendPointSummon" and img.shape[1] / img.shape[0] > 1.8:
        # CN centers the banner/dialog, but places the title at the right HUD edge.
        width = 1080 * img.shape[1] / img.shape[0]
        region = element["region"].copy()
        offset = (width - 1920) / 2
        if element_name == "screen_grand_summon":
            offset += min(offset, 120)
        region["x"] = (offset + region["x"] * 1920) / width
        region["w"] *= 1920 / width
        match = _find_element(store, img, template_key, region, element["threshold"],
                              template_reference_width=width)
        if element_name == "screen_grand_summon" and not match["found"]:
            return _find_element(store, img, "summon_friends_point/inventory_summon", region,
                                 element["threshold"], template_reference_width=width)
        return match
    if element.get("masked"):
        tmpl = store.get_template(template_key)
        return store.score_template_region(
            img,
            tmpl,
            element.get("region", DEFAULT_REGION),
            float(element.get("threshold", 0.8)),
            template_key,
            template_scale=float(element.get("templateScale", 1.0)),
            template_reference_width=element.get("templateReferenceWidth"),
        )
    return _find_element(
        store,
        img,
        template_key,
        element.get("region", DEFAULT_REGION),
        float(element.get("threshold", 0.8)),
        template_reference_width=element.get("templateReferenceWidth"),
    )

from typing import Optional

import cv2
import numpy as np

from mash_cv.core.config import ScreenConfig
from mash_cv.core.diagnostics import begin_candidate, record_label_luma
from mash_cv.core.geometry import DEFAULT_REGION
from mash_cv.core.templates import TemplateStore
from mash_cv.detection.elements import _match_template_spec


def _battle_label_dimmed(
    store: TemplateStore, img: np.ndarray, tmpl: np.ndarray, detect: dict, match: dict
) -> bool:
    """Only reject a match when the label strokes are measurably dimmed."""
    rule = detect.get("labelLuma")
    region = match.get("region")
    if not isinstance(rule, dict) or not region:
        return False
    cutoff, minimum = rule.get("templateThreshold"), rule.get("minMean")
    if not all(type(v) in (int, float) and 0 <= v <= 255 for v in (cutoff, minimum)):
        return False

    label = store.scale_static_template_for_image(
        tmpl, img, detect["template"], detect.get("templateReferenceWidth")
    )
    height, width = img.shape[:2]
    x, y = round(region["x"] * width), round(region["y"] * height)
    w, h = round(region["w"] * width), round(region["h"] * height)
    if (h, w) != label.shape or x < 0 or y < 0 or x + w > width or y + h > height:
        return False
    strokes = label > cutoff
    if not strokes.any():
        return False
    gray = cv2.cvtColor(img[y : y + h, x : x + w], cv2.COLOR_BGR2GRAY)
    mean = float(gray[strokes].mean())
    dimmed = mean < minimum
    record_label_luma(detect["template"], mean, minimum, dimmed=dimmed)
    return dimmed


def _resolve_required_elements(screen: dict, detect: dict) -> dict:
    """Resolve main-variant elements after server overrides, including for diagnostics."""
    required = detect.get("requiredTemplates")
    if not isinstance(required, list) or not required:
        return detect
    elements = screen.get("variants", {}).get("main", {}).get("elements", {})
    # Keep unresolved entries in the AND condition so a missing button cannot pass.
    resolved = [
        elements.get(probe["element"]) if isinstance(probe, dict) and "element" in probe else probe
        for probe in required
    ]
    return {**detect, "requiredTemplates": resolved}


def _detect_screen(
    settings: ScreenConfig,
    store: TemplateStore,
    img: np.ndarray,
    screen_names: Optional[list[str]] = None,
) -> dict:
    best_name = "Unknown"
    best_score = 0.0
    best_priority = 0
    for screen_name, spec in settings.config.get("screens", {}).items():
        if screen_names is not None and screen_name not in screen_names:
            continue
        det = spec.get("detect")
        if not det:
            continue
        det = _resolve_required_elements(spec, det)
        begin_candidate(screen_name, det)
        threshold = float(det.get("threshold", 0.85))
        region = det.get("region", DEFAULT_REGION)
        template_options = det.get("templateOptions")
        required_templates = det.get("requiredTemplates")
        if isinstance(template_options, list) and template_options:
            result = _match_template_spec(store, img, det, threshold)
            screen_score = float(result.get("score", 0.0)) if result.get("found") else 0.0
        elif isinstance(required_templates, list) and required_templates:
            required_scores: list[float] = []
            for required in required_templates:
                if not isinstance(required, dict):
                    required_scores = []
                    break
                result = _match_template_spec(store, img, required, threshold)
                if not result.get("found"):
                    required_scores = []
                    break
                required_scores.append(float(result.get("score", 0.0)))
            screen_score = min(required_scores) if required_scores else 0.0
        # Accept either a single ``template`` string or a ``templates``
        # list. The list form lets one screen carry multiple variant
        # templates (e.g. CN's friend-request prompt has both a light and
        # a dark background skin) — we run all variants and keep the
        # highest score, treating them as alternatives. Falls back to the
        # legacy single-template form if neither is present.
        else:
            keys: list[str] = []
            if isinstance(det.get("templates"), list):
                keys = [str(k) for k in det["templates"] if k]
            elif det.get("template"):
                keys = [str(det["template"])]
            screen_score = 0.0
            for key in keys:
                tmpl = store.get_template(key)
                result = store.match_template_region(
                    img,
                    tmpl,
                    region,
                    threshold,
                    key,
                    det.get("templateReferenceWidth"),
                )
                if not result.get("found"):
                    continue
                if (
                    screen_name == "Battle"
                    and key == det.get("template")
                    and _battle_label_dimmed(store, img, tmpl, det, result)
                ):
                    continue
                screen_score = max(screen_score, float(result.get("score", 0.0)))
        priority = int(det.get("priority", 0))
        if screen_score > 0.0 and (
            priority > best_priority or (priority == best_priority and screen_score > best_score)
        ):
            best_score = screen_score
            best_name = screen_name
            best_priority = priority
    return {"screen": best_name, "score": best_score}

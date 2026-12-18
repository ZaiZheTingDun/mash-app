from typing import Optional

import numpy as np

from mash_cv.core.config import ScreenConfig
from mash_cv.core.diagnostics import begin_candidate
from mash_cv.core.geometry import DEFAULT_REGION
from mash_cv.core.templates import TemplateStore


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
        if isinstance(template_options, list) and template_options:
            screen_score = 0.0
            # Options are intentionally ordered. The battle-speed detector,
            # for example, must accept the double-arrow template before the
            # single arrow that is also present inside it.
            for option in template_options:
                if not isinstance(option, dict) or not option.get("template"):
                    continue
                key = str(option["template"])
                tmpl = store.get_template(key)
                if option.get("masked"):
                    result = store.score_template_region(
                        img,
                        tmpl,
                        option.get("region", region),
                        float(option.get("threshold", threshold)),
                        key,
                        template_scale=float(option.get("templateScale", 1.0)),
                        template_reference_width=option.get("templateReferenceWidth"),
                    )
                else:
                    result = store.match_template_region(
                        img,
                        tmpl,
                        option.get("region", region),
                        float(option.get("threshold", threshold)),
                        key,
                        option.get("templateReferenceWidth"),
                    )
                if result.get("found"):
                    screen_score = float(result.get("score", 0.0))
                    break
        else:
            required_templates = det.get("requiredTemplates")
        if (
            not (isinstance(template_options, list) and template_options)
            and isinstance(required_templates, list)
            and required_templates
        ):
            required_scores: list[float] = []
            for required in required_templates:
                if not isinstance(required, dict):
                    required_scores = []
                    break
                key = required.get("template")
                if not key:
                    required_scores = []
                    break
                tmpl = store.get_template(str(key))
                result = store.match_template_region(
                    img,
                    tmpl,
                    required.get("region", DEFAULT_REGION),
                    float(required.get("threshold", threshold)),
                    str(key),
                    required.get("templateReferenceWidth"),
                )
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
        elif not (isinstance(template_options, list) and template_options):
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
                if result.get("found"):
                    score = float(result.get("score", 0.0))
                    if score > screen_score:
                        screen_score = score
        priority = int(det.get("priority", 0))
        if screen_score > 0.0 and (
            priority > best_priority or (priority == best_priority and screen_score > best_score)
        ):
            best_score = screen_score
            best_name = screen_name
            best_priority = priority
    return {"screen": best_name, "score": best_score}

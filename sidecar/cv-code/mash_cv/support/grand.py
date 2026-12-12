from typing import Optional

import cv2
import numpy as np

from mash_cv.core.templates import TemplateStore


# The red craft-essence icon above the three Grand CE slots is a
# fixed UI element, unlike the avatar ribbon's text and bright flourish.
# Dimensions/offsets come from the 2560×1440 fixture. Search only the
# icon's projected position in each confirmed support row.
SUPPORT_GRAND_BADGE_TEMPLATE = "shared/icon_grand_craft_essence"


SUPPORT_GRAND_BADGE_DX = -0.678125
SUPPORT_GRAND_BADGE_DY = -0.01597222222222222
SUPPORT_GRAND_BADGE_W = 43 / 2560
SUPPORT_GRAND_BADGE_H = 50 / 1440
SUPPORT_GRAND_BADGE_ROI_PAD_X = 0.006
SUPPORT_GRAND_BADGE_ROI_PAD_Y = 0.008


# Real Grand rows score 0.939–1.000 at 2560/1920/1280 widths;
# ordinary rows in the negative fixtures peak at 0.264.
SUPPORT_GRAND_BADGE_MATCH_THRESHOLD = 0.80


def _support_grand_badge_scores_per_anchor(
    store: TemplateStore,
    img: np.ndarray, button_anchors: list[dict]
) -> list[Optional[float]]:
    """Per-row scores for the Grand layout's red craft-essence icon.

    Project a small search ROI from each confirm-button anchor, resize
    the shared template to the current frame's normalized icon size,
    and return its best TM_CCOEFF_NORMED score. A float is a completed
    probe; None means the ROI is too clipped to fit the template.
    Only this fixed row position can establish Grand visibility; a
    matching icon elsewhere on the screen is not sufficient.
    """
    h, w = img.shape[:2]
    scores: list[Optional[float]] = [None] * len(button_anchors)
    if h == 0 or w == 0 or not button_anchors:
        return scores
    template = store.get_template(SUPPORT_GRAND_BADGE_TEMPLATE)
    target_tw = max(1, int(round(SUPPORT_GRAND_BADGE_W * w)))
    target_th = max(1, int(round(SUPPORT_GRAND_BADGE_H * h)))
    if target_tw <= 1 or target_th <= 1:
        return scores
    scaled_template = cv2.resize(
        template, (target_tw, target_th), interpolation=cv2.INTER_AREA
    )
    pad_x_px = int(round(SUPPORT_GRAND_BADGE_ROI_PAD_X * w))
    pad_y_px = int(round(SUPPORT_GRAND_BADGE_ROI_PAD_Y * h))
    for i, anchor in enumerate(button_anchors):
        try:
            ax = float(anchor["x"])
            ay = float(anchor["y"])
        except (KeyError, TypeError, ValueError):
            continue
        # Top-left of the expected badge in pixels, then expanded by
        # the slack pad in each direction so matchTemplate has room
        # to slide and absorb minor frame-to-frame jitter.
        badge_left_px = int(round((ax + SUPPORT_GRAND_BADGE_DX) * w))
        badge_top_px = int(round((ay + SUPPORT_GRAND_BADGE_DY) * h))
        x0 = max(0, badge_left_px - pad_x_px)
        y0 = max(0, badge_top_px - pad_y_px)
        x1 = min(w, badge_left_px + target_tw + pad_x_px)
        y1 = min(h, badge_top_px + target_th + pad_y_px)
        if x1 - x0 < target_tw or y1 - y0 < target_th:
            continue
        roi = img[y0:y1, x0:x1]
        if roi.size == 0:
            continue
        # Templates are stored grayscale (see ``_load_templates``), so
        # match the ROI's channel count or matchTemplate refuses with
        # a type-mismatch assert.
        if roi.ndim == 3:
            roi = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
        result = cv2.matchTemplate(roi, scaled_template, cv2.TM_CCOEFF_NORMED)
        scores[i] = float(result.max())
    return scores


def _support_grand_section_visible_from_scores(
    scores: Optional[list[Optional[float]]],
) -> Optional[bool]:
    """Aggregate the per-anchor scores into the runner's "is the Grand
    section still on screen?" bool. ``None`` flows through when no
    probe result was supplied. When no anchor cleared the
    threshold, returns ``False`` — that's the runner's "section
    exhausted" signal and is what lets it stop scrolling early."""
    if scores is None:
        return None
    return any(
        s is not None and s >= SUPPORT_GRAND_BADGE_MATCH_THRESHOLD for s in scores
    )

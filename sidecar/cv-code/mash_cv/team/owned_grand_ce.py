"""Recognize the CN owned-grand CE dialog on an immutable frame."""

import cv2
import numpy as np

from mash_cv.core.templates import ce_artwork_paths
from mash_cv.host.io import read_image


REFERENCE_WIDTH = 1920
REFERENCE_HEIGHT = 1080
TITLE_REGION = (756, 120, 1168, 226)
TITLE_CENTER = (962, 175)
# Shared silver-button artwork is text-free. Search the portion of the left
# button beside the label so a match also locates a safe point to tap.
CANCEL_REGION = (725, 809, 822, 880)
DIALOG_BUTTON_REFERENCE_WIDTH = 2560
CE_RECTANGLES = ((444, 401, 726, 530), (819, 401, 1101, 530), (1195, 401, 1477, 530))
EMPTY_SLOT_NAMES = ("empty_normal", "empty_bond", "empty_reward")
ARTWORK_MATCH = .82
ARTWORK_DIFFERENT = .58


def _resize(image, width, height):
    interpolation = cv2.INTER_AREA if width < image.shape[1] else cv2.INTER_CUBIC
    return cv2.resize(image, (width, height), interpolation=interpolation)


def _match(image, template):
    height, width = template.shape[:2]
    if height > image.shape[0] or width > image.shape[1] or float(template.std()) < 2:
        return 0.0, (0, 0)
    scores = cv2.matchTemplate(image, template, cv2.TM_CCOEFF_NORMED)
    _, score, _, (x, y) = cv2.minMaxLoc(scores)
    return float(score), (x + width // 2, y + height // 2)


def _find_anchor(frame, template, region, offset=(0, 0), *, template_reference_width=REFERENCE_WIDTH):
    x0, y0, x1, y1 = region
    height, width = frame.shape
    sx, sy = width / REFERENCE_WIDTH, height / REFERENCE_HEIGHT
    dx, dy = offset
    left, top = round(x0 * sx) + dx, round(y0 * sy) + dy
    crop = frame[max(0, top):round(y1 * sy) + dy, max(0, left):round(x1 * sx) + dx]
    if crop.size == 0:
        return None
    template_scale = REFERENCE_WIDTH / template_reference_width
    template = _resize(template, max(1, round(template.shape[1] * sx * template_scale)),
                       max(1, round(template.shape[0] * sy * template_scale)))
    score, (x, y) = _match(crop, template)
    if score < .88:
        return None
    return max(0, left) + x, max(0, top) + y


def _card_score(card, template):
    # Card artwork assets are the same 150x68 strips used on the formation
    # screen. The modal can overlay the bond crest and MLB star in the corners.
    target = _resize(template, card.shape[1], card.shape[0])
    height, width = target.shape
    inset = target[round(.25 * height):round(.71 * height),
                   round(.12 * width):round(.85 * width)]
    return _match(card, inset)[0]


def _has_artwork_border(frame, left, top, right, bottom):
    # Four edges of a loaded rectangular card stand out from the modal panel.
    # A missing crop or a low-detail loading panel supplies no such evidence.
    step = max(1, round(frame.shape[1] / REFERENCE_WIDTH * 3))
    if left - step < 0 or top - step < 0 or right + step >= frame.shape[1] or bottom + step >= frame.shape[0]:
        return False
    card = frame[top:bottom, left:right]
    if float(card.std()) < 20:
        return False
    margin = 4 * step
    xs = slice(left + margin, right - margin)
    ys = slice(top + margin, bottom - margin)
    edges = [
        (frame[top + step, xs], frame[top - step, xs]),
        (frame[bottom - step, xs], frame[bottom + step, xs]),
        (frame[ys, left + step], frame[ys, left - step]),
        (frame[ys, right - step], frame[ys, right + step]),
    ]
    return sum(np.median(np.abs(a.astype(np.float32) - b)) >= 25 for a, b in edges) >= 3


def _has_empty_slot(card, template, sx, sy):
    if template is None:
        return False
    # The real empty placeholders share a frame, but the bond and reward
    # columns draw different text over their center emblem.
    width = max(1, round(template.shape[1] * sx))
    height = max(1, round(template.shape[0] * sy))
    return _match(card, _resize(template, width, height))[0] >= .92


def recognize_owned_grand_ce(image, expectations, title, cancel, empty_templates=None):
    """Return the cancel anchor and evidence for the three columns, in order."""
    frame = cv2.cvtColor(image, cv2.COLOR_BGR2GRAY)
    height, width = frame.shape
    result = {"popupPresent": False, "cancel": None, "slots": None}
    title_center = _find_anchor(frame, title, TITLE_REGION)
    if title_center is None:
        return result
    result["popupPresent"] = True
    sx, sy = width / REFERENCE_WIDTH, height / REFERENCE_HEIGHT
    dx = title_center[0] - round(TITLE_CENTER[0] * sx)
    dy = title_center[1] - round(TITLE_CENTER[1] * sy)
    cancel_center = _find_anchor(frame, cancel, CANCEL_REGION, (dx, dy),
                                 template_reference_width=DIALOG_BUTTON_REFERENCE_WIDTH)
    if cancel_center is None:
        return result
    result["cancel"] = {"x": cancel_center[0] / width, "y": cancel_center[1] / height}
    if expectations is None:
        return result

    templates = {}
    for item in expectations:
        ce_id = item["id"]
        if ce_id is not None and (path := item.get("templatePath")) and ce_id not in templates:
            templates[ce_id] = [
                artwork for candidate in ce_artwork_paths(path)
                if (artwork := read_image(candidate, cv2.IMREAD_GRAYSCALE)) is not None
            ]

    slots = []
    empty_templates = empty_templates if empty_templates is not None else (None, None, None)
    for expectation, (x0, y0, x1, y1), empty_template in zip(
        expectations, CE_RECTANGLES, empty_templates, strict=True
    ):
        ce_id = expectation["id"]
        evidence = {"templateAvailable": ce_id is None or bool(templates.get(ce_id)),
                    "observed": "unknown", "matchedId": None}
        slots.append(evidence)
        if ce_id is None:
            continue
        left, right = round(x0 * sx) + dx, round(x1 * sx) + dx
        top, bottom = round(y0 * sy) + dy, round(y1 * sy) + dy
        if 0 <= left < right <= width and 0 <= top < bottom <= height:
            card = frame[top:bottom, left:right]
            # Two matching portraits of one CE must not look like two different CEs.
            scores = {key: max(_card_score(card, art) for art in artworks)
                      for key, artworks in templates.items() if artworks}
            strong_matches = [key for key, score in scores.items() if score >= ARTWORK_MATCH]
            if len(strong_matches) == 1:
                evidence.update(observed="matchedArtwork", matchedId=strong_matches[0])
            elif not strong_matches and _has_empty_slot(card, empty_template, sx, sy):
                evidence["observed"] = "empty"
            elif not strong_matches and _has_artwork_border(frame, left, top, right, bottom):
                evidence["observed"] = (
                    "differentArtwork" if scores.get(ce_id, 1.0) < ARTWORK_DIFFERENT else "occupied"
                )
    result["slots"] = slots
    return result

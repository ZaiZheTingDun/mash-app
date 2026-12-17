"""Recognize AP controls on one snapshot. Never treat a generic button as consent."""

import cv2
import numpy as np

from mash_cv.core.templates import TemplateStore
from mash_cv.detection.elements import _find_all_template_matches, _find_element
from mash_cv.digits.classifier import get_digit_classifier


def _region(img: np.ndarray, x1: float, y1: float, x2: float, y2: float) -> np.ndarray:
    h, w = img.shape[:2]
    return img[round(y1*h):round(y2*h), round(x1*w):round(x2*w)]


def _rows(img: np.ndarray, labels: list[dict], icons: dict) -> dict | None:
    # Top rows: quartz, gold, silver. Bottom rows: silver, bronze, copper.
    # A partially clipped row can still contribute its label during scrolling.
    for page, first, keys in (
        ("top", .324, ("rainbow", "gold", "silver")),
        ("bottom", .358, ("silver", "bronze", "copper")),
    ):
        rows = []
        matching = 0
        for pos, key in enumerate(keys):
            y = first + pos * .205
            if any(abs(m["y"] + m["h"] / 2 - y) < .010 for m in labels):
                matching += 1
            icon = icons.get(key)
            if not icon or abs(icon["y"] + .082 - y) > .012:
                break
            rows.append({"item": key, "x": icon["x"], "y": icon["y"],
                         "enabled": icon["apRecoveryRow"]["enabled"]})
        # A single label can fade below threshold at 720p. Still require
        # three aligned item icons and two independently matched labels.
        if len(rows) == 3 and matching >= 2:
            return {"view": "list", "page": page, "rows": rows}
    return None


def _read_number(gray: np.ndarray) -> int | None:
    # White outlined digits on the translucent blue pane. Reject split or
    # ambiguous glyphs rather than interpreting just the readable suffix.
    mask = cv2.inRange(gray, 197, 255)
    _, _, stats, _ = cv2.connectedComponentsWithStats(mask)
    glyphs = []
    for x, y, w, h, area in sorted(stats[1:].tolist()):
        if area < 3:
            continue
        if y == 0 or y + h == mask.shape[0] or h < .42 * mask.shape[0] or w > h:
            return None
        prediction = get_digit_classifier().predict(mask[y:y+h, x:x+w])
        if prediction.digit is None:
            return None
        glyphs.append(prediction.label)
    if not glyphs or glyphs[0] == "0" or len(glyphs) > 2:
        return None
    return int("".join(glyphs))


def _quantity(img: np.ndarray) -> int | None:
    # The game initially positions its slider at the minimum. The number
    # beside the slider and the amount in the sentence must agree. Neither
    # a missing read nor an adjusted slider falls back to one.
    white = _region(img, .325, .410, .333, .424)
    track = _region(img, .351, .415, .636, .421)
    if white.mean() < 185 or track.mean() > 99:
        return None
    gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
    minimum = _read_number(_region(gray, .193, .390, .242, .451))
    if minimum is None:
        return None
    # The consumption line is centered. Locate the number between the colon
    # and the unit, with the slight CN/JP difference in text length.
    line = _region(gray, .551, .481, .641, .537)
    _, _, boxes, _ = cv2.connectedComponentsWithStats(cv2.inRange(line, 197, 255))
    digits = []
    for x, y, width, height, area in sorted(boxes[1:].tolist()):
        # Skip the short strokes of the surrounding punctuation and unit.
        if height < .023 * img.shape[0] or width > .016 * img.shape[1]:
            continue
        center = .551 + (x + width / 2) / img.shape[1]
        if .574 <= center <= (.612 if minimum >= 10 else .602):
            digits.append((x, x + width))
    if len(digits) != len(str(minimum)):
        return None
    amount = _read_number(line[:, digits[0][0]:digits[-1][1]])
    return amount if amount == minimum else None


def _color_fraction(crop: np.ndarray, low_h: int, high_h: int) -> float:
    hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
    mask = cv2.inRange(hsv, (low_h, 135, 125), (high_h, 255, 255))
    return float(np.mean(mask > 0))


def _single_use_dialog(img: np.ndarray) -> str | None:
    # Gold and quartz are the only single-item AP dialogs. Both display a
    # green 100% recovery line and a yellow resulting AP count. Only quartz
    # also has a warning box and both lines are shifted up to make room.
    warning = _color_fraction(_region(img, .26, .584, .74, .692), 17, 40)
    for name, shift in (("gold", 0), ("rainbow", .084)):
        if (name == "gold" and warning > .005) or (name == "rainbow" and warning < .025):
            continue
        amount = _region(img, .343, .319 - shift, .675, .389 - shift)
        after = _region(img, .509, .529 - shift, .611, .595 - shift)
        if _color_fraction(amount, 39, 78) > .048 and _color_fraction(after, 17, 40) > .021:
            return name
    return None


def probe_controls(store: TemplateStore, img: np.ndarray, request: dict, ap_title: bool) -> dict:
    region = request["itemsRegion"]
    labels = []
    for key, width in request["labelProbes"]:
        hits = _find_all_template_matches(store, img, key, region, .8, template_reference_width=width)
        if len(hits) > len(labels):
            labels = hits
    icons = {}
    for item, key in request["items"].items():
        icon = _find_element(store, img, key, region, request["itemThreshold"], True)
        if "apRecoveryRow" in icon:
            icons[item] = icon

    if ap_title and len(labels) >= 2:
        rows = _rows(img, labels, icons)
        if rows:
            return rows

    # The generic button template also matches the list. Its center and
    # luminance must agree with the dedicated dialog evidence below.
    button = _find_element(store, img, "shared/button_dialog",
                           {"x": .68, "y": .73, "w": .079, "h": .12}, .91)
    if button.get("found"):
        y = button["y"]
        ready = all(_region(img, x, y - .009, x + .012, y + .009).mean() > 177
                    for x in (.251, .592, .714))
        if abs(y - .808) < .010:
            for item in ("silver", "bronze", "copper"):
                icon = icons.get(item)
                if icon and abs(icon["y"] - .231) < .012:
                    return {"view": "dialog", "item": item, "quantity": _quantity(img), "ready": ready}
        elif ap_title and abs(y - .782) < .010:
            if item := _single_use_dialog(img):
                return {"view": "dialog", "item": item, "quantity": 1, "ready": ready}
        return {"view": "obscured"}
    return {"view": "obscured" if ap_title or labels or icons else "unknown"}

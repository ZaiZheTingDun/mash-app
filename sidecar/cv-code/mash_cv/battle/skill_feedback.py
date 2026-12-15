"""Additional same-frame evidence for servant skills and their follow-up options."""

import cv2
import numpy as np

from mash_cv.digits.classifier import get_digit_classifier


# Centers of the three servant skill groups. Neighbouring artwork distinguishes
# servants with the same icon in the same slot (e.g. a shared attack buff).
_SKILL_ROWS = ((.058, .127, .196), (.305, .374, .443), (.553, .622, .691))


def _position(point: dict) -> tuple[float, float] | None:
    if not isinstance(point, dict):
        return None
    x, y = point.get("x"), point.get("y")
    if all(isinstance(v, (int, float)) and 0 < v < 1 for v in (x, y)):
        return x, y
    return None


def _icon_gray(img: np.ndarray, x: float, y: float) -> np.ndarray:
    """Normalize only the 120 px patch around the tap in the 1080p reference."""
    h, w = img.shape[:2]
    patch = img[round(h * (y - 60 / 1080)):round(h * (y + 60 / 1080)),
                round(w * (x - 60 / 1920)):round(w * (x + 60 / 1920))]
    patch = cv2.resize(patch, (120, 120), interpolation=cv2.INTER_AREA)
    return cv2.cvtColor(patch, cv2.COLOR_BGR2GRAY)


def _artwork(icon: np.ndarray, rows: int) -> list[int]:
    # The upper artwork stays visible under cooldown shading. Avoid the
    # counter and changing status badges, then remove the shading itself.
    cells = cv2.resize(icon[18:72, 20:100], (4, rows), interpolation=cv2.INTER_AREA).astype(np.float32)
    normalized = (cells - cells.mean()) * (40 / max(cells.std(), 1))
    return np.clip(128 + normalized, 0, 255).astype(np.uint8).flatten().tolist()


def _has_cooldown_counter(icon: np.ndarray) -> bool:
    # The lower edge is overwritten by a short localized caption on the
    # left and a tall white turn number on the right. Darkening alone also
    # occurs during a fade, occlusion or skill seal.
    caption = icon[88:114, 6:56]
    digit = icon[75:111, 84:112]
    if not 200 <= np.count_nonzero(caption > 145) <= 650:
        return False
    if np.count_nonzero(digit.max(axis=1) > 145) < 27:
        return False
    try:
        return bool(get_digit_classifier().predict(digit).digit)
    except (OSError, ValueError, KeyError, cv2.error):
        # The optional digit model must not invalidate the other HUD cues.
        return False


def probe_skill_icon(img: np.ndarray, point: dict) -> dict:
    unknown = {"state": "unknown", "sample": [0] * 32}
    pos = _position(point)
    if pos is None or min(img.shape[:2]) < 120:
        return unknown
    x, y = pos
    group = next((row for row in _SKILL_ROWS if any(abs(cx - x) < .003 for cx in row)), None)
    if group is None or abs(y - .807) > .003:
        return unknown

    icon = _icon_gray(img, x, y)
    # A bright background can also meet the luma cutoffs. Require a
    # contrasting outline along the full top and both sides of the frame.
    top = icon[3:19, 20:100].mean(axis=1)
    left = icon[18:75, 4:22].mean(axis=0)
    right = icon[18:75, 98:117].mean(axis=0)
    if (top.max() < 190 or min(left.max(), right.max()) < 150
            or np.ptp(top) < 40 or min(np.ptp(left), np.ptp(right)) < 75):
        return unknown

    art = icon[18:72, 20:100]
    if art.std() < 10:
        return unknown
    bottom = icon[101:110, 20:100].mean(axis=1).max()
    # Ready icons have full-bright artwork and a continuous bottom border.
    # Cooldown masks the artwork to ~half brightness and breaks that border.
    if bottom >= 145 and np.count_nonzero(art > 185) >= 90:
        state = "ready"
    elif bottom < 135 and np.count_nonzero(art > 150) < 40 and _has_cooldown_counter(icon):
        state = "cooldown"
    else:
        return unknown
    sample = _artwork(icon, 4)
    for cx in group:
        if abs(cx - x) >= .003:
            sample.extend(_artwork(_icon_gray(img, cx, y), 2))
    return {"state": state, "sample": sample}


def _option_band(img: np.ndarray, top: int, bottom: int) -> np.ndarray:
    """Normalize just the requested strip in a 960 × 540 reference."""
    h = img.shape[0]
    band = img[round(h * top / 540):round(h * bottom / 540)]
    scaled = cv2.resize(band, (960, bottom - top), interpolation=cv2.INTER_AREA)
    return cv2.cvtColor(scaled, cv2.COLOR_BGR2GRAY)


def _text_option(img: np.ndarray, count: int, tap_x: float) -> bool | None:
    # Include Cancel. Its enabled state distinguishes a whole dialog fading
    # in from a single disabled option. Sample the rims clear of localized text.
    strip = _option_band(img, 290, 345)
    centers = (240, 480, 720) if count == 2 else (210, 403, 577, 750)
    half = 100 if count == 2 else 70
    selected = None
    cancel_top = strip[4:9, centers[0]-half+20:centers[0]+half-20].mean()
    for i, x in enumerate(centers):
        top = strip[4:9, x-half+20:x+half-20].mean()
        bottom = strip[47:52, x-half+20:x+half-20].mean()
        if (strip[24:36, x-half-22:x-half-16].mean() > 65
                or strip[24:36, x+half+16:x+half+22].mean() > 65):
            return None
        # A pressed option dims briefly relative to Cancel before closing.
        if top >= 215 and bottom >= 165 and abs(top - cancel_top) < 10:
            enabled = True
        elif i and 95 <= top <= 145 and 75 <= bottom <= 135:
            enabled = False
        else:
            return None
        if i and abs(x - tap_x) <= 18:
            selected = enabled
    return selected


def _np_option(img: np.ndarray, count: int, kind: str, tap_x: float) -> bool | None:
    # Require paired vertical highlights around each NP portrait, with dark
    # margins. An ally picker shares the close button but lacks these frames.
    strip = _option_band(img, 210, 285)
    centers = (363, 597) if count == 2 else (245, 480, 715)
    selected = None
    any_enabled = False
    for x in centers:
        if (strip[25:60, x-70:x-63].mean() > 65
                or strip[25:60, x+63:x+70].mean() > 65):
            return None
        # The two-line NP type prompt and the one-line card colour prompt
        # place the top of the portrait at different heights.
        top = strip[7:12, x+33:x+51].mean()
        if (kind == "selectTreasureDeviceInfo" and top < 85
                or kind == "commandTypeSelfTreasureDevice" and top > 65):
            return None
        left = strip[22:71, x-60:x-46].mean(axis=0).max()
        right = strip[22:71, x+46:x+60].mean(axis=0).max()
        if min(left, right) >= 200:
            enabled = True
            any_enabled = True
        elif 85 <= min(left, right) and max(left, right) <= 145:
            enabled = False
        else:
            return None
        if abs(x - tap_x) <= 18:
            selected = enabled
    return selected if any_enabled else None


def probe_selection_enabled(img: np.ndarray, selection: dict) -> bool | None:
    """Return a definite option state only on a matching, settled layout."""
    pos = _position(selection.get("option"))
    kind, count = selection.get("kind"), selection.get("optionCount")
    if pos is None or count not in (2, 3) or min(img.shape[:2]) < 120:
        return None
    x, y = pos
    if kind == "SelectAddInfo" and abs(y - .584) < .02:
        return _text_option(img, count, x * 960)
    if kind in ("selectTreasureDeviceInfo", "commandTypeSelfTreasureDevice") and abs(y - .522) < .02:
        return _np_option(img, count, kind, x * 960)
    return None

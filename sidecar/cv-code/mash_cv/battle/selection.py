"""Selection evidence from a single frame, without retaining hand state between calls."""

import cv2
import numpy as np

from mash_cv.battle.cards import DEFAULT_COMMAND_CARD_SLOTS
from mash_cv.battle.presentation import _command_cards_upright, _np_cards_revealing
from mash_cv.core.templates import TemplateLoadError, TemplateStore


# Normalize to 960 x 540. The three NP badges are centered on their artwork,
# slightly left of the tap regions. Ordinary badge centers do not move when
# selecting a card, even though its portrait moves up.
_COMMAND_CENTERS = tuple((96 + i * 192, 383) for i in range(5))
_NP_CENTERS = ((306, 158), (480, 158), (654, 158))


def _match(store: TemplateStore, roi: np.ndarray, name: str, width: int, height: int) -> float:
    try:
        raw = store.get_template(name)
    except TemplateLoadError:
        return 0.0
    template = cv2.resize(raw, (width, height), interpolation=cv2.INTER_AREA)
    return float(cv2.matchTemplate(roi, template, cv2.TM_CCOEFF_NORMED).max())


def _badge_radius(frame: np.ndarray, x: int, y: int) -> int:
    # While the badge shrinks, its gold border sweeps from ~100 to 46 px.
    # Measure angular coverage in a narrow annulus rather than assuming a
    # fixed scale. Require a bright label and contrast against a dark disk.
    center = frame[y - 15:y + 15, x - 38:x + 38]
    value = cv2.cvtColor(center, cv2.COLOR_BGR2GRAY)
    if (value > 188).mean() < .045 or (value < 110).mean() < .10:
        return 0
    radial = cv2.warpPolar(frame, (108, 168), (x, y), 108, cv2.WARP_FILL_OUTLIERS | cv2.INTER_LINEAR)
    blue, green, red = cv2.split(radial.astype(np.int16))
    gold = (red >= 145) & (green >= 126) & (green >= blue + 9) & (red >= green) & (blue >= 65)
    bright_edge = gold & (green - np.roll(green, -4, axis=1) > 35) & (green - np.roll(green, 4, axis=1) > 35)
    # Bright edges and gold coverage must belong to the same radius. A gold
    # portrait can have a bright outer edge and an unrelated inner band.
    kernel = np.ones((1, 6), np.uint8)
    edge = cv2.dilate(bright_edge.astype(np.uint8), kernel).mean(axis=0)[43:104]
    coverage = cv2.dilate(gold.astype(np.uint8), kernel).mean(axis=0)[43:104]
    valid = (coverage >= .52) & (edge >= .42)
    if y == _COMMAND_CENTERS[0][1]:
        # Only translucent command badges need weaker edges. Check the dark
        # inner disk on settled badges separately from the expanding label.
        if (value < 110).mean() > .29 and (value > 188).mean() > .12 and (green[:, 10:37] < 120).mean() > .5:
            valid[:11] |= (coverage[:11] > .53) & (edge[:11] > .17)
        if (value > 188).mean() > .20:
            valid[11:] |= (coverage[11:] > .59) & (edge[11:] > .36)
    return int(np.argmax(coverage * valid) + 43) if valid.any() else 0


def _played_cards(gray: np.ndarray) -> bool:
    # Three cards are centered before the attack and shrink into a queue
    # at bottom right. The original five-card row is not evidence of play.
    for top, bottom, centers, half in (
        (240, 309, (292, 480, 667), 57),
        (418, 439, (765, 812, 859), 17),
    ):
        strip = gray[top:bottom]
        edges = (np.abs(cv2.Sobel(strip, cv2.CV_16S, 1, 0)) > 100).astype(np.uint8)
        border = cv2.dilate(edges, np.ones((1, 2), np.uint8)).mean(axis=0)
        pairs = [(border[x-half-2:x-half+3].max(), border[x+half-2:x+half+3].max())
                 for x in centers]
        if all(max(pair) > .84 for pair in pairs) and sum(min(pair) > .63 for pair in pairs) >= 2:
            return True
    return False


def observe_selection(
    store: TemplateStore, img: np.ndarray, close_visible: bool, *, return_visible: bool
) -> dict:
    frame = cv2.resize(img, (960, 540), interpolation=cv2.INTER_AREA)
    gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
    unavailable = close_visible and _match(
        store, gray[220:289, 370:590], "battle/cannot_use_np", 174, 34
    ) >= .78
    upright = _command_cards_upright(frame, list(DEFAULT_COMMAND_CARD_SLOTS))
    badges = []
    if not close_visible and (return_visible or upright):
        for kind, centers in (("card", _COMMAND_CENTERS), ("np", _NP_CENTERS)):
            for slot, (x, y) in enumerate(centers):
                radius = _badge_radius(frame, x, y)
                if radius:
                    badges.append({"kind": kind, "slot": slot, "expanding": radius > 53})
    # Re-check artwork from each card before any retry, excluding the moving
    # top labels and the NP reveal. This is supplementary evidence only.
    hand = cv2.resize(gray[305:421], (20, 3), interpolation=cv2.INTER_AREA)
    np_cards = [cv2.resize(gray[y-45:y+20, x-44:x+44], (3, 2), interpolation=cv2.INTER_AREA)
                for x, y in _NP_CENTERS]
    return {
        "playedCards": not close_visible and not upright and not return_visible and _played_cards(gray),
        "npFaces": np.stack(np_cards).flatten().tolist(),
        "returnVisible": return_visible,
        "upright": upright,
        "revealing": _np_cards_revealing(frame),
        "npUnavailable": unavailable,
        "badges": badges,
        "hand": hand.flatten().tolist(),
    }

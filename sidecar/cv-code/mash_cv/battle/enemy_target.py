"""Read the enemy HP panels and the selected class diamond on one frame."""

import cv2
import numpy as np

from mash_cv.battle.scene import _read_battle_scene
from mash_cv.core.templates import TemplateStore
from mash_cv.digits.settings import DigitSettings


# Class-icon positions in the 960 × 540 reference. The six-slot layout has
# smaller HP bars and staggered rows. A single enemy can occupy the right slot.
_THREE = ((33, 32), (221, 32), (408, 32))
_SIX = ((106, 25), (256, 25), (406, 25), (32, 98), (182, 98), (332, 98))


def _has_hp_bar(hud: np.ndarray, x: int, y: int, six: bool) -> bool:
    # Require a filled section of the coloured gauge, contrasting horizontal
    # outlines and bright HP digits. Fire-stage backgrounds can also be red.
    start = x + (26 if six else 33)
    top = y - (5 if not six or y < 50 else 4)
    bottom = top + (9 if six else 11)
    bar = hud[top:bottom+1, start:start+21]
    b, g, r = cv2.split(bar[2:-2])
    fill = np.mean((np.maximum(b, r) - g > 38) & (r > 55) & (np.maximum(b, r) >= 95))
    contrast = np.mean(bar[[2, -2]]) - np.mean(bar[[0, -1]])
    if fill < .82 or contrast < 24:
        return False
    numbers = hud[y+2:y+12, x+55:x+(108 if six else 137)]
    return bool(np.count_nonzero((numbers.min(2) > 160) & (np.ptp(numbers, 2) < 37)) >= 30)


def _selected(blue: np.ndarray, x: int, y: int, six: bool) -> bool:
    # Trace the two upward-facing diagonal edges rather than counting blue
    # pixels. The class name and the gauge cover the lower and right corners.
    radius = 24 if six else 30
    offsets = np.arange(4, radius - 6)
    ray = y - radius + offsets + np.arange(-2, 3)[:, None]
    for side in (-1, 1):
        col = x + side * offsets
        if blue[ray, col].any(axis=0).mean() < .8 or blue[ray+7, col].any(axis=0).mean() > .2:
            return False
    return True


def probe_enemy_target(
    img: np.ndarray, digits: DigitSettings, store: TemplateStore, elements: dict, server: str,
) -> dict:
    observation = {"layout": None, "visible": [False] * 6, "selected": None, "wave": None}
    # Battle controls can remain visible under command spells and pickers.
    if (server not in ("CN", "JP", "TW") or elements.get("battle_dialog_close_button") is not False
            or elements.get("battle_action_menu") is not True or elements.get("attack_button") is not True):
        return observation
    h, w = img.shape[:2]
    band = img[:round(h * 135 / 540), :round(w * 560 / 960)]
    if not band.size:
        return observation
    hud = cv2.resize(band, (560, 135), interpolation=cv2.INTER_AREA).astype(np.int16)
    three = [_has_hp_bar(hud, x, y, False) for x, y in _THREE]
    six = [_has_hp_bar(hud, x, y, True) for x, y in _SIX]
    if any(three) == any(six):
        return observation
    coords, visible = (_THREE, three) if any(three) else (_SIX, six)
    b, g, r = cv2.split(hud)
    blue = (b > 155) & (b - r > 60) & (g - r > 20) & (b - g > 15)
    marked = [i + 1 for i, (x, y) in enumerate(coords)
              if visible[i] and _selected(blue, x, y, len(coords) == 6)]
    observation.update(layout=len(coords), visible=visible + [False] * (6 - len(coords)),
                       selected=marked[0] if len(marked) == 1 else None)
    # Use the same scene reader as the runner. A missing or unreadable wave
    # cannot authorize retrying an otherwise visible target.
    try:
        wave = _read_battle_scene(digits, store, img, {"x": .587, "y": 0, "w": .160, "h": .062})
    except (OSError, RuntimeError, ValueError, cv2.error):
        return observation
    if not wave.get("error") and wave.get("scene"):
        observation["wave"] = wave["scene"]
    return observation

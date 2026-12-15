"""Identify the active command-spell dialog from a single battle frame."""

import cv2
import numpy as np


def _details_button(frame: np.ndarray) -> float:
    # Blue Class Score details button above the spell list. It remains
    # visible in both the spell confirmation and its nested ally picker.
    b, _, r = cv2.split(frame[147:189, 179:410].astype(np.int16))
    return float(np.mean((b > 100) & (b - r > 60)))


def _picker_source(frame: np.ndarray) -> bool | None:
    # The spell-only effect captions have red crests below the allies.
    crests = 0
    for x in (244, 602, 954):
        b, g, r = cv2.split(frame[570:616, x-22:x+22].astype(np.int16))
        if np.count_nonzero((r > 70) & (r - b > 25) & (r - g > 25)) > 200:
            crests += 1
    details = _details_button(frame)
    if details > .2 and crests >= 2:
        return True
    if details < .05 and crests < 2:
        return False
    return None


def spell_picker_source(img: np.ndarray) -> bool | None:
    """Call only for a localized ally title, regardless of who opened it."""
    return _picker_source(cv2.resize(img, (1440, 810), interpolation=cv2.INTER_AREA))


def _menu_row(frame: np.ndarray, top: int) -> bool | None:
    # Check the white action name, gold price and left/right row borders.
    row = frame[top:top+85]
    name = row[:34, 322:466].min(axis=2)
    b, g, r = cv2.split(row[:34, 861:1108].astype(np.int16))
    border = min(row[18:, x:x+10].mean(axis=(0, 2)).max() for x in (267, 1157))
    if (border > 155 and np.count_nonzero(name > 170) > 700
            and np.count_nonzero((r > 160) & (g > 115) & (b < 75)) > 750):
        return True
    if (70 < border < 130 and np.count_nonzero(name > 80) > 700
            and np.count_nonzero(name > 155) < 100):
        return False
    return None


def _confirmation(gray: np.ndarray) -> str:
    # The dialog repeats its chosen action's name. Match it against each
    # title visible through the translucent overlay, independently of server
    # language. The lower label is partly occluded by the dialog border.
    title = gray[273:332, 570:871]
    if np.count_nonzero(title > 170) < 700:
        return "unknown"
    rows = (gray[347:384, 324:465], gray[522:538, 324:465])
    scores = []
    for label in rows:
        if label.std() < 5:
            return "unknown"
        scores.append(cv2.matchTemplate(title, label, cv2.TM_CCOEFF_NORMED).max())
    if max(scores) < .83 or abs(scores[0] - scores[1]) < .2:
        return "unknown"
    return "npRelease" if scores[0] > scores[1] else "restore"


def _decide_enabled(gray: np.ndarray) -> bool | None:
    # Require a fully visible Cancel on the left before interpreting Decide.
    def button(x: int) -> float:
        return float(gray[475:493, x:x+20].mean())

    cancel = min(button(398), button(600))
    if cancel < 200:
        return None
    left, right = button(825), button(1020)
    if min(left, right) >= cancel - 10:
        return True
    if 80 <= min(left, right) and max(left, right) <= 135:
        return False
    return None


def probe_command_spell(img: np.ndarray, elements: dict, server: str) -> dict:
    observation = {"state": "unknown", "enabled": None, "menuEnabled": [None, None]}
    if server not in ("CN", "JP", "TW") or elements.get("command_spell_close_button") is not True:
        return observation
    title = elements.get("target_picker_title")
    if title is True:
        if spell_picker_source(img) is True:
            observation["state"] = "target"
        return observation
    if title is not False:
        return observation
    frame = cv2.resize(img, (1440, 810), interpolation=cv2.INTER_AREA)
    if _details_button(frame) < .2:
        return observation
    # Both menu and confirmation show the red Command Spell heading.
    b, g, r = cv2.split(frame[152:185, 648:794].astype(np.int16))
    if np.count_nonzero((r > 120) & (r - g > 70) & (r - b > 70)) < 850:
        return observation
    gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
    # The lower half of the menu's instruction is covered by confirmation.
    if np.count_nonzero(gray[269:285, 481:948] > 170) > 600:
        rows = [_menu_row(frame, y) for y in (351, 521)]
        if all(row is not None for row in rows):
            observation.update(state="menu", menuEnabled=rows)
        return observation
    action = _confirmation(gray)
    if action != "unknown":
        observation.update(state=action, enabled=_decide_enabled(gray))
    return observation

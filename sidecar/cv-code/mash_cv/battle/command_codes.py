"""Match configured regional command codes against stable card slots."""

from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

import cv2
import numpy as np

from mash_cv.host.io import read_image


# At width 960 the support banner covers roughly the bottom 10px of a
# 46px badge. Match the visible part and report the full badge bounds.
WORKING_WIDTH = 960
ICON_WIDTHS = (36, 39, 42, 44, 46, 49, 52)
SUPPORT_VISIBLE_FRACTION = 0.78
MIN_SCORE = 0.75


@dataclass(frozen=True)
class Template:
    code_id: int
    bgr: np.ndarray
    mask: np.ndarray


class GalleryUnavailable(Exception):
    """The selected region's catalog and templates cannot be used together."""


@lru_cache(maxsize=64)
def _load_icon_templates(
    directory: Path, code_id: int, revision: str,
) -> tuple[Template, ...]:
    # The revision is part of the cache key, including for same-version imports.
    path = directory / f"{code_id}.png"
    icon = read_image(str(path), cv2.IMREAD_UNCHANGED)
    if icon is None or icon.ndim != 3 or icon.shape[2] != 4:
        raise GalleryUnavailable(path.name)
    templates = []
    for width in ICON_WIDTHS:
        height = max(1, round(width * icon.shape[0] / icon.shape[1]))
        scaled = cv2.resize(icon, (width, height), interpolation=cv2.INTER_AREA)
        mask = cv2.compare(scaled[:, :, 3], 229, cv2.CMP_GE)
        if cv2.countNonZero(mask) > 0:
            templates.append(Template(code_id, scaled[:, :, :3].copy(), mask))
    if not templates:
        raise GalleryUnavailable(path.name)
    return tuple(templates)


def _match_slot(
    frame: np.ndarray, slot: dict, templates: tuple[Template, ...], is_support: bool,
) -> dict | None:
    h, w = frame.shape[:2]
    x1 = max(0, round(w * (slot["x"] + slot["w"] * 0.64)))
    x2 = min(w, round(w * (slot["x"] + slot["w"] * 0.97)))
    y1 = max(0, round(h * (slot["y"] + slot["h"] * 0.055)))
    y2 = min(h, round(h * (slot["y"] + slot["h"] * 0.47)))
    if x1 >= x2 or y1 >= y2:
        return None
    area = frame[y1:y2, x1:x2]
    best = None
    for template in templates:
        th, tw = template.bgr.shape[:2]
        if th > area.shape[0] or tw > area.shape[1]:
            continue
        visible = round(th * SUPPORT_VISIBLE_FRACTION) if is_support else th
        result = cv2.matchTemplate(
            area[:area.shape[0] - th + visible], template.bgr[:visible],
            cv2.TM_CCOEFF_NORMED, mask=template.mask[:visible],
        )
        result[~np.isfinite(result)] = -1
        _, score, _, (x, y) = cv2.minMaxLoc(result)
        if score >= MIN_SCORE and (best is None or score > best[0]):
            best = (score, template.code_id, x, y, tw, th)

    if best is None:
        return None
    score, code_id, x, y, tw, th = best
    return {
        "id": code_id,
        "score": min(score, 1.0),
        "region": {"x": (x1 + x) / w, "y": (y1 + y) / h, "w": tw / w, "h": th / h},
    }


def match_command_codes(
    img: np.ndarray, regions: list[dict], config: dict,
    *, support_slots: frozenset[int] = frozenset(),
) -> tuple[list[dict | None], list[int]]:
    """Return the five slot results and the IDs whose templates could be loaded."""
    directory = Path(config["directory"])
    revision = config["revision"]
    templates = []
    loaded_ids = []
    for code_id in config["ids"]:
        try:
            templates.extend(_load_icon_templates(directory, code_id, revision))
        except (GalleryUnavailable, cv2.error, OSError, ValueError):
            continue
        loaded_ids.append(code_id)
    if not templates:
        return [None] * len(regions), loaded_ids

    h, w = img.shape[:2]
    if w != WORKING_WIDTH:
        height = max(1, round(h * WORKING_WIDTH / w))
        interpolation = cv2.INTER_AREA if w > WORKING_WIDTH else cv2.INTER_LINEAR
        img = cv2.resize(img, (WORKING_WIDTH, height), interpolation=interpolation)
    candidates = tuple(templates)

    def match(index: int):
        return _match_slot(img, regions[index], candidates, index in support_slots)

    with ThreadPoolExecutor(max_workers=3) as executor:
        matches = list(executor.map(match, range(len(regions))))
    return matches, loaded_ids

"""Optional catalog checks for display. Never used by live row matching."""

import cv2
import numpy as np

from mash_cv.host.io import read_image


def _asset_score(area: np.ndarray, path: str, is_class: bool) -> float | None:
    raw = read_image(path, cv2.IMREAD_UNCHANGED)
    if raw is None:
        return None
    mask = None
    if is_class:
        # The CN diamond spans ~70px inside the 81px class crop at 1080p.
        # Transparent corners contain the portrait or advantage arrows.
        source = cv2.resize(raw, (70, 69), interpolation=cv2.INTER_AREA)
        if source.ndim == 3 and source.shape[2] == 4:
            mask = source[:, :, 3]
            if not mask.any():
                return None
    else:
        # All ascensions have the same portrait width. Avoid level, attack,
        # class, rarity stars, event glints, and the CE strip.
        source = cv2.resize(raw, (236, 236), interpolation=cv2.INTER_LINEAR)[51:145, 71:190]
    template = source if source.ndim == 2 else cv2.cvtColor(source, cv2.COLOR_BGR2GRAY)
    if template.std() < 2:
        return None
    values = cv2.matchTemplate(area, template, cv2.TM_CCOEFF_NORMED, mask=mask)
    finite = values[np.isfinite(values)]
    return max(0.0, min(1.0, float(finite.max()))) if finite.size else None


def asset_scores(crop: np.ndarray | None, paths: list[str], *, is_class: bool) -> list[float | None]:
    if crop is None:
        return [None] * len(paths)
    # Keep the face shape if the top edge of its frame is clipped.
    size = (81, 76) if is_class else (236, max(94, min(189, round(236 * crop.shape[0] / crop.shape[1]))))
    area = cv2.resize(cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY), size, interpolation=cv2.INTER_AREA)
    return [_asset_score(area, path, is_class) for path in paths]

"""Catalog comparisons for pinned previews and requested support servants."""

from dataclasses import dataclass

import cv2
import numpy as np

from mash_cv.host.io import read_image
from mash_cv.support.crop import support_avatar


def _asset_template(path: str, is_class: bool) -> tuple[np.ndarray, np.ndarray | None] | None:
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
    if template.dtype != np.uint8 or template.std() < 2:
        return None
    return template, mask


def _asset_score(area: np.ndarray, template: np.ndarray, mask: np.ndarray | None) -> float | None:
    values = cv2.matchTemplate(area, template, cv2.TM_CCOEFF_NORMED, mask=mask)
    finite = values[np.isfinite(values)]
    return max(0.0, min(1.0, float(finite.max()))) if finite.size else None


def asset_scores(crop: np.ndarray | None, paths: list[str], *, is_class: bool, cache=None) -> list[float | None]:
    if crop is None:
        return [None] * len(paths)
    # Keep the face shape if the top edge of its frame is clipped.
    size = (81, 76) if is_class else (236, max(94, min(189, round(236 * crop.shape[0] / crop.shape[1]))))
    area = cv2.resize(cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY), size, interpolation=cv2.INTER_AREA)
    scores = []
    for path in paths:
        try:
            if cache is None:
                prepared = _asset_template(path, is_class)
            else:
                if path not in cache:
                    cache[path] = _asset_template(path, is_class)
                prepared = cache[path]
            scores.append(_asset_score(area, *prepared) if prepared is not None else None)
        except cv2.error:
            scores.append(None)
    return scores


@dataclass(frozen=True)
class FaceScores:
    target: float
    competitor: float | None

    @property
    def confirms_target(self) -> bool:
        # Account for the subtraction error in e.g. 0.95 - 0.90.
        return self.target >= .95 and (self.competitor is None or self.target - self.competitor >= .05 - 1e-12)

    @property
    def rejects_text_match(self) -> bool:
        # Preserve the competing portrait veto for ambiguous OCR matches.
        return self.competitor is not None and self.competitor >= .90 and self.competitor - self.target >= .05 - 1e-12


def _group_face_scores(scores: list[float | None], sizes: list[int]) -> FaceScores | None:
    """Keep each servant's best ascension. An unreadable group cannot lose by default."""
    best = []
    offset = 0
    for size in sizes:
        score = max((s for s in scores[offset:offset + size] if s is not None), default=None)
        if score is None:
            return None
        best.append(score)
        offset += size
    return FaceScores(best[0], max(best[1:], default=None))


def support_face_matches(img: np.ndarray, anchors: list[dict], faces: dict) -> dict[float, FaceScores]:
    """Decode each template once for this frame, including whole-list retries."""
    expected = faces.get("expected") or []
    excluded = faces.get("excluded") or []
    sizes = faces.get("competitorSizes")
    if sizes is None:
        # Legacy requests only compared portraits when both sides were present.
        sizes = [len(excluded)]
    if not expected or any(n <= 0 for n in sizes) or sum(sizes) != len(excluded):
        return {}
    cache = {}
    matches = {}
    for anchor in anchors:
        avatar = support_avatar(img, anchor["y"])
        if avatar is None or avatar.size == 0:
            continue
        scores = asset_scores(avatar, expected + excluded, is_class=False, cache=cache)
        match = _group_face_scores(scores, [len(expected), *sizes])
        if match is not None:
            matches[anchor["y"]] = match
    return matches

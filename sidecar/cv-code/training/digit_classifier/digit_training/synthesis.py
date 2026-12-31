"""Compose JP and TW battle sequences from labelled training crops only."""

from __future__ import annotations

from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
import random
from typing import Sequence

import cv2
import numpy as np

from .sequence import SequenceSample


@dataclass(frozen=True)
class _Row:
    server: str
    source: str
    label: str
    background: np.ndarray
    cells: tuple[tuple[int, int], ...]


def _cells(sample: SequenceSample, width: int) -> tuple[tuple[int, int], ...]:
    """Horizontal digit bounds in the canonical whole-number regions.

    Coordinates are measured at 1080p. Keep the slash, HP thousands separators,
    and localized text from the destination row.
    """
    n = len(sample.label)
    source = sample.source
    scale = sample.frame_height / 1080 if sample.frame_height else 1.0
    jp = sample.server == "jp"
    if source == "battle_progress" and n == 2 and "0" not in sample.label:
        if sample.label[0] > sample.label[1]:
            return ()
        spans = [(11, 36), (61, 86)] if jp else [(13, 37), (60, 84)]
    elif source == "enemy_count" and n == 1:
        spans = [(83, 108)] if jp else [(74, 97)]
    elif source == "turn_count" and n in (1, 2):
        if jp:
            # The available Japanese crops only establish single-digit turns.
            if n != 1:
                return ()
            spans = [(15, 41)]
        else:
            spans = [(8, 31)] if n == 1 else [(0, 19), (19, 41)]
    elif source in ("enemy_hp", "ally_hp", "np_gauge") and sample.slot in range(3):
        if source == "np_gauge" and (n > 3 or int(sample.label) > 300):
            return ()
        # Keep NP units separate: the right edge can clip them on older crops.
        # The calibrated TW crops retain the same left origin and digit pitch.
        if jp:
            # The centre enemy crop was widened on its left side. Anchor the
            # units to the right edge for both old and current crop widths.
            end_x, pitch, comma = {
                "enemy_hp": (width / scale - 19, 20.25, 10.1),
                "ally_hp": ((126, 126, 125)[sample.slot], 20, 10),
                "np_gauge": (60, 20, 0),
            }[source]
        else:
            right, pitch, comma = {
                "enemy_hp": ((135, 166, 155), 16.8, 8.4),
                "ally_hp": ((127, 128, 124), 16.5, 8.2),
                "np_gauge": ((63, 62, 64), 16.5, 0),
            }[source]
            end_x = right[sample.slot]
        spans = []
        for pos in reversed(range(n)):
            end = end_x - pitch * pos - comma * (pos // 3)
            spans.append((end - pitch, end))
    else:
        return ()
    cells = tuple((round(left * scale), min(width, round(right * scale))) for left, right in spans)
    if any(left < 0 or right <= left for left, right in cells):
        return ()
    return cells


def _bank(source: str, position: int, length: int) -> str:
    if source in ("battle_progress", "turn_count", "enemy_count"):
        return "hud"
    if source == "np_gauge" and position == length - 1:
        return "np_units"
    return source


# Visible strokes in the canonical crops, excluding the coloured gauge bars.
_BANDS = {
    "hud": (8, 36, 43),
    "enemy_hp": (6, 30, 39),
    "ally_hp": (10, 34, 39),
    "np_gauge": (6, 29, 30),
    "np_units": (6, 29, 30),
}


def _band(bank: str, height: int) -> tuple[int, int]:
    top, bottom, reference = _BANDS[bank]
    return round(top * height / reference), round(bottom * height / reference)


def _glyph(bank: str, tiles: list[np.ndarray]) -> np.ndarray:
    """Estimate white fill and dark outline opacity from aligned examples."""
    height = _BANDS[bank][2]
    width = max(round(t.shape[1] * height / t.shape[0]) for t in tiles)
    aligned = [cv2.resize(t, (width, height), interpolation=cv2.INTER_AREA) for t in tiles]
    # The white text is nearly neutral, unlike many bright battle effects.
    intensity = np.median([t.min(axis=2) for t in aligned], axis=0).astype(np.float32)
    top, bottom = _band(bank, height)
    intensity[:top] = intensity[bottom:] = 0
    fill = np.clip((intensity - 42) / 205, 0, 1)
    kernel = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
    outline = cv2.dilate(np.clip(fill * 2, 0, 1), kernel)
    outline = cv2.GaussianBlur(outline, (3, 3), 0.7)
    return np.stack((fill, np.maximum(outline, fill)), axis=-1)


def _background(image: np.ndarray, cells: tuple[tuple[int, int], ...], bank: str) -> np.ndarray:
    """Erase the old numbers together, keeping a single background per row."""
    mask = np.zeros(image.shape[:2], np.uint8)
    top, bottom = _band(bank, image.shape[0])
    for left, right in cells:
        mask[top:bottom, left:right] = 255
    return cv2.inpaint(image, mask, 3, cv2.INPAINT_TELEA)


def augment_synthetic(image: np.ndarray, seed: int) -> np.ndarray:
    """Vary the whole composite before applying the runtime brightness cutoff."""
    rng = random.Random(seed)
    contrast = rng.uniform(0.9, 1.1)
    shift = rng.uniform(-12, 12) + 128 * (1 - contrast)
    image = cv2.addWeighted(image, contrast, image, 0, shift)
    if rng.random() < 0.3:
        image = cv2.GaussianBlur(image, (3, 3), rng.uniform(0.35, 0.7))
    if rng.random() < 0.4:
        ok, data = cv2.imencode(".jpg", image, [cv2.IMWRITE_JPEG_QUALITY, rng.randint(70, 95)])
        if ok:
            image = cv2.imdecode(data, cv2.IMREAD_COLOR)
    return image


class SequenceSynthesizer:
    """Compose new sequences using only the training split's layouts and digits."""

    def __init__(self, samples: Sequence[SequenceSample], dataset_root: Path):
        self.rows: list[_Row] = []
        tiles = defaultdict(lambda: defaultdict(list))
        self.labels = defaultdict(list)
        for sample in samples:
            if (
                sample.split != "train"
                or sample.server not in ("tw", "jp")
                or sample.screenshot_type != "battle"
            ):
                continue
            image = cv2.imread(str(dataset_root / sample.image), cv2.IMREAD_COLOR)
            if image is None:
                raise FileNotFoundError(dataset_root / sample.image)
            cells = _cells(sample, image.shape[1])
            if not cells:
                continue
            if sample.server == "jp" and sample.source == "enemy_hp" and sample.slot == 2:
                # Single-boss layouts can shift the whole number to the left.
                # Avoid collecting scenery as a glyph in the expected units cell.
                left, right = cells[-1]
                top, bottom = _band("enemy_hp", image.shape[0])
                units = image[top:bottom, left:right]
                # JP reference crops put 23–43% of units pixels above the
                # CTC threshold. Shifted examples show 0% or 74% background.
                bright = cv2.cvtColor(units, cv2.COLOR_BGR2GRAY) >= 140
                if not 0.10 <= bright.mean() <= 0.65:
                    continue
            background = _background(image, cells, _bank(sample.source, 0, len(cells)))
            self.rows.append(_Row(sample.server, sample.source, sample.label, background, cells))
            self.labels[sample.server, sample.source, len(cells)].append(sample.label)
            for pos, (digit, (left, right)) in enumerate(zip(sample.label, cells)):
                bank = _bank(sample.source, pos, len(cells))
                tiles[sample.server, bank][digit].append(image[:, left:right])
        if not self.rows:
            raise ValueError("synthesis needs labelled JP or TW battle regions in the training split")
        self.banks = {
            (server, bank): {digit: _glyph(bank, crops) for digit, crops in groups.items()}
            for (server, bank), groups in tiles.items()
        }
        self.ranges = {key: (min(labels), max(labels)) for key, labels in self.labels.items()}

    def _label(self, row: _Row, rng: random.Random) -> str:
        n = len(row.cells)
        source = row.source
        if source == "battle_progress":
            total = row.label[1]
            current = rng.choice([d for d in self.banks[row.server, "hud"] if "1" <= d <= total])
            return current + total
        if source in ("enemy_count", "turn_count"):
            return rng.choice(self.labels[row.server, source, n])
        # Preserve the observed HP leading-digit distribution and magnitude.
        # Bounded retries also handle sparse banks with very few legal values.
        low, high = self.ranges[row.server, source, n]
        for _ in range(12):
            if source == "np_gauge":
                label = "".join(
                    rng.choice(list(self.banks[row.server, _bank(source, i, n)])) for i in range(n)
                )
                if (n == 1 or label[0] != "0") and int(label) <= 300:
                    return label
            else:
                label = row.label[0] + "".join(rng.choices(list(self.banks[row.server, source]), k=n - 1))
                if low <= label <= high:
                    return label
        return row.label

    def generate(self, seed: int) -> tuple[np.ndarray, str, str]:
        rng = random.Random(seed)
        row = rng.choice(self.rows)
        label = self._label(row, rng)
        image = row.background.copy()
        for pos, (left, right) in enumerate(row.cells):
            bank = _bank(row.source, pos, len(row.cells))
            glyph = self.banks[row.server, bank][label[pos]]
            layers = cv2.resize(glyph, (right - left, image.shape[0]), interpolation=cv2.INTER_LINEAR)
            fill, opacity = layers[:, :, :1], layers[:, :, 1:]
            tile = image[:, left:right]
            # Black outline and white strokes, both with antialiased edges.
            tile[:] = np.rint(tile * (1 - opacity) + 18 * opacity + 237 * fill)
        return image, label, row.source

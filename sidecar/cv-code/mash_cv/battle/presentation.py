import sys
import time
from typing import Optional

import cv2
import numpy as np

from mash_cv.battle.cards import DEFAULT_COMMAND_CARD_SLOTS
from mash_cv.battle.noble_phantasms import (
    DEFAULT_NP_CARD_SLOTS,
    NP_CANNY_HIGH,
    NP_CANNY_LOW,
    NP_READY_BRIGHT_MIN,
    NP_READY_STD_BGR,
)
from mash_cv.core.frames import FrameSource
from mash_cv.core.geometry import _relative_region_bbox, _slot_to_pixels

NP_CARD_REVEAL_GRACE_MS = 100
CARD_PRESENTATION_TIMEOUT = 1.0
NP_REVEAL_MAX_MS = 400


def _command_cards_upright(img: np.ndarray, regions: list[dict]) -> bool:
    """Detect the long vertical left border of every flipped command card."""
    gray = cv2.cvtColor(cv2.resize(img, (960, 540), interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2GRAY)
    for region in regions:
        # The left border remains visible under support, seal and stun overlays.
        # Include slightly inset borders in the upper portrait, away from
        # the moving suit text.
        x, y, width, height = _relative_region_bbox(
            _slot_to_pixels(region, 960, 540),
            {"x": 30 / 192, "y": 0.27, "w": 24 / 192, "h": 0.27},
            img_w=960,
            img_h=540,
        )
        strip = gray[y : y + height, x : x + width]
        if min(strip.shape) < 2:
            return False
        edges = (np.abs(cv2.Sobel(strip, cv2.CV_16S, 1, 0)) >= 55).astype(np.uint8)
        # Give the compressed/antialiased edge a one-pixel horizontal tolerance.
        edges = cv2.dilate(edges, np.ones((1, 3), dtype=np.uint8))
        if edges.sum(axis=0).max() < 0.68 * height:
            return False
    return bool(regions)


def has_return_button_edge(img: np.ndarray) -> bool:
    """The right end of the blue button is independent of its arrow and label."""
    h, w = img.shape[:2]
    end = img[round(h * 494 / 540):round(h * 530 / 540), round(w * 920 / 960):round(w * 942 / 960)]
    if not end.size:
        return False
    # Across the button, look for a bright top rim, cyan fading to dark
    # blue, and the warm lower rim. A solid blue patch is not sufficient.
    rows = cv2.resize(end, (1, 36), interpolation=cv2.INTER_AREA)[:, 0].astype(np.float32)
    upper = rows[12:16].mean(axis=0)
    lower = rows[22:25].mean(axis=0)
    bottom = rows[27:35]
    if not (
        rows[2:10].min(axis=1).max() > 150
        and upper[0] - upper[2] > 115 and upper[1] - upper[2] > 75
        and lower[0] - lower[2] > 92 and upper[1] - lower[1] > 17
        and (bottom[:, 2] - bottom[:, 0]).max() > 5
        and bottom.min(axis=1).max() > 85
    ):
        return False
    # A similar button in another menu must not outrank that screen.
    return _command_cards_upright(img, list(DEFAULT_COMMAND_CARD_SLOTS))


def _np_cards_revealing(img: np.ndarray) -> bool:
    """The bright reveal fills an NP slot before the card gains visible detail."""
    h, w = img.shape[:2]
    for region in DEFAULT_NP_CARD_SLOTS:
        x, y, width, height = _slot_to_pixels(region, w, h)
        roi = img[y : y + height, x : x + width]
        if not roi.size or roi.std() < NP_READY_STD_BGR:
            continue
        gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
        if (gray > 200).mean() >= NP_READY_BRIGHT_MIN:
            edges = cv2.Canny(gray, NP_CANNY_LOW, NP_CANNY_HIGH)
            if (edges > 0).mean() < 0.06:
                return True
    return False


def _load_command_card_frame(
    frames: FrameSource, cmd: dict, regions: list[dict]
) -> tuple[Optional[np.ndarray], Optional[str]]:
    if cmd.get("imagePath") or not cmd.get("awaitCardPresentation") or frames.stream is None:
        return frames.load_frame(cmd)
    frame, info = frames.stream.get_latest_snapshot()
    if frame is None or info is None:
        return frames.load_frame(cmd)

    deadline = time.monotonic() + CARD_PRESENTATION_TIMEOUT
    upright_ms = None
    while True:
        if _command_cards_upright(frame, regions):
            decoded_ms = info["decodedAtMs"]
            if upright_ms is None:
                upright_ms = decoded_ms
            after_upright_ms = decoded_ms - upright_ms
            if after_upright_ms >= NP_CARD_REVEAL_GRACE_MS and (
                after_upright_ms >= NP_REVEAL_MAX_MS or not _np_cards_revealing(frame)
            ):
                return frame, None
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        newer, new_info = frames.stream.wait_for_new_snapshot(info["frameId"], remaining)
        if newer is None or new_info is None:
            break
        frame, info = newer, new_info

    # Special overlays or a paused stream can hide a card border. Leave actual
    # presence/ownership checks and recovery to the existing selection loop.
    print("[mash-cv] card presentation wait timed out; using latest frame", file=sys.stderr)
    return frame, None

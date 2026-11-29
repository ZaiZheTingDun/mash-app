"""Report sustained black video without changing the frames sent to CV."""

import sys
from time import monotonic

import numpy as np


class BlackFrameWarning:
    def __init__(self) -> None:
        self._black_since: float | None = None
        self._reported = False

    def observe(self, frame: np.ndarray | None) -> None:
        if frame is None or not frame.size:
            self.observe_classification(None)
            return

        # Check one pixel first to avoid scanning typical non-black frames.
        height, width = frame.shape[:2]
        visible = frame[height // 2, width // 2].max() > 5 or frame.max() > 5
        self.observe_classification(not visible)

    def observe_classification(self, black: bool | None) -> None:
        if not black:
            self._black_since = None
            if black is not None:
                self._reported = False
            return

        now = monotonic()
        if self._black_since is None:
            self._black_since = now
        elif not self._reported and now - self._black_since >= 1.5:
            self._reported = True
            print("[mash-cv event] sustained-black-frame", file=sys.stderr, flush=True)

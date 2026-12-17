"""Common device stream and latest-frame semantics used by CV and preview."""
from __future__ import annotations

import threading
import time
import uuid
from abc import ABC, abstractmethod
from typing import Optional, Protocol

import numpy as np


class DeviceStream(Protocol):
    source: str
    stopped_error: str

    def stop(self) -> None: ...
    def is_alive(self) -> bool: ...
    def get_latest_bgr(self) -> np.ndarray | None: ...
    def get_latest_snapshot(self): ...
    def wait_for_frame(self, timeout: float = 5.0): ...
    def wait_for_new_snapshot(self, frame_id: int, timeout: float): ...
    def send_touch(self, cmd: dict) -> None: ...


class FrameBuffer(ABC):
    """One publication replaces the prior pixels and advances frameId."""

    source: str

    @abstractmethod
    def is_alive(self) -> bool: ...

    def __init__(self) -> None:
        self.width = 0
        self.height = 0
        self._latest_frame: Optional[np.ndarray] = None
        self._latest_lock = threading.Condition()
        self._stream_id = uuid.uuid4().hex
        self._frame_id = 0
        self._decoded_at_ms = None

    def _publish_frame(self, bgr: np.ndarray) -> None:
        with self._latest_lock:
            self._latest_frame = bgr
            self._frame_id += 1
            self._decoded_at_ms = int(time.time() * 1000)
            self._latest_lock.notify_all()

    def get_latest_snapshot(self):
        """Read pixels and identity together, giving callers an independent copy."""
        with self._latest_lock:
            if self._latest_frame is None:
                return None, None
            image = self._latest_frame.copy()
            return image, {
                "source": self.source,
                "streamId": self._stream_id,
                "frameId": self._frame_id,
                "decodedAtMs": self._decoded_at_ms,
                "width": image.shape[1],
                "height": image.shape[0],
            }

    def get_latest_bgr(self) -> Optional[np.ndarray]:
        with self._latest_lock:
            return None if self._latest_frame is None else self._latest_frame.copy()

    def wait_for_new_snapshot(self, frame_id: int, timeout: float):
        """Wait for a strictly newer publication within this connection."""
        deadline = time.monotonic() + timeout
        with self._latest_lock:
            while self._latest_frame is None or self._frame_id <= frame_id:
                remaining = deadline - time.monotonic()
                if remaining <= 0 or not self.is_alive():
                    return None, None
                # Check for producer failure even if it exits without publishing.
                self._latest_lock.wait(min(remaining, 0.05))
            return self.get_latest_snapshot()

    def wait_for_frame(self, timeout: float = 5.0) -> Optional[np.ndarray]:
        image, _ = self.wait_for_new_snapshot(0, timeout)
        return image

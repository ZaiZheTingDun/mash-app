"""Frame stream for the exact Windows MuMu target resolved by the host."""

import os
import sys
import threading
import time

import cv2
import numpy as np

from mash_cv.black_frame import BlackFrameWarning
from mash_cv.host.mumu import Renderer


def capture_target(cmd: dict) -> dict | None:
    target = cmd.get("mumuCapture")
    serial = cmd.get("serial")
    display_id = cmd.get("displayId", 0)
    source = os.environ.get("MASH_CV_CAPTURE", "").strip().lower()
    if (
        source not in ("", "auto", "ipc")
        or cmd.get("control") is True
        or not isinstance(target, dict)
        or not serial
        or target.get("serial") != serial
        or target.get("displayId") != display_id
        or type(display_id) is not int
        or display_id < 0
        or type(target.get("instance")) is not int
        or target["instance"] < 0
        or not target.get("root")
        or not target.get("sdk")
    ):
        return None
    return target


class MuMuStream:
    def __init__(self, target: dict, max_size: int, max_fps: int):
        self._target = target
        self._max_size = max_size
        self._interval = 1 / (max_fps if max_fps > 0 else 12)
        self._stop = threading.Event()
        self._frames = threading.Condition()
        self._max_frame_age = max(1.0, 3 * self._interval)
        self._latest = None
        self._observed_at = 0.0
        self._frame_id = 0
        self._decoded_at_ms = 0
        self._thread = None
        self._black_frame_warning = BlackFrameWarning()
        self.width = self.height = 0

    def start(self) -> tuple[int, int]:
        renderer = Renderer(
            self._target["root"], self._target["sdk"],
            self._target["instance"], self._target["displayId"],
        )
        try:
            scale = min(1, self._max_size / max(renderer.width, renderer.height)) if self._max_size else 1
            self.width = max(1, round(renderer.width * scale))
            self.height = max(1, round(renderer.height * scale))
            frame = self._read(renderer)
            if frame is None:
                raise RuntimeError("MuMu renderer did not return a usable first frame")
            self._publish(frame)
            self._thread = threading.Thread(target=self._capture, args=(renderer,), daemon=True)
            self._thread.start()
        except BaseException:
            renderer.close()
            raise
        return self.width, self.height

    def _read(self, renderer):
        pixels = renderer.read()
        if pixels is None:
            self._black_frame_warning.observe(None)
            return None
        raw = np.frombuffer(pixels, dtype=np.uint8)
        rgba = raw.reshape((renderer.height, renderer.width, 4))[::-1]
        frame = cv2.cvtColor(rgba, cv2.COLOR_RGBA2BGR)
        self._black_frame_warning.observe(frame)
        if frame.mean() < 2:
            return None
        if (self.width, self.height) != (renderer.width, renderer.height):
            frame = cv2.resize(frame, (self.width, self.height), interpolation=cv2.INTER_AREA)
        return frame

    def _capture(self, renderer) -> None:
        try:
            while not self._stop.wait(self._interval):
                self._publish(self._read(renderer))
        except Exception as exc:
            print(f"[mumu-capture] {exc}", file=sys.stderr)
        finally:
            self._mark_stopped()
            renderer.close()

    def _mark_stopped(self) -> None:
        with self._frames:
            self._stop.set()
            self._latest = None
            self._frames.notify_all()

    def _publish(self, frame):
        with self._frames:
            if self._stop.is_set():
                return
            self._latest = frame
            if frame is not None:
                self._frame_id += 1
                self._observed_at = time.monotonic()
                self._decoded_at_ms = int(time.time() * 1000)
            self._frames.notify_all()

    def _has_fresh_frame(self, after: int) -> bool:
        return (
            self._latest is not None
            and self._frame_id > after
            and time.monotonic() - self._observed_at <= self._max_frame_age
        )

    def wait_for_new_snapshot(self, frame_id: int, timeout: float):
        with self._frames:
            self._frames.wait_for(
                lambda: self._stop.is_set() or self._has_fresh_frame(frame_id),
                timeout=timeout,
            )
            if not self._has_fresh_frame(frame_id):
                return None, None
            return self._latest.copy(), {
                "source": "mumu-ipc", "frameId": self._frame_id,
                "decodedAtMs": self._decoded_at_ms, "width": self.width, "height": self.height,
            }

    def get_latest_snapshot(self):
        return self.wait_for_new_snapshot(0, 0)

    def wait_for_frame(self, timeout: float = 5.0):
        return self.wait_for_new_snapshot(0, timeout)[0]

    def _encode(self, extension, wait, params=()):
        frame = self.wait_for_frame(wait)
        if frame is None:
            return None
        ok, encoded = cv2.imencode(extension, frame, params)
        return encoded.tobytes() if ok else None

    def get_latest_jpeg(self, quality=85, wait=0.0):
        return self._encode(".jpg", wait, [cv2.IMWRITE_JPEG_QUALITY, quality])

    def get_latest_png(self, wait=0.0):
        return self._encode(".png", wait)

    def is_decoder_alive(self) -> bool:
        return not self._stop.is_set() and self._thread is not None and self._thread.is_alive()

    def send_touch(self, _cmd: dict) -> None:
        raise RuntimeError("MuMu frame source has no scrcpy control channel")

    def stop(self) -> None:
        self._mark_stopped()
        if self._thread is not None:
            self._thread.join(timeout=1.5)

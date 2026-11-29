"""Frame stream for the exact Windows MuMu target resolved by the host."""

import json
import os
import subprocess
import sys
import threading
import time

import cv2
import numpy as np

from mash_cv.host.process import hidden_process_options
from mash_cv.ocr_protocol import read_message


_START_TIMEOUT = 10.0
_STOP_TIMEOUT = 0.75


def _spawn_worker(request: dict) -> subprocess.Popen:
    env = os.environ.copy()
    env["MASH_CV_PROCESS_MODE"] = "mumu-worker"
    env["MASH_CV_MUMU_REQUEST"] = json.dumps(request)
    command = [sys.executable] if getattr(sys, "frozen", False) else [sys.executable, "-m", "mash_cv"]
    return subprocess.Popen(
        command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env,
        **hidden_process_options(),
    )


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
        self._request = {**target, "maxSize": max_size, "maxFps": max_fps}
        self._interval = 1 / (max_fps if max_fps > 0 else 12)
        self._stop = threading.Event()
        self._frames = threading.Condition()
        self._max_frame_age = max(1.0, 3 * self._interval)
        self._latest = None
        self._observed_at = 0.0
        self._frame_id = 0
        self._decoded_at_ms = 0
        self._process = None
        self._thread = None
        self._error = None
        self.width = self.height = 0

    def start(self) -> tuple[int, int]:
        # Native calls can block indefinitely. Keep them out of the process
        # that must still be able to start scrcpy.
        try:
            self._process = _spawn_worker(self._request)
            self._thread = threading.Thread(
                target=self._receive, args=(self._process.stdout,), daemon=True
            )
            self._thread.start()
            with self._frames:
                self._frames.wait_for(
                    lambda: self._stop.is_set() or self._frame_id > 0,
                    timeout=_START_TIMEOUT,
                )
                if self._stop.is_set() or self._frame_id == 0:
                    raise RuntimeError(self._error or "MuMu renderer first frame timed out")
            return self.width, self.height
        except BaseException:
            self.stop()
            raise

    def _receive(self, pipe) -> None:
        try:
            with pipe as output:
                while not self._stop.is_set():
                    header, payload = read_message(output)
                    if "error" in header:
                        raise RuntimeError(header["error"])
                    frame = None
                    if payload:
                        width, height = header["width"], header["height"]
                        if width <= 0 or height <= 0 or len(payload) != width * height * 3:
                            raise RuntimeError("invalid MuMu frame dimensions")
                        frame = np.frombuffer(payload, dtype=np.uint8).reshape((height, width, 3))
                    self._publish(frame)
        except (EOFError, OSError, RuntimeError, KeyError, ValueError) as exc:
            self._error = str(exc)
            if not self._stop.is_set():
                print(f"[mumu-capture] {exc}", file=sys.stderr)
        finally:
            self._mark_stopped()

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
                self.height, self.width = frame.shape[:2]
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
        process = self._process
        if process is None:
            return
        if process.stdin is not None:
            process.stdin.close()
        try:
            process.wait(timeout=_STOP_TIMEOUT)
        except subprocess.TimeoutExpired:
            process.kill()
            try:
                process.wait(timeout=_STOP_TIMEOUT)
            except subprocess.TimeoutExpired:
                threading.Thread(target=process.wait, daemon=True).start()
        if self._thread is not None and self._thread.ident is not None:
            self._thread.join(timeout=_STOP_TIMEOUT)
        elif process.stdout is not None:
            process.stdout.close()
        self._process = None

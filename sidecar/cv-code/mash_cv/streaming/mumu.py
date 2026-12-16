"""Native acquisition and gestures share one SDK handle on a dedicated worker."""
import base64
import queue
import threading
import time
from concurrent.futures import Future
from pathlib import Path

import cv2

from mash_cv.streaming.protocol import FrameBuffer
from mash_cv.streaming.gesture import validate_events
from mash_cv.host.mumu_sdk import Capture, Session, sdk_path


def validate_target(cmd):
    index = cmd.get("vmIndex")
    if not cmd.get("installPath") or type(index) is not int or not 0 <= index < 2**31:
        raise ValueError("missing or invalid MuMu installation or instance")
    if cmd.get("control") and not cmd.get("packageName"):
        raise ValueError("MuMu control requires a running game")


def connect(cmd):
    root = Path(cmd["installPath"])
    return Session(sdk_path(root, cmd.get("androidVersion")), root, cmd["vmIndex"])


def display_id(session, cmd):
    package = cmd.get("packageName")
    return session.resolve_display(package, 0) if package else 0


def snapshot(cmd):
    validate_target(cmd)
    with connect(cmd) as session:
        display = display_id(session, cmd)
        frame = Capture(session, display).bgr()
    ok, encoded = cv2.imencode(".png", frame)
    if not ok:
        raise RuntimeError("MuMu PNG encoding failed")
    return {"ok": True, "displayId": display, "width": frame.shape[1],
            "height": frame.shape[0], "pngB64": base64.b64encode(encoded).decode("ascii")}


class MumuStream(FrameBuffer):
    source = "mumu"
    stopped_error = "MuMu stream stopped"

    def __init__(self, cmd):
        super().__init__()
        self.cmd = cmd
        self._stop = threading.Event()
        self._last_publication = None
        self._ready = Future()
        self._requests = queue.Queue()
        self._worker = threading.Thread(target=self._run, daemon=True)

    def start(self):
        self._worker.start()
        try:
            return self._ready.result(timeout=12)
        except Exception:
            self.stop()
            raise

    def stop(self):
        self._stop.set()
        self._requests.put(None)
        if self._worker.ident is not None:
            self._worker.join(timeout=3)
            if self._worker.is_alive():
                raise RuntimeError("MuMu SDK did not disconnect")

    def is_alive(self):
        return not self._stop.is_set() and self._worker.is_alive()

    def _publish_frame(self, bgr):
        with self._latest_lock:
            if not self._stop.is_set():
                self._last_publication = time.monotonic()
                super()._publish_frame(bgr)

    def _check_freshness(self):
        # A blocked DLL call leaves the worker alive. Retire its last frame
        # and prevent queued gestures from reaching the device after timeout.
        if self._last_publication is not None and time.monotonic() - self._last_publication > 5:
            self.stopped_error = "MuMu capture timed out, reconnect"
            self._stop.set()
        if self._stop.is_set():
            self._latest_frame = None

    def get_latest_snapshot(self):
        with self._latest_lock:
            self._check_freshness()
            return super().get_latest_snapshot()

    def get_latest_bgr(self):
        with self._latest_lock:
            self._check_freshness()
            return super().get_latest_bgr()

    def control_info(self):
        if self.cmd.get("control"):
            return {"version": 1, "streamId": self._stream_id, "source": self.source}
        return None

    def send_touch(self, cmd):
        if not self.control_info() or cmd.get("streamId") != self._stream_id:
            raise ValueError("stale MuMu stream session")
        if (cmd.get("width"), cmd.get("height")) != (self.width, self.height):
            raise ValueError("MuMu dimensions changed")
        events = cmd.get("events")
        validate_events(events, self.width, self.height, self.source)
        future = Future()
        with self._latest_lock:
            self._check_freshness()
            if not self.is_alive() or self._latest_frame is None:
                raise RuntimeError(self.stopped_error)
            self._requests.put((events, future))
        try:
            future.result(timeout=events[-1]["atMs"] / 1000 + 5)
        except TimeoutError as exc:
            self._stop.set()
            raise RuntimeError("MuMu gesture timed out; reconnect before retrying") from exc

    def _invalidate(self):
        with self._latest_lock:
            self._latest_frame = None
            self._latest_lock.notify_all()
            while True:
                try:
                    pending = self._requests.get_nowait()
                except queue.Empty:
                    break
                if pending:
                    pending[1].set_exception(RuntimeError(self.stopped_error))

    def _run(self):
        try:
            for attempt in range(3):
                if self._stop.is_set():
                    break
                try:
                    with connect(self.cmd) as session:
                        self._produce(session)
                    return
                except (RuntimeError, OSError):
                    self._invalidate()
                    if not self._ready.done() or attempt == 2 or self._stop.wait(0.25):
                        raise
        except Exception as exc:
            self.stopped_error = f"MuMu stream stopped: {exc}"
            if not self._ready.done():
                self._ready.set_exception(exc)
        finally:
            self._stop.set()
            self._invalidate()

    def _produce(self, session):
        display = display_id(session, self.cmd)
        capture = Capture(session, display)
        control = session.touch_functions(display) if self.cmd.get("control") else None
        if self._ready.done() and display != self.display_id:
            raise ValueError("MuMu game display changed, reconnect")
        self.display_id = display
        deadline = 0
        check_display = time.monotonic() + 1
        while not self._stop.is_set():
            try:
                request = self._requests.get(timeout=max(0, deadline - time.monotonic()))
            except queue.Empty:
                deadline = time.monotonic() + 1 / 30
                if time.monotonic() >= check_display:
                    if display_id(session, self.cmd) != display:
                        raise ValueError("MuMu game display changed, reconnect")
                    check_display = time.monotonic() + 1
                frame = capture.bgr()
                height, width = frame.shape[:2]
                if not self._ready.done():
                    self.width, self.height = width, height
                elif (width, height) != (self.width, self.height):
                    raise ValueError("MuMu resolution changed, reconnect")
                self._publish_frame(frame)
                # The start acknowledgement promises an immediately readable frame.
                if not self._ready.done() and not self._stop.is_set():
                    self._ready.set_result((width, height))
                continue
            if request is None:
                return
            events, future = request
            try:
                with self._latest_lock:
                    self._check_freshness()
                    if self._stop.is_set():
                        raise RuntimeError(self.stopped_error)
                if (display_id(session, self.cmd) != display
                        or capture.current_size() != (self.width, self.height)):
                    raise ValueError("MuMu display changed, reconnect")
                self._gesture(events, *control)
                # No consumer may observe a pre-UP frame after a successful gesture.
                with self._latest_lock:
                    self._latest_frame = None
                frame = capture.bgr()
                if frame.shape[:2] != (self.height, self.width):
                    raise ValueError("MuMu resolution changed, reconnect")
                self._publish_frame(frame)
                deadline = time.monotonic() + 1 / 30
            except Exception as exc:
                self._stop.set()
                future.set_exception(RuntimeError(str(exc)))
                raise
            future.set_result(None)

    def _gesture(self, events, down, up):
        started = time.monotonic()
        contact = False
        try:
            for event in events:
                # atMs is relative to DOWN. SDK call latency must not accumulate.
                remaining = started + event["atMs"] / 1000 - time.monotonic()
                if self._stop.wait(max(0, remaining)):
                    raise RuntimeError("MuMu gesture cancelled")
                if event["action"] != 1:
                    contact = True
                    down(event["x"], event["y"])
        finally:
            if contact:
                up()

"""Native acquisition and gestures share one SDK handle on a dedicated worker."""
import base64
import queue
import sys
import threading
import time
from concurrent.futures import Future
from pathlib import Path

import cv2

from mash_cv.streaming.protocol import FrameBuffer
from mash_cv.streaming.gesture import validate_events
from mash_cv.host.mumu_sdk import Capture, Session, sdk_path
from mash_cv.host.mumu_window import WindowCapture, WindowPaintError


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


_BLACK_SECONDS = 1.5
_WINDOW_ATTEMPTS = 3
_WINDOW_HINT = "请将游戏合回 MuMu 主窗口，切到游戏标签并保持窗口可见后重试。"


def _black(frame):
    # Secure layers can leave a few bright pixels over an otherwise black frame.
    return sum(cv2.mean(frame)[:3]) / 3 < 2.0


class NativeFrames:
    """Only replace the pixels. Display identity, size and input stay with the SDK."""

    def __init__(self, session, display, cmd, stop=None):
        self.session = session
        self.display = display
        self.cmd = cmd
        self.stop = stop or threading.Event()
        self.sdk = Capture(session, display)
        self.enabled = cmd.get("windowFallback") is True and bool(cmd.get("packageName"))
        self.window = None
        self.black_since = None

    def _warn(self, message):
        print(f"[mumu-window-warning] MuMu #{self.cmd['vmIndex']}：{message}", file=sys.stderr, flush=True)

    def check_target(self, size=None):
        if display_id(self.session, self.cmd) != self.display:
            raise ValueError("MuMu game display changed, reconnect")
        if size is not None and self.sdk.current_size() != size:
            raise ValueError("MuMu resolution changed, reconnect")
        if self.window is not None:
            try:
                self.window.validate()
            except (ValueError, OSError) as exc:
                self._window_failed(exc)

    def _window_failed(self, exc):
        message = f"窗口回退不可用（{exc}）。{_WINDOW_HINT}"
        self._warn(message)
        raise ValueError(message) from exc

    def _persistent_black(self, frame):
        if not _black(frame):
            self.black_since = None
            return False
        now = time.monotonic()
        if self.black_since is None:
            self.black_since = now
            return False
        return now - self.black_since >= _BLACK_SECONDS

    def _switch_to_window(self, size):
        self.check_target(size)
        try:
            candidate = WindowCapture(self.cmd.get("window"), size)
        except (ValueError, OSError) as exc:
            self._window_failed(exc)
        return self._window_frame(candidate)

    def _window_frame(self, window):
        switching = self.window is None
        size = window.sdk_size
        for attempt in range(_WINDOW_ATTEMPTS):
            if attempt and self.stop.wait(0.1):
                raise RuntimeError("MuMu capture cancelled")
            try:
                frame = window.bgr()
            except WindowPaintError as exc:
                failure = exc
            except (ValueError, OSError) as exc:
                self._window_failed(exc)
            else:
                # The SDK already passed the black threshold on first switch.
                if not self._persistent_black(frame):
                    if switching:
                        self.check_target(size)
                        self.window = window
                        self._warn("SDK 持续黑屏，已切换到窗口截图。请在 MuMu 主窗口中保持游戏标签选中，"
                                   "不要切换标签、拆分窗口或最小化。")
                    return frame
                failure = ValueError("窗口截图仍为黑屏" if switching else "窗口截图和 SDK 均持续黑屏")

            # Share one retry budget for black pixels and incomplete paints.
            if self.stop.is_set():
                raise RuntimeError("MuMu capture cancelled")
            self.check_target(size)
            try:
                sdk_frame = self.sdk.bgr()
            except (RuntimeError, OSError):
                # An optional SDK probe must not cut short the first window paint.
                # An established window stream keeps its existing reconnect path.
                if not switching or attempt + 1 == _WINDOW_ATTEMPTS:
                    raise
                continue
            if (sdk_frame.shape[1], sdk_frame.shape[0]) != size:
                raise ValueError("MuMu resolution changed, reconnect")
            if not _black(sdk_frame):
                self.window = None
                self.black_since = None
                if not switching:
                    self._warn("窗口截图不可用，已恢复 SDK 采集。")
                return sdk_frame
        self._window_failed(failure)

    def thumbnail(self):
        # Discovery visits even unselected instances serially. A thumbnail is
        # a single best-effort sample, with no stream switch, delay or log event.
        frame = self.sdk.bgr()
        if self.enabled and _black(frame):
            size = frame.shape[1], frame.shape[0]
            self.check_target(size)
            frame = WindowCapture(self.cmd.get("window"), size).bgr()
        return frame

    def bgr(self, *, wait_for_image=False):
        if not self.enabled:
            return self.sdk.bgr()
        if self.window is not None:
            return self._window_frame(self.window)
        while True:
            frame = self.sdk.bgr()
            if self._persistent_black(frame):
                return self._switch_to_window((frame.shape[1], frame.shape[0]))
            # Startup and one-off snapshots need a usable first frame. During a
            # running stream, keep delivering live transitions at the usual rate.
            if not wait_for_image or self.black_since is None:
                return frame
            if self.stop.wait(1 / 30):
                raise RuntimeError("MuMu capture cancelled")


def snapshot(cmd):
    validate_target(cmd)
    with connect(cmd) as session:
        display = display_id(session, cmd)
        capture = NativeFrames(session, display, cmd)
        frame = capture.thumbnail() if cmd.get("listPreview") else capture.bgr(wait_for_image=True)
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
        capture = NativeFrames(session, display, self.cmd, self._stop)
        control = session.touch_functions(display) if self.cmd.get("control") else None
        if self._ready.done() and display != self.display_id:
            raise ValueError("MuMu game display changed, reconnect")
        self.display_id = display
        # _ready acknowledges the stream only once. Each SDK connection needs its own first frame.
        first_frame = True
        deadline = 0
        check_display = time.monotonic() + 1
        while not self._stop.is_set():
            try:
                request = self._requests.get(timeout=max(0, deadline - time.monotonic()))
            except queue.Empty:
                deadline = time.monotonic() + 1 / 30
                if time.monotonic() >= check_display:
                    capture.check_target((self.width, self.height) if capture.window else None)
                    check_display = time.monotonic() + 1
                frame = capture.bgr(wait_for_image=first_frame)
                height, width = frame.shape[:2]
                if not self._ready.done():
                    self.width, self.height = width, height
                elif (width, height) != (self.width, self.height):
                    raise ValueError("MuMu resolution changed, reconnect")
                self._publish_frame(frame)
                first_frame = False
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
                capture.check_target((self.width, self.height))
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

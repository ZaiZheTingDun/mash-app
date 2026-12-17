"""MuMu Player frame source: renderer IPC, with a window-capture fallback.

Why this exists
---------------
Scrcpy (and ``adb screencap``) read pixels through Android's SurfaceFlinger.
When the game marks its window with ``FLAG_SECURE``, every one of those paths
returns black pixels, so template matching has nothing to work with.

Two host-side ways out, tried in this order:

1. **Renderer IPC** (``external_renderer_ipc.dll`` -> ``nemu_capture_display``).
   Fast, native resolution, no window focus needed. *However* MuMu composites
   that display itself and still drops secure layers, so with FGO (or any
   FLAG_SECURE app) in the foreground the frame is entirely black. Measured on
   MuMu 12 / Android 15: 1920x1080, mean pixel 0.00, max 0.

2. **Window capture** (``PrintWindow`` on MuMu's ``nemudisplay`` child window,
   class ``nemuwin``). Asks the Qt host window to paint itself into a memory
   DC, so we read the pixels the user actually sees on the desktop.
   FLAG_SECURE never enters the picture because the flag lives inside the
   guest. Verified to return live, sharp 16:9 game frames while the IPC path
   is black.

``source`` in ``capture_config.json`` selects the strategy:

    "auto"    try IPC, fall back to window capture when the frame is blank
    "ipc"     IPC only (fails loudly if the frame is black)
    "window"  window capture only
    "scrcpy"  stock behaviour, this module is not used

Startup failures fall through to scrcpy in the ADB session, so leaving the config
out keeps stock behaviour.
"""

from __future__ import annotations

import ctypes
import json
import os
import sys
import threading
import time
from typing import Optional

import cv2
import numpy as np

from mash_cv.streaming.protocol import FrameBuffer
from mash_cv.host import mumu as host_mumu
from mash_cv.host.mumu_native import (
    MIN_SURFACE_H,
    MIN_SURFACE_W,
    RendererIPC,
    WindowBitmap,
    isolate_native_stdout,
    winapi,
)


_CONFIG_PATH = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "capture_config.json")


def load_config() -> dict:
    """Read capture_config.json, then let env vars override it."""
    cfg: dict = {}
    try:
        with open(_CONFIG_PATH, "r", encoding="utf-8") as fh:
            loaded = json.load(fh)
        if isinstance(loaded, dict):
            cfg.update(loaded)
    except FileNotFoundError:
        pass
    except Exception as exc:  # noqa: BLE001
        print(f"[mumu-capture] bad capture_config.json: {exc}", file=sys.stderr)

    env_source = os.environ.get("MASH_CV_CAPTURE")
    if env_source:
        cfg["source"] = env_source.strip().lower()
    env_window = os.environ.get("MASH_CV_MUMU_WINDOW")
    if env_window:
        cfg["windowTitle"] = env_window
    cfg.setdefault("source", "scrcpy")
    return cfg


def is_blank(frame: Optional[np.ndarray], threshold: float = 2.0) -> bool:
    """True when the frame carries no visible content.

    Mean brightness is the right signal, not variance: a secure layer is not
    always *exactly* zero. FGO's in-game frames measured mean 0.1 / std 3.1
    (a handful of surviving HUD pixels), which a mean+std test would have
    waved through as a usable frame.
    """
    if frame is None or frame.size == 0:
        return True
    flat = frame.reshape(-1, frame.shape[2]) if frame.ndim == 3 else frame.reshape(-1, 1)
    return float(flat.mean()) < threshold


# ---------------------------------------------------------------------------
# stream
# ---------------------------------------------------------------------------


class MuMuStream(FrameBuffer):
    """Publishes BGR frames from MuMu, like ScrcpyStream does.

    ``source``: "auto" (IPC, then window capture when IPC is blank),
    "ipc", "window", or "scrcpy" (not handled here).
    """

    def __init__(
        self,
        target: dict,
        display_id: int,
        target_fps: float = 12.0,
        max_size: int = 0,
        flip_vertical: bool = True,
        source: str = "auto",
        window_title: str = "",
        native_size: Optional[tuple[int, int]] = None,
        blank_switch_frames: int = 18,
        window_wait_ms: int = 12000,
        adb_path: str = "",
        serial: str = "",
    ) -> None:
        super().__init__()
        self.target = target
        self.mumu_root = target["root"]
        self.vm_index = target["vmIndex"]
        self.package = target["package"]
        self.display_id = display_id
        self.target_fps = max(1.0, float(target_fps))
        self.max_size = int(max_size or 0)
        self.flip_vertical = bool(flip_vertical)
        self._strategy = str(source or "auto").lower()
        self.window_title = window_title or ""
        self.native_size = tuple(native_size) if native_size else None
        self.blank_switch_frames = max(1, int(blank_switch_frames))
        self.window_wait_ms = max(0, int(window_wait_ms))
        self.adb_path = adb_path or ""
        self.serial = serial or ""

        self._api: Optional[RendererIPC] = None
        self._handle = 0
        self._buffer: Optional[ctypes.Array] = None
        self._raw_w = 0
        self._raw_h = 0

        self._mode: Optional[str] = None
        self._painter: Optional[WindowBitmap] = None
        self._surface_hwnd = 0
        self._top_hwnd = 0
        self._window_pid = 0
        self._window_title = ""
        self._paint_parent = False
        self._iconic_notice = False
        self._last_ipc_retry = 0.0
        self._window_warning = None
        self._thread: Optional[threading.Thread] = None
        self._stop_event = threading.Event()
        self.stopped_error = "MuMu capture stopped"

    # -- lifecycle -----------------------------------------------------------

    def _mode_order(self) -> list[str]:
        if self._strategy == "ipc":
            return ["ipc"]
        if self._strategy == "window":
            return ["window"]
        return ["ipc", "window"]

    def start(self) -> tuple[int, int]:
        problems: list[str] = []
        for mode in self._mode_order():
            try:
                probe = self._open(mode)
            except host_mumu.UnmatchedMuMuDevice:
                self._teardown()
                raise
            except Exception as exc:  # noqa: BLE001
                problems.append(f"{mode}: {exc}")
                print(f"[mumu-capture] {mode} unavailable ({exc})", file=sys.stderr)
                self._teardown()
                continue

            if mode == "ipc" and is_blank(probe):
                problems.append("ipc: frame is blank (FLAG_SECURE layer)")
                print(
                    "[mumu-capture] renderer IPC returned a blank frame; "
                    "MuMu drops secure layers, trying window capture",
                    file=sys.stderr,
                )
                self._teardown()
                continue

            self._mode = mode
            self._stop_event.clear()
            self._publish(probe)
            self._thread = threading.Thread(
                target=self._capture_loop, name=f"mumu-{mode}", daemon=True
            )
            self._thread.start()
            print(
                f"[mumu-capture] {mode} mode @ {self.width}x{self.height} "
                f"({self.target_fps:.0f} fps)",
                file=sys.stderr,
            )
            return self.width, self.height

        raise RuntimeError("no usable MuMu frame source: " + "; ".join(problems))

    def _open(self, mode: str) -> Optional[np.ndarray]:
        """Connect one backend and return its first converted frame."""
        if mode == "ipc":
            isolate_native_stdout()
            self._connect_ipc()
            frame = self._grab_ipc()
        else:
            frame = self._open_window_retrying()
            if frame is None:
                raise RuntimeError("first frame unavailable")
            return frame
        if frame is None:
            raise RuntimeError("first frame unavailable")
        return frame

    def _open_window_retrying(self, wait_ms: Optional[float] = None) -> Optional[np.ndarray]:
        """Attach to MuMu's window, retrying while the instance boots.

        Mash is often started before (or while) the emulator instance comes
        up, and MuMu recreates its render window on every instance launch.
        Bailing out on the first miss would drop us onto scrcpy and back to a
        black screen, so poll for a bounded window instead.
        """
        budget = (self.window_wait_ms if wait_ms is None else wait_ms) / 1000.0
        deadline = time.monotonic() + max(0.0, budget)
        last: object = "window not found"
        announced = False
        while True:
            try:
                self._attach_window()
                frame = self._grab_window()
                if not is_blank(frame):
                    return frame
                last = "window returned no usable frame"
            except (host_mumu.AmbiguousMuMuWindow, host_mumu.UnmatchedMuMuDevice):
                raise
            except Exception as exc:  # noqa: BLE001
                last = exc
            if time.monotonic() >= deadline:
                raise RuntimeError(f"MuMu window unusable after {budget:.0f}s ({last})")
            if not announced:
                print(
                    f"[mumu-capture] waiting up to {budget:.0f}s for MuMu's window ({last})",
                    file=sys.stderr,
                )
                announced = True
            time.sleep(0.4)

    def stop(self) -> None:
        self._stop_event.set()
        with self._latest_lock:
            self._latest_frame = None
            self._latest_lock.notify_all()
        if self._thread is not None and self._thread.is_alive():
            self._thread.join(timeout=1.5)
        self._thread = None
        self._teardown()

    def _teardown(self) -> None:
        self._disconnect_ipc()
        if self._painter is not None:
            self._painter.release()
            self._painter = None
        self._surface_hwnd = 0
        self._top_hwnd = 0
        self._window_pid = 0
        self._window_title = ""
        self._mode = None

    # -- ipc backend ---------------------------------------------------------

    def _connect_ipc(self) -> None:
        host_mumu.verify_device(self.target, self.adb_path, self.serial)
        self._api = RendererIPC(self.mumu_root)
        print(f"[mumu-capture] dll: {self._api.path}", file=sys.stderr)

        handle = self._api.connect(self.mumu_root, self.vm_index)
        if handle <= 0:
            raise RuntimeError(f"nemu_connect failed for matched instance {self.vm_index}")
        self._handle = handle

        display_id = self._api.get_display_id(handle, self.package.encode("utf-8"), 0)
        if display_id != self.display_id:
            self._disconnect_ipc()
            raise RuntimeError(f"MuMu display changed: requested {self.display_id}, got {display_id}")

        width = ctypes.c_int(0)
        height = ctypes.c_int(0)
        ret = self._api.capture_display(
            handle, display_id, 0, ctypes.byref(width), ctypes.byref(height), None
        )
        if ret != 0 or width.value <= 0 or height.value <= 0:
            raise RuntimeError(f"capture probe failed (ret={ret}, {width.value}x{height.value})")

        self._raw_w = width.value
        self._raw_h = height.value
        self._buffer = ctypes.create_string_buffer(self._raw_w * self._raw_h * 4)
        self.width, self.height = self._target_size(self._raw_w, self._raw_h)

    def _disconnect_ipc(self) -> None:
        if self._api is not None and self._handle:
            try:
                self._api.disconnect(self._handle)
            except Exception:  # noqa: BLE001
                pass
        self._handle = 0
        self._buffer = None

    def _grab_ipc(self) -> Optional[np.ndarray]:
        assert self._api is not None and self._buffer is not None
        width = ctypes.c_int(self._raw_w)
        height = ctypes.c_int(self._raw_h)
        ret = self._api.capture_display(
            self._handle,
            self.display_id,
            len(self._buffer),
            ctypes.byref(width),
            ctypes.byref(height),
            ctypes.cast(self._buffer, ctypes.c_void_p),
        )
        if ret != 0:
            return None
        width_v = width.value or self._raw_w
        height_v = height.value or self._raw_h
        need = width_v * height_v * 4
        if need > len(self._buffer):
            return None

        raw = np.frombuffer(self._buffer, dtype=np.uint8, count=need).reshape(height_v, width_v, 4)
        frame = cv2.cvtColor(raw, cv2.COLOR_RGBA2BGR)
        if self.flip_vertical:
            frame = cv2.flip(frame, 0)
        if (width_v, height_v) != (self.width, self.height):
            frame = self._fit(frame)
        return frame

    # -- window backend ------------------------------------------------------

    def _attach_window(self) -> None:
        try:
            pid, expected_title = host_mumu.window_identity(
                self.target, self.adb_path, self.serial, self.display_id
            )
            found = winapi().find_surface(pid, expected_title, self.window_title)
        except host_mumu.AmbiguousMuMuWindow as exc:
            warning = str(exc)
            if warning != self._window_warning:
                print(f"[mumu-window-warning] {warning}", file=sys.stderr)
                self._window_warning = warning
            raise
        if not found:
            raise RuntimeError(
                "no MuMu window with a render surface on screen "
                "(instance not started, or window closed)"
            )
        surface, top, title = found
        self._window_warning = None
        self._surface_hwnd = surface
        self._top_hwnd = top
        self._window_pid = pid
        self._window_title = title
        # Paint the render child directly: it is exactly the 16:9 guest area,
        # no chrome to crop. If MuMu ever clears WS_VISIBLE on it (which makes
        # PrintWindow refuse), fall back to painting the top-level window and
        # cutting the child's rectangle out of it.
        self._paint_parent = False
        if self._painter is None:
            self._painter = WindowBitmap(winapi())
        self._painter.attach(surface)

        cap_w, cap_h = winapi().client_size(surface)
        if cap_w < MIN_SURFACE_W or cap_h < MIN_SURFACE_H:
            raise RuntimeError(
                f"window {title!r} has a {cap_w}x{cap_h} client rect "
                "(instance manager preview, not a guest display)"
            )

        native = (
            self.native_size
            or self._probe_native_size()
            or self._probe_native_size_adb()
        )
        self.width, self.height = self._target_size(*(native or (cap_w, cap_h)))
        print(
            f"[mumu-capture] window {title!r} {cap_w}x{cap_h} -> output {self.width}x{self.height}",
            file=sys.stderr,
        )

    def _probe_native_size(self) -> Optional[tuple[int, int]]:
        """Ask the renderer for the guest resolution so the window-scaled
        capture can be resized back to device pixels and CV scale stays put."""
        try:
            isolate_native_stdout()
            api = RendererIPC(self.mumu_root)
            handle = api.connect(self.mumu_root, self.vm_index)
            if handle <= 0:
                return None
            try:
                if api.get_display_id(handle, self.package.encode("utf-8"), 0) != self.display_id:
                    return None
                width = ctypes.c_int(0)
                height = ctypes.c_int(0)
                ret = api.capture_display(
                    handle, self.display_id, 0, ctypes.byref(width), ctypes.byref(height), None
                )
                if ret == 0 and width.value > 0 and height.value > 0:
                    return width.value, height.value
            finally:
                api.disconnect(handle)
        except Exception as exc:  # noqa: BLE001
            print(f"[mumu-capture] native size probe failed ({exc})", file=sys.stderr)
        return None

    def _probe_native_size_adb(self) -> Optional[tuple[int, int]]:
        """Last resort for the guest resolution: ask the device itself."""
        if not self.adb_path or not self.serial:
            return None
        try:
            import subprocess

            out = subprocess.run(
                [self.adb_path, "-s", self.serial, "shell", "wm", "size", "-d", str(self.display_id)],
                capture_output=True, text=True, timeout=6,
                encoding="utf-8", errors="replace",
            ).stdout
            for line in out.splitlines():
                if "size:" in line and "x" in line:
                    dims = line.split("size:")[-1].strip().split("x")
                    width, height = int(dims[0]), int(dims[1].split()[0])
                    if width > 0 and height > 0:
                        return width, height
        except Exception as exc:  # noqa: BLE001
            print(f"[mumu-capture] adb size probe failed ({exc})", file=sys.stderr)
        return None

    def _grab_window(self) -> Optional[np.ndarray]:
        if (host_mumu.window_owner(self._top_hwnd) != self._window_pid
                or host_mumu.window_owner(self._surface_hwnd) != self._window_pid
                or not host_mumu.is_child(self._top_hwnd, self._surface_hwnd)
                or winapi().window_text(self._top_hwnd) != self._window_title):
            return None
        frame = self._paint_once()
        if frame is None and not self._paint_parent:
            # The render child stopped accepting PrintWindow (hidden surface).
            # Repaint through the top-level window and crop it instead.
            print(
                "[mumu-capture] render surface refused PrintWindow; "
                "painting the top-level window instead",
                file=sys.stderr,
            )
            self._paint_parent = True
            if self._painter is not None:
                self._painter.release()
            frame = self._paint_once()
        if frame is None:
            return None
        if frame.shape[1] != self.width or frame.shape[0] != self.height:
            frame = self._fit(frame)
        return frame

    def _paint_once(self) -> Optional[np.ndarray]:
        if self._painter is None:
            return None
        api = winapi()
        target = self._top_hwnd if self._paint_parent else self._surface_hwnd
        if not target:
            return None
        if self._painter.hwnd != target:
            self._painter.attach(target)
        frame = self._painter.grab()
        if frame is None or not self._paint_parent:
            return frame
        rect = api.child_rect_in_parent(self._surface_hwnd, self._top_hwnd)
        if not rect:
            return None
        x, y, w, h = rect
        height, width = frame.shape[:2]
        if x < 0 or y < 0 or x + w > width or y + h > height or w <= 0 or h <= 0:
            return None
        return np.ascontiguousarray(frame[y:y + h, x:x + w])

    # -- shared --------------------------------------------------------------

    def _target_size(self, width: int, height: int) -> tuple[int, int]:
        if self.max_size and max(width, height) > self.max_size:
            scale = self.max_size / float(max(width, height))
            return max(1, int(round(width * scale))), max(1, int(round(height * scale)))
        return width, height

    def _fit(self, frame: np.ndarray) -> np.ndarray:
        interpolation = cv2.INTER_AREA
        if self.width > frame.shape[1]:
            interpolation = cv2.INTER_CUBIC
        return cv2.resize(frame, (self.width, self.height), interpolation=interpolation)

    def _grab(self) -> Optional[np.ndarray]:
        if self._mode == "window":
            return self._grab_window()
        return self._grab_ipc()

    # -- capture loop --------------------------------------------------------

    def _capture_loop(self) -> None:
        try:
            self._capture_frames()
        finally:
            with self._latest_lock:
                self._latest_frame = None
                self._latest_lock.notify_all()

    def _capture_frames(self) -> None:
        interval = 1.0 / self.target_fps
        failures = 0
        blanks = 0
        while not self._stop_event.is_set():
            # A minimized window has no client bitmap, so PrintWindow returns
            # nothing and we would march straight into "30 failures" death.
            # That is not a capture fault: handle it before touching a backend.
            if self._mode == "window" and self._minimized():
                with self._latest_lock:
                    self._latest_frame = None
                if self._window_to_ipc():
                    failures = 0
                    blanks = 0
                    continue
                if not self._iconic_notice:
                    print(
                        "[mumu-capture] MuMu window is minimized and the renderer IPC "
                        "is unusable here; waiting for it to be restored",
                        file=sys.stderr,
                    )
                    self._iconic_notice = True
                self._stop_event.wait(0.5)
                continue
            self._iconic_notice = False
            started = time.perf_counter()
            try:
                frame = self._grab()
            except Exception as exc:  # noqa: BLE001
                self.stopped_error = f"capture raised: {exc}"
                print(f"[mumu-capture] {self.stopped_error}", file=sys.stderr)
                return
            if frame is None:
                failures += 1
                # The emulator may have been restarted or its window recreated
                # under us: the handle goes stale while the process lives on.
                if failures in (10, 20):
                    if self._reconnect():
                        print("[mumu-capture] reconnected after capture failures", file=sys.stderr)
                        failures = 0
                        continue
                if failures >= 30:
                    self.stopped_error = "capture failed 30 times in a row"
                    print(f"[mumu-capture] {self.stopped_error}", file=sys.stderr)
                    return
            else:
                failures = 0
                self._publish(frame)
                # FLAG_SECURE is not on all the time: FGO's title screen comes
                # through the renderer IPC, the in-game screens do not. Watch
                # for the frame going black mid-session and hop onto window
                # capture without dropping the stream.
                if self._mode == "ipc" and "window" in self._mode_order():
                    blanks = blanks + 1 if is_blank(frame) else 0
                    if blanks >= self.blank_switch_frames:
                        blanks = 0
                        if self._switch_to_window():
                            print(
                                "[mumu-capture] game frame went black on IPC "
                                "(secure layer); switched to window capture",
                                file=sys.stderr,
                            )
                            continue
            delay = interval - (time.perf_counter() - started)
            if delay > 0:
                time.sleep(delay)

    def _minimized(self) -> bool:
        top = self._top_hwnd
        if not top:
            return False
        try:
            return winapi().is_iconic(top)
        except Exception:  # noqa: BLE001
            return False

    def _window_to_ipc(self) -> bool:
        """Use the renderer IPC while the window is minimized.

        MuMu keeps rendering into its own renderer when the window is iconified,
        so IPC normally still delivers live frames - it only goes blank when the
        guest turned FLAG_SECURE on. In that case stay on window capture and wait
        for the user to restore the window.
        """
        now = time.monotonic()
        if now - self._last_ipc_retry < 5.0:
            return False
        self._last_ipc_retry = now
        try:
            self._teardown()
            probe = self._open("ipc")
        except Exception as exc:  # noqa: BLE001
            print(
                f"[mumu-capture] IPC retry while minimized failed ({exc})",
                file=sys.stderr,
            )
            self._back_to_window()
            return False
        if probe is None or is_blank(probe):
            self._disconnect_ipc()
            self._back_to_window()
            return False
        self._mode = "ipc"
        self._publish(probe)
        print(
            "[mumu-capture] window minimized; continuing on renderer IPC",
            file=sys.stderr,
        )
        return True

    def _back_to_window(self) -> None:
        self._mode = "window"
        try:
            self._attach_window()
        except Exception:  # noqa: BLE001
            pass

    def _switch_to_window(self) -> bool:
        """Re-open the same stream through PrintWindow (called from the loop)."""
        backup_ipc = self._mode == "ipc"
        try:
            self._teardown()
            probe = self._open("window")
        except Exception as exc:  # noqa: BLE001
            print(f"[mumu-capture] window capture switch failed ({exc})", file=sys.stderr)
            if backup_ipc:
                try:
                    self._open("ipc")
                    self._mode = "ipc"
                except Exception:  # noqa: BLE001
                    pass
            return False
        self._mode = "window"
        if probe is not None:
            self._publish(probe)
        return True

    def _reconnect(self) -> bool:
        try:
            if self._mode == "window":
                self._attach_window()
                return self._grab_window() is not None

            self._disconnect_ipc()
            self._connect_ipc()
            return self._grab_ipc() is not None
        except Exception:  # noqa: BLE001
            return False

    def _publish(self, bgr: np.ndarray) -> None:
        with self._latest_lock:
            if self._stop_event.is_set():
                return
            self.source = f"mumu-{self._mode}"
            self._publish_frame(bgr)

    def is_alive(self) -> bool:
        return not self._stop_event.is_set() and self._thread is not None and self._thread.is_alive()

    def send_touch(self, cmd: dict) -> None:
        # This is the video-only path for ADB, separate from the native SDK session.
        raise RuntimeError("MuMu window capture has no scrcpy control channel")

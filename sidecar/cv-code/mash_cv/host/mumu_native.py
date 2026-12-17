"""Native renderer IPC and Win32 window capture for MuMu."""

from __future__ import annotations

import ctypes
import glob
import os
import sys
from typing import Optional

import numpy as np

from . import mumu


# ---------------------------------------------------------------------------
# Win32 typedefs
#
# ``ctypes.wintypes`` is not always present: PyInstaller runtimes ship a
# trimmed ``ctypes`` package without it, and importing it there fails at
# module load time (which would silently disable this whole frame source).
# The handful of types needed here are one-liners, so define them locally.
# ---------------------------------------------------------------------------

_HWND = ctypes.c_void_p
_HDC = ctypes.c_void_p
_HBITMAP = ctypes.c_void_p
_HGDIOBJ = ctypes.c_void_p
_LPARAM = ctypes.c_ssize_t
_LPWSTR = ctypes.c_wchar_p
_BOOL = ctypes.c_int
_UINT = ctypes.c_uint
_DWORD = ctypes.c_ulong
_WORD = ctypes.c_ushort


class _RECT(ctypes.Structure):
    _fields_ = [
        ("left", ctypes.c_long),
        ("top", ctypes.c_long),
        ("right", ctypes.c_long),
        ("bottom", ctypes.c_long),
    ]


_DLL_SUBPATHS = (
    os.path.join("shell", "sdk", "external_renderer_ipc.dll"),
    os.path.join("nx_main", "sdk", "external_renderer_ipc.dll"),
    os.path.join("nx_device", "15.0", "shell", "sdk", "external_renderer_ipc.dll"),
    os.path.join("nx_device", "12.0", "shell", "sdk", "external_renderer_ipc.dll"),
)

def _dll_candidates(root: str) -> list[str]:
    """Every plausible location of external_renderer_ipc.dll under *root*."""
    if not root or not os.path.isdir(root):
        return []
    found: list[str] = []
    for sub in _DLL_SUBPATHS:
        path = os.path.join(root, sub)
        if os.path.isfile(path):
            found.append(path)
    # MuMu rearranges these folders between releases; fall back to a shallow
    # search so a layout change does not silently disable the whole backend.
    for pattern in (
        os.path.join(root, "*", "sdk", "external_renderer_ipc.dll"),
        os.path.join(root, "*", "*", "sdk", "external_renderer_ipc.dll"),
        os.path.join(root, "*", "*", "shell", "sdk", "external_renderer_ipc.dll"),
    ):
        for path in glob.glob(pattern):
            if os.path.isfile(path) and path not in found:
                found.append(path)
    return found


# PrintWindow flag: ask the window to render its full content, including the
# GPU-composited layer that a plain BitBlt would miss.
_PW_RENDERFULLCONTENT = 0x00000002

_SURFACE_CLASSES = ("nemuwin",)

# Smallest client rect we accept as "a real guest display". MuMu's
# multi-instance manager hosts a ~192x108 preview pane that otherwise passes
# every other check and quietly produces a stream of nothing.
MIN_SURFACE_W = 320
MIN_SURFACE_H = 180

_stdout_isolated = False


def isolate_native_stdout() -> None:
    """Keep the DLL's C-level printf off the sidecar's JSON-RPC stdout.

    ``nemu_connect`` writes diagnostics ("product: ...", "nemu_connect
    instance_name: ...") straight to fd 1. The Rust host parses every stdout
    line as JSON, so those lines would poison the protocol. We hand Python a
    duplicate of the real fd and point fd 1 at the null device, which is what
    the DLL ends up writing to.
    """
    global _stdout_isolated
    if _stdout_isolated:
        return
    _stdout_isolated = True
    try:
        sys.stdout.flush()
        real_fd = os.dup(1)
        null_fd = os.open(os.devnull, os.O_WRONLY)
        os.dup2(null_fd, 1)
        os.close(null_fd)
        sys.stdout = os.fdopen(real_fd, "w", encoding="utf-8", newline="\n", buffering=1)
    except Exception as exc:  # noqa: BLE001
        print(f"[mumu-capture] stdout isolation skipped: {exc}", file=sys.stderr)


# ---------------------------------------------------------------------------
# DLL binding
# ---------------------------------------------------------------------------


class RendererIPC:
    def __init__(self, root: str) -> None:
        self.root = root
        self.lib = None
        self.path = None
        self._load()

    def _load(self) -> None:
        errors = []
        for candidate in _dll_candidates(self.root):
            if not os.path.exists(candidate):
                continue
            try:
                os.add_dll_directory(os.path.dirname(candidate))
            except Exception:  # noqa: BLE001
                pass
            try:
                self.lib = ctypes.WinDLL(candidate)
                self.path = candidate
                break
            except OSError as exc:
                errors.append(f"{candidate}: {exc}")
        if self.lib is None:
            detail = "; ".join(errors) if errors else "no candidate path exists"
            raise RuntimeError(f"cannot load external_renderer_ipc.dll under {self.root} ({detail})")

        c_int = ctypes.c_int
        lib = self.lib
        self.connect = lib.nemu_connect
        self.connect.argtypes = [ctypes.c_wchar_p, c_int]
        self.connect.restype = c_int
        self.disconnect = lib.nemu_disconnect
        self.disconnect.argtypes = [c_int]
        self.disconnect.restype = c_int
        self.get_display_id = lib.nemu_get_display_id
        self.get_display_id.argtypes = [c_int, ctypes.c_char_p, c_int]
        self.get_display_id.restype = c_int
        self.capture_display = lib.nemu_capture_display
        self.capture_display.argtypes = [
            c_int,
            c_int,
            c_int,
            ctypes.POINTER(c_int),
            ctypes.POINTER(c_int),
            ctypes.c_void_p,
        ]
        self.capture_display.restype = c_int


# ---------------------------------------------------------------------------
# Win32 window capture
# ---------------------------------------------------------------------------


class _BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", _DWORD),
        ("biWidth", ctypes.c_long),
        ("biHeight", ctypes.c_long),
        ("biPlanes", _WORD),
        ("biBitCount", _WORD),
        ("biCompression", _DWORD),
        ("biSizeImage", _DWORD),
        ("biXPelsPerMeter", ctypes.c_long),
        ("biYPelsPerMeter", ctypes.c_long),
        ("biClrUsed", _DWORD),
        ("biClrImportant", _DWORD),
    ]


class WinApi:
    """Thin user32/gdi32 wrapper: find MuMu's render surface, paint it to a DC."""

    def __init__(self) -> None:
        self.user32 = ctypes.WinDLL("user32", use_last_error=True)
        self.gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
        u, g = self.user32, self.gdi32

        self._enum_proc = ctypes.WINFUNCTYPE(_BOOL, _HWND, _LPARAM)
        u.EnumWindows.argtypes = [self._enum_proc, _LPARAM]
        u.EnumChildWindows.argtypes = [_HWND, self._enum_proc, _LPARAM]
        u.GetWindowTextW.argtypes = [_HWND, _LPWSTR, ctypes.c_int]
        u.GetWindowTextLengthW.argtypes = [_HWND]
        u.GetClassNameW.argtypes = [_HWND, _LPWSTR, ctypes.c_int]
        u.IsWindow.argtypes = [_HWND]
        u.IsWindowVisible.argtypes = [_HWND]
        u.GetClientRect.argtypes = [_HWND, ctypes.POINTER(_RECT)]
        u.GetWindowRect.argtypes = [_HWND, ctypes.POINTER(_RECT)]
        u.MapWindowPoints.argtypes = [
            _HWND, _HWND, ctypes.POINTER(_RECT), _UINT
        ]
        u.MapWindowPoints.restype = ctypes.c_int
        u.IsIconic.argtypes = [_HWND]
        u.GetDC.argtypes = [_HWND]
        u.GetDC.restype = _HDC
        u.ReleaseDC.argtypes = [_HWND, _HDC]
        u.PrintWindow.argtypes = [_HWND, _HDC, _UINT]
        u.PrintWindow.restype = _BOOL

        g.CreateCompatibleDC.argtypes = [_HDC]
        g.CreateCompatibleDC.restype = _HDC
        g.CreateCompatibleBitmap.argtypes = [_HDC, ctypes.c_int, ctypes.c_int]
        g.CreateCompatibleBitmap.restype = _HBITMAP
        g.SelectObject.argtypes = [_HDC, _HGDIOBJ]
        g.SelectObject.restype = _HGDIOBJ
        g.DeleteObject.argtypes = [_HGDIOBJ]
        g.DeleteDC.argtypes = [_HDC]
        g.GetDIBits.argtypes = [
            _HDC, _HBITMAP, _UINT, _UINT,
            ctypes.c_void_p, ctypes.c_void_p, _UINT,
        ]
        g.GetDIBits.restype = ctypes.c_int

    # -- lookups -------------------------------------------------------------

    def window_text(self, hwnd) -> str:
        n = self.user32.GetWindowTextLengthW(hwnd)
        if n <= 0:
            return ""
        buf = ctypes.create_unicode_buffer(n + 2)
        self.user32.GetWindowTextW(hwnd, buf, n + 2)
        return buf.value

    def is_iconic(self, hwnd) -> bool:
        """True when the window is minimized (no client bitmap is kept)."""
        return bool(self.user32.IsIconic(hwnd))

    def class_name(self, hwnd) -> str:
        buf = ctypes.create_unicode_buffer(256)
        self.user32.GetClassNameW(hwnd, buf, 256)
        return buf.value

    def client_size(self, hwnd) -> tuple[int, int]:
        rect = _RECT()
        if not self.user32.GetClientRect(hwnd, ctypes.byref(rect)):
            return 0, 0
        return rect.right - rect.left, rect.bottom - rect.top

    def child_rect_in_parent(self, child, parent) -> Optional[tuple[int, int, int, int]]:
        """Child window rect expressed in the parent's client coordinates."""
        rect = _RECT()
        if not self.user32.GetWindowRect(child, ctypes.byref(rect)):
            return None
        # NULL source handle = screen coordinates -> parent client coordinates
        if not self.user32.MapWindowPoints(None, parent, ctypes.byref(rect), 2):
            return None
        return rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top

    def find_surface(self, pid: int, expected_title: str, title_hint: str = ""):
        tops = []

        def visit_top(hwnd, _):
            if (self.user32.IsWindowVisible(hwnd)
                    and mumu.window_owner(hwnd) == pid
                    and self.window_text(hwnd).casefold() == expected_title.casefold()):
                tops.append(hwnd)
            return True

        self.user32.EnumWindows(self._enum_proc(visit_top), 0)
        if len(tops) > 1:
            raise mumu.AmbiguousMuMuWindow(
                f"在当前 MuMu 实例中发现多个同名窗口「{expected_title}」，请只保留目标窗口后重试"
            )
        if not tops or (title_hint and title_hint.casefold() not in expected_title.casefold()):
            return None

        top = tops[0]
        children = []

        def visit_child(hwnd, _):
            if (self.class_name(hwnd).casefold() in _SURFACE_CLASSES
                    and mumu.window_owner(hwnd) == pid):
                width, height = self.client_size(hwnd)
                if width >= MIN_SURFACE_W and height >= MIN_SURFACE_H:
                    children.append(hwnd)
            return True

        self.user32.EnumChildWindows(top, self._enum_proc(visit_child), 0)
        if len(children) > 1:
            raise mumu.AmbiguousMuMuWindow(
                f"MuMu 窗口「{expected_title}」有多个渲染区域，无法确认取帧窗口"
            )
        return (children[0], top, expected_title) if children else None


class WindowBitmap:
    """Reusable memory DC + DIB buffer for one window/size."""

    def __init__(self, api: WinApi) -> None:
        self.api = api
        self.hwnd = 0
        self.width = 0
        self.height = 0
        self._hdc = 0
        self._mdc = 0
        self._bmp = 0
        self._buf = None
        self._bih = None

    def attach(self, hwnd: int) -> None:
        if hwnd != self.hwnd:
            self.release()
            self.hwnd = hwnd

    def release(self) -> None:
        u, g = self.api.user32, self.api.gdi32
        if self._mdc:
            try:
                g.DeleteDC(self._mdc)
            except Exception:  # noqa: BLE001
                pass
        if self._bmp:
            try:
                g.DeleteObject(self._bmp)
            except Exception:  # noqa: BLE001
                pass
        if self._hdc and self.hwnd:
            try:
                u.ReleaseDC(self.hwnd, self._hdc)
            except Exception:  # noqa: BLE001
                pass
        self._mdc = self._bmp = self._hdc = 0
        self._buf = None
        self.width = self.height = 0

    def _ensure(self, width: int, height: int) -> bool:
        if self._mdc and (width, height) == (self.width, self.height):
            return True
        self.release()
        if not self.hwnd:
            return False
        u, g = self.api.user32, self.api.gdi32
        self._hdc = u.GetDC(self.hwnd)
        if not self._hdc:
            return False
        self._mdc = g.CreateCompatibleDC(self._hdc)
        self._bmp = g.CreateCompatibleBitmap(self._hdc, width, height)
        if not self._mdc or not self._bmp:
            return False
        self._buf = ctypes.create_string_buffer(width * height * 4)

        bih = _BITMAPINFOHEADER()
        bih.biSize = ctypes.sizeof(_BITMAPINFOHEADER)
        bih.biWidth = width
        bih.biHeight = -height  # negative -> top-down rows, no manual flip
        bih.biPlanes = 1
        bih.biBitCount = 32
        bih.biCompression = 0
        self._bih = bih
        self.width, self.height = width, height
        return True

    def grab(self) -> Optional[np.ndarray]:
        if not self.hwnd or not self.api.user32.IsWindow(self.hwnd):
            return None
        width, height = self.api.client_size(self.hwnd)
        if width <= 0 or height <= 0:
            return None
        if not self._ensure(width, height):
            return None
        original = self.api.gdi32.SelectObject(self._mdc, self._bmp)
        if not original:
            return None
        try:
            painted = self.api.user32.PrintWindow(self.hwnd, self._mdc, _PW_RENDERFULLCONTENT)
        finally:
            self.api.gdi32.SelectObject(self._mdc, original)
        if not painted:
            return None
        got = self.api.gdi32.GetDIBits(
            self._mdc, self._bmp, 0, height, self._buf, ctypes.byref(self._bih), 0
        )
        if got != height:
            return None
        raw = np.frombuffer(self._buf.raw, dtype=np.uint8).reshape(height, width, 4)
        return raw[:, :, :3].copy()  # BGRA -> BGR (row 0 is the top row)


_win_api: Optional[WinApi] = None


def winapi() -> WinApi:
    global _win_api
    if _win_api is None:
        _win_api = WinApi()
    return _win_api

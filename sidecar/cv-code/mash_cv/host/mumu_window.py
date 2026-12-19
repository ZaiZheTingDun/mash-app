"""PrintWindow capture of the exact render child reported by MuMuManager."""
import ctypes as ct
import time

import cv2
import numpy as np


# The bundled runtime need not include ctypes.wintypes.
class _Rect(ct.Structure):
    _fields_ = [(name, ct.c_long) for name in ("left", "top", "right", "bottom")]


class _BitmapHeader(ct.Structure):
    _fields_ = [
        ("size", ct.c_uint32), ("width", ct.c_int32), ("height", ct.c_int32),
        ("planes", ct.c_uint16), ("bits", ct.c_uint16),
        ("compression", ct.c_uint32), ("image_size", ct.c_uint32),
        ("x_pixels", ct.c_int32), ("y_pixels", ct.c_int32),
        ("colors", ct.c_uint32), ("important", ct.c_uint32),
    ]


def _libraries():
    user = ct.WinDLL("user32", winmode=0x800)
    gdi = ct.WinDLL("gdi32", winmode=0x800)
    handle, integer = ct.c_void_p, ct.c_int
    user.GetWindowThreadProcessId.argtypes = [handle, ct.POINTER(ct.c_uint32)]
    user.IsWindowVisible.argtypes = [handle]
    user.IsIconic.argtypes = [handle]
    user.IsChild.argtypes = [handle, handle]
    user.GetClientRect.argtypes = [handle, ct.POINTER(_Rect)]
    user.GetDC.argtypes = [handle]
    user.GetDC.restype = handle
    user.ReleaseDC.argtypes = [handle, handle]
    user.PrintWindow.argtypes = [handle, handle, ct.c_uint]
    gdi.CreateCompatibleDC.argtypes = [handle]
    gdi.CreateCompatibleDC.restype = handle
    gdi.CreateCompatibleBitmap.argtypes = [handle, integer, integer]
    gdi.CreateCompatibleBitmap.restype = handle
    gdi.SelectObject.argtypes = [handle, handle]
    gdi.SelectObject.restype = handle
    gdi.GetDIBits.argtypes = [
        handle, handle, ct.c_uint, ct.c_uint, ct.c_void_p, ct.POINTER(_BitmapHeader), ct.c_uint,
    ]
    gdi.DeleteObject.argtypes = [handle]
    gdi.DeleteDC.argtypes = [handle]
    return user, gdi


class WindowPaintError(ValueError):
    """The target is valid but a single window frame could not be read."""


class WindowCapture:
    def __init__(self, target, sdk_size):
        if not isinstance(target, dict) or not all(
            type(target.get(key)) is int and 0 < target[key] <= ct.c_void_p(-1).value
            for key in ("pid", "main", "render")
        ):
            raise ValueError("MuMu 未提供可用的窗口句柄")
        self.pid, self.main, self.render = target["pid"], target["main"], target["render"]
        self.sdk_size = sdk_size
        self.user, self.gdi = _libraries()

    def validate(self):
        for hwnd in (self.main, self.render):
            owner = ct.c_uint32()
            self.user.GetWindowThreadProcessId(hwnd, ct.byref(owner))
            if owner.value != self.pid:
                raise ValueError("MuMu 窗口已失效或所属进程已变化")
            if not self.user.IsWindowVisible(hwnd):
                raise ValueError("MuMu 窗口不可见")
        if self.user.IsIconic(self.main) or not self.user.IsChild(self.main, self.render):
            raise ValueError("MuMu 主窗口已最小化或渲染窗口已变化")
        rect = _Rect()
        if not self.user.GetClientRect(self.render, ct.byref(rect)):
            raise ValueError("无法读取 MuMu 渲染区域")
        w, h = rect.right - rect.left, rect.bottom - rect.top
        sw, sh = self.sdk_size
        # A scaled client can round its dimensions to whole pixels.
        if w <= 0 or h <= 0 or abs(w * sh - h * sw) > sw + sh:
            raise ValueError("MuMu 渲染区域与游戏画面比例不匹配")
        return w, h

    def bgr(self):
        size = self.validate()
        # A drag can change the client rect while PrintWindow paints. Discard
        # torn frames, but keep the same validated HWND and SDK coordinates.
        for attempt in range(12):
            if attempt:
                time.sleep(0.02)
                size = self.validate()
            try:
                pixels = self._paint(*size)
            except WindowPaintError:
                # Losing the render child during a failed paint is terminal.
                self.validate()
                raise
            if self.validate() == size:
                frame = cv2.cvtColor(pixels, cv2.COLOR_BGRA2BGR)
                return frame if size == self.sdk_size else cv2.resize(frame, self.sdk_size)
        raise ValueError("MuMu 截图期间窗口尺寸持续变化")

    def _paint(self, w, h):
        user, gdi = self.user, self.gdi
        dc = user.GetDC(self.render)
        if not dc:
            raise WindowPaintError("无法读取 MuMu 渲染窗口")
        memory = bitmap = None
        try:
            memory = gdi.CreateCompatibleDC(dc)
            bitmap = gdi.CreateCompatibleBitmap(dc, w, h)
            previous = gdi.SelectObject(memory, bitmap) if memory and bitmap else None
            if not previous:
                raise WindowPaintError("无法创建 MuMu 窗口截图缓冲区")
            try:
                if not user.PrintWindow(self.render, memory, 2):  # PW_RENDERFULLCONTENT
                    raise WindowPaintError("MuMu 窗口截图失败")
            finally:
                gdi.SelectObject(memory, previous)
            pixels = np.empty((h, w, 4), dtype=np.uint8)
            header = _BitmapHeader(ct.sizeof(_BitmapHeader), w, -h, 1, 32)  # top-down BGRA
            if gdi.GetDIBits(memory, bitmap, 0, h, pixels.ctypes.data, ct.byref(header), 0) != h:
                raise WindowPaintError("MuMu 窗口截图不完整")
        finally:
            if memory:
                gdi.DeleteDC(memory)
            if bitmap:
                gdi.DeleteObject(bitmap)
            user.ReleaseDC(self.render, dc)
        return pixels

"""MuMu native renderer. Only the owning thread may use a Session."""
import ctypes as ct
import os
import sys

import cv2
import numpy as np


def isolate_native_output():
    # The renderer writes diagnostics to the C stdout handle. Reserve a
    # duplicate for Python's JSON lines before loading the DLL in the REPL.
    if sys.platform == "win32" and sys.stdout is sys.__stdout__ and sys.stdout.fileno() == 1:
        sys.stdout.flush()
        protocol = os.fdopen(os.dup(1), "w", encoding="utf-8", buffering=1)
        os.dup2(2, 1)
        sys.stdout = protocol


def sdk_path(install, version):
    folders = [install / "nx_main" / "sdk", install / "shell" / "sdk"]
    if version and all(part.isdecimal() for part in version.split(".")):
        folders.insert(0, install / "nx_device" / version / "shell" / "sdk")
    for folder in folders:
        for directory in (folder, folder / "external_renderer_ipc"):
            path = directory / "external_renderer_ipc.dll"
            if path.is_file():
                return path
    raise RuntimeError("external_renderer_ipc.dll not found for this installation.")


class Session:
    def __init__(self, path, install, index):
        # cdecl ABI. Search the DLL's own directory and trusted Windows locations.
        isolate_native_output()
        dll = ct.CDLL(str(path), winmode=0x1100)

        def bind(name, result, *args):
            function = getattr(dll, name)
            function.restype, function.argtypes = result, args
            return function

        integer = ct.c_int
        int_pointer = ct.POINTER(integer)
        self.connect = bind("nemu_connect", integer, ct.c_wchar_p, integer)
        self.disconnect = bind("nemu_disconnect", None, integer)
        self.get_display = bind("nemu_get_display_id", integer, integer, ct.c_char_p, integer)
        self.capture = bind(
            "nemu_capture_display", integer, integer, ct.c_uint, integer,
            int_pointer, int_pointer, ct.POINTER(ct.c_ubyte),
        )
        self.bind = bind
        self.install = install
        self.index = index

    def __enter__(self):
        self.handle = self.connect(str(self.install), self.index)
        if self.handle <= 0:
            raise RuntimeError(f"nemu_connect({self.index}) returned {self.handle}")
        return self

    def __exit__(self, *_):
        self.disconnect(self.handle)

    def resolve_display(self, package, app_index):
        display = self.get_display(self.handle, package.encode("utf-8"), app_index)
        if display < 0:
            raise RuntimeError(f"nemu_get_display_id({package}, {app_index}) returned {display}")
        return display

    def touch_functions(self, display):
        integer = ct.c_int
        down = self.bind("nemu_input_event_finger_touch_down", integer, *([integer] * 5))
        up = self.bind("nemu_input_event_finger_touch_up", integer, *([integer] * 3))
        return (
            lambda x, y: check_sdk("finger down", down(self.handle, display, 1, x, y)),
            lambda: check_sdk("finger up", up(self.handle, display, 1)),
        )


def check_sdk(operation, code):
    if code != 0:
        raise RuntimeError(f"{operation} returned {code}")


class Capture:
    def __init__(self, session, display):
        self.session = session
        self.display = display
        self.resize()

    def call(self, pixels=None, length=0):
        width, height = ct.c_int(), ct.c_int()
        code = self.session.capture(
            self.session.handle, self.display, length, ct.byref(width), ct.byref(height), pixels
        )
        return code, (width.value, height.value)

    def current_size(self):
        code, (width, height) = self.call()
        check_sdk("nemu_capture_display (size query)", code)
        if not (0 < width <= 8192 and 0 < height <= 8192):
            raise RuntimeError(f"Unexpected SDK frame size {width}x{height}")
        return width, height

    def resize(self):
        width, height = self.size = self.current_size()
        self.pixels = (ct.c_ubyte * (width * height * 4))()

    def read(self):
        for attempt in range(2):
            code, size = self.call(self.pixels, len(self.pixels))
            if code == 0 and size == self.size:
                return
            if attempt == 0:
                previous = self.size
                self.resize()
                if self.size != previous:
                    continue
            check_sdk("nemu_capture_display (pixels)", code)
            raise RuntimeError(f"SDK frame size changed during capture: {self.size} vs {size}")

    def bgr(self):
        self.read()
        width, height = self.size
        rgba = np.ctypeslib.as_array(self.pixels).reshape(height, width, 4)
        return cv2.cvtColor(rgba[::-1], cv2.COLOR_RGBA2BGR)

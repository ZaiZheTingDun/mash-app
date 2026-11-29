"""Windows adapter for an already identified MuMu renderer."""

import ctypes
import os
from pathlib import Path
import subprocess
import sys

from .process import clean_external_env, external_process_scope, hidden_process_options

_stdout_isolated = False


def _verified_library(root: Path, sdk: Path) -> Path:
    if sys.platform != "win32":
        raise RuntimeError("MuMu renderer is only available on Windows")
    root = root.resolve(strict=True)
    sdk = sdk.resolve(strict=True)
    if sdk.name.lower() != "external_renderer_ipc.dll" or not sdk.is_relative_to(root):
        raise RuntimeError("MuMu renderer is outside the selected installation")

    system_root = os.environ.get("SystemRoot")
    if not system_root:
        raise RuntimeError("Windows system path unavailable")
    powershell = Path(system_root) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    env = clean_external_env()
    env["MASH_RENDERER_SIGNATURE_PATH"] = str(sdk)
    script = Path(__file__).with_name("mumu_authenticode.txt").read_text(encoding="utf-8")
    try:
        with external_process_scope():
            result = subprocess.run(
                [str(powershell), "-NoProfile", "-NonInteractive", "-Command", script],
                env=env, capture_output=True, text=True, encoding="utf-8", errors="replace",
                timeout=5, **hidden_process_options(),
            )
    except subprocess.TimeoutExpired as exc:
        raise RuntimeError("MuMu renderer signature check timed out") from exc
    if result.returncode != 0 or result.stdout.strip() != "verified":
        raise RuntimeError("MuMu renderer publisher could not be verified")
    return sdk


def _isolate_native_stdout() -> None:
    """Keep SDK diagnostics off the sidecar's JSON response channel."""
    global _stdout_isolated
    if _stdout_isolated:
        return
    sys.stdout.flush()
    protocol = os.fdopen(os.dup(1), "w", encoding="utf-8", newline="\n", buffering=1)
    try:
        with open(os.devnull, "wb") as sink:
            os.dup2(sink.fileno(), 1)
    except BaseException:
        protocol.close()
        raise
    sys.stdout = protocol
    _stdout_isolated = True


class Renderer:
    def __init__(self, root: str, sdk: str, instance: int, display_id: int):
        library = _verified_library(Path(root), Path(sdk))
        _isolate_native_stdout()
        # Search the verified SDK directory and Windows' default safe locations.
        api = ctypes.CDLL(str(library), winmode=0x1100)
        try:
            self._connect = api.nemu_connect
            self._disconnect = api.nemu_disconnect
            self._capture_display = api.nemu_capture_display
        except AttributeError as exc:
            raise RuntimeError("MuMu renderer SDK is missing a required export") from exc

        self._connect.argtypes = [ctypes.c_wchar_p, ctypes.c_int]
        self._connect.restype = ctypes.c_int
        self._disconnect.argtypes = [ctypes.c_int]
        self._disconnect.restype = None
        self._capture_display.argtypes = [
            ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_int), ctypes.c_void_p,
        ]
        self._capture_display.restype = ctypes.c_int
        self._display_id = display_id
        self._handle = self._connect(root, instance)
        if self._handle <= 0:
            raise RuntimeError("could not connect to the selected MuMu instance")
        try:
            self.width = self.height = 0
            size = self._capture(None)
            if size is None or min(size) <= 0:
                raise RuntimeError("invalid MuMu renderer dimensions")
            self.width, self.height = size
            self._buffer = ctypes.create_string_buffer(self.width * self.height * 4)
        except BaseException:
            self.close()
            raise

    def _capture(self, buffer) -> tuple[int, int] | None:
        width = ctypes.c_int(self.width)
        height = ctypes.c_int(self.height)
        result = self._capture_display(
            self._handle, self._display_id, 0 if buffer is None else len(buffer),
            ctypes.byref(width), ctypes.byref(height), buffer,
        )
        if result != 0:
            return None
        # Some SDK versions leave the size outputs unchanged during reads.
        return width.value or self.width, height.value or self.height

    def read(self):
        size = self._capture(self._buffer)
        if size is None:
            return None
        if size != (self.width, self.height):
            raise RuntimeError("MuMu renderer dimensions changed")
        return self._buffer

    def close(self):
        if self._handle > 0:
            self._disconnect(self._handle)
            self._handle = 0

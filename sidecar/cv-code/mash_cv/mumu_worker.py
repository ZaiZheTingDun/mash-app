"""Own the MuMu SDK handle in a disposable process."""

import json
import os
import sys
import threading

import cv2
import numpy as np

from mash_cv.black_frame import BlackFrameWarning
from mash_cv.host.mumu import Renderer, _isolate_native_stdout
from mash_cv.ocr_protocol import write_message


def _read_frame(renderer, width: int, height: int, warning: BlackFrameWarning):
    pixels = renderer.read()
    if pixels is None:
        warning.observe_classification(None)
        return None
    rgba = np.frombuffer(pixels, dtype=np.uint8).reshape((renderer.height, renderer.width, 4))
    frame = cv2.cvtColor(rgba[::-1], cv2.COLOR_RGBA2BGR)
    black = frame.mean() < 2
    warning.observe_classification(black)
    if black:
        return None
    if (width, height) != (renderer.width, renderer.height):
        frame = cv2.resize(frame, (width, height), interpolation=cv2.INTER_AREA)
    return frame


def _stream_frames(request, stop, output):
    renderer = Renderer(request["root"], request["sdk"], request["instance"], request["displayId"])
    try:
        max_size = request["maxSize"]
        scale = min(1, max_size / max(renderer.width, renderer.height)) if max_size else 1
        width = max(1, round(renderer.width * scale))
        height = max(1, round(renderer.height * scale))
        header = {"width": width, "height": height}
        warning = BlackFrameWarning()
        frame = _read_frame(renderer, width, height, warning)
        if frame is None:
            raise RuntimeError("MuMu renderer did not return a usable first frame")
        write_message(output, header, [memoryview(frame)])

        fps = request["maxFps"]
        interval = 1 / (fps if fps > 0 else 12)
        while not stop.wait(interval):
            frame = _read_frame(renderer, width, height, warning)
            write_message(output, header, [] if frame is None else [memoryview(frame)])
    finally:
        renderer.close()


def main() -> None:
    # Reserve the pipe even if SDK loading writes native diagnostics to stdout.
    _isolate_native_stdout()
    output = sys.stdout.buffer
    stop = threading.Event()
    finished = threading.Event()

    def watch_parent():
        os.read(sys.stdin.fileno(), 1)  # This pipe carries only the parent's lifetime.
        stop.set()
        if not finished.wait(1.0):
            os._exit(0)  # A stuck SDK must not leave a worker after parent exit.

    threading.Thread(target=watch_parent, daemon=True).start()
    try:
        request = json.loads(os.environ["MASH_CV_MUMU_REQUEST"])
        _stream_frames(request, stop, output)
    except BrokenPipeError:
        pass
    except Exception as exc:
        if not stop.is_set():
            write_message(output, {"error": str(exc)})
    finally:
        finished.set()

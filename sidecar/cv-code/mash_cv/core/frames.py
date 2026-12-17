import base64
import os
import sys
from typing import TYPE_CHECKING, Optional

import cv2
import numpy as np

from mash_cv.core.diagnostics import RecognitionDiagnostics
from mash_cv.host.io import read_image

if TYPE_CHECKING:
    from mash_cv.streaming.protocol import DeviceStream


class FrameSource:
    def __init__(self, diagnostics: RecognitionDiagnostics) -> None:
        self.recognition_diagnostics = diagnostics
        # Populated once start_stream succeeds. The stream module is imported lazily
        # inside _start_stream so commands that never touch live video don't load
        # PyAV's FFmpeg stack.
        self.stream: Optional["DeviceStream"] = None

    def load_frame(self, cmd: dict) -> tuple[Optional[np.ndarray], Optional[str]]:
        image_path = cmd.get("imagePath")
        if image_path:
            img = read_image(image_path)
            if img is None:
                return None, f"failed to read image: {image_path}"
            return img, None

        if self.stream is None:
            return None, "no frame available: stream not started and no imagePath provided"

        # First frame can take several seconds after start_stream while the
        # device-side encoder warms up, especially on emulators. Wait briefly
        # instead of failing the CV call immediately.
        frame = self.stream.wait_for_frame(timeout=float(cmd.get("waitSeconds", 5.0)))
        if frame is None:
            # Distinguish "decoder thread died" from "no frame yet" so the runner
            # can fail fast instead of silently grinding on a dead stream.
            if not self.stream.is_alive():
                return None, self.stream.stopped_error
            return None, f"no frame available yet from {self.stream.source} stream"
        return frame, None

    def start_stream(self, cmd: dict, confirm_retry=None) -> dict:

        source = cmd.get("source", "scrcpy")
        if source == "mumu":
            return self._start_native(cmd)
        if source != "scrcpy":
            return {"ok": False, "error": f"unsupported stream source: {source}"}
        jar_path = cmd.get("jarPath")
        if not jar_path:
            return {"ok": False, "error": "missing 'jarPath'"}
        if not os.path.exists(jar_path):
            return {"ok": False, "error": f"jar not found: {jar_path}"}

        adb_path = cmd.get("adbPath") or "adb"

        if self.stream is not None:
            try:
                self.stream.stop()
            except Exception as exc:  # noqa: BLE001
                print(f"[mash-cv] previous stream stop error: {exc}", file=sys.stderr)
            self.stream = None

        result = self._try_mumu_stream(cmd)
        if result is not None:
            return result

        try:
            from mash_cv.streaming.startup import start_with_retry
        except Exception as exc:  # noqa: BLE001
            return {"ok": False, "error": f"failed to import stream module: {exc}"}

        serial = cmd.get("serial") or None
        max_size = int(cmd.get("maxSize", 0))
        bit_rate = int(cmd.get("bitRate", 8_000_000))
        max_fps = int(cmd.get("maxFps", 0))
        display_id = int(cmd.get("displayId", 0))

        stream_options = dict(
            adb_path=adb_path,
            jar_path=jar_path,
            serial=serial,
            max_size=max_size,
            bit_rate=bit_rate,
            max_fps=max_fps,
            display_id=display_id,
        )
        req_id = cmd.get("id")
        retry_allowed = None
        if cmd.get("confirmRetry") is True and type(req_id) is int and confirm_retry is not None:
            retry_allowed = lambda: confirm_retry(req_id)
        self.stream, result = start_with_retry(
            stream_options,
            cmd.get("control") is True,
            float(cmd.get("warmupSeconds", 15.0)),
            cmd.get("emulatorName"),
            cmd.get("mashVersion"),
            retry_allowed,
        )
        return result

    def _try_mumu_stream(self, cmd: dict) -> dict | None:
        """Only the ADB backend can supply a verified capture binding."""
        target = cmd.get("mumuCapture")
        if not isinstance(target, dict):
            return None

        try:
            from mash_cv.streaming.mumu_capture import MuMuStream, load_config

            cfg = load_config()
            if str(cfg.get("source", "scrcpy")).lower() == "scrcpy":
                return None
            native_size = cfg.get("nativeSize") or None
            new_stream = MuMuStream(
                target=target,
                display_id=int(cmd.get("displayId", 0)),
                target_fps=float(cfg.get("targetFps", 12)),
                max_size=int(cmd.get("maxSize", 0) or 0),
                flip_vertical=bool(cfg.get("flipVertical", True)),
                source=cfg.get("source", "auto"),
                window_title=cfg.get("windowTitle") or "",
                native_size=tuple(native_size) if native_size else None,
                blank_switch_frames=int(cfg.get("blankSwitchFrames", 18) or 18),
                window_wait_ms=int(cfg.get("windowWaitMs", 12000) or 12000),
                adb_path=cmd.get("adbPath") or "",
                serial=cmd.get("serial") or "",
            )
            width, height = new_stream.start()
        except Exception as exc:  # noqa: BLE001
            print(
                f"[mash-cv] mumu capture unavailable ({exc}); falling back to scrcpy",
                file=sys.stderr,
            )
            return None

        self.stream = new_stream
        return {
            "ok": True, "width": width, "height": height,
            "displayId": new_stream.display_id, "source": new_stream.source,
        }

    def _start_native(self, cmd: dict) -> dict:
        from mash_cv.streaming.mumu import MumuStream, validate_target

        try:
            validate_target(cmd)
            if self.stream is not None:
                result = self.stop_stream()
                if not result["ok"]:
                    return result
            stream = MumuStream(cmd)
            width, height = stream.start()
            self.stream = stream
            return {"ok": True, "width": width, "height": height,
                    "displayId": stream.display_id, "control": stream.control_info()}
        except Exception as exc:
            return {"ok": False, "error": str(exc)}

    def send_touch(self, cmd: dict) -> dict:
        if self.stream is None:
            return {"ok": False, "error": "stream not started"}
        try:
            self.stream.send_touch(cmd)
        except (ValueError, RuntimeError, OSError) as exc:
            # Rejected input must not tear down the shared video/recognition process.
            # Do not replay: a socket failure may have delivered part of the gesture.
            return {"ok": False, "error": str(exc)}
        return {"ok": True}

    def stop_stream(self) -> dict:
        self.recognition_diagnostics.reset()
        if self.stream is None:
            return {"ok": True, "running": False}
        stopped, self.stream = self.stream, None
        try:
            stopped.stop()
        except Exception as exc:  # noqa: BLE001
            return {"ok": False, "running": False, "error": str(exc)}
        return {"ok": True, "running": False}

    def get_frame(self, cmd: dict) -> dict:
        if self.stream is None:
            return {"ok": False, "error": "stream not started"}
        wait = float(cmd.get("waitSeconds", 10.0))
        image_format = str(cmd.get("format", "jpeg")).lower()
        if image_format == "png":
            extension, params = ".png", []
            encoded_field = "pngB64"
        elif image_format in ("jpeg", "jpg"):
            quality = int(cmd.get("quality", 85))
            extension, params = ".jpg", [cv2.IMWRITE_JPEG_QUALITY, quality]
            encoded_field = "jpegB64"
        else:
            return {"ok": False, "error": f"unsupported frame format: {image_format}"}
        frame = self.stream.wait_for_frame(timeout=wait) if wait > 0 else self.stream.get_latest_bgr()
        if frame is None:
            if not self.stream.is_alive():
                return {
                    "ok": False,
                    "error": self.stream.stopped_error,
                }
            return {"ok": False, "error": "no frame available yet"}
        ok, encoded = cv2.imencode(extension, frame, params)
        if not ok:
            return {"ok": False, "error": "frame encoding failed"}
        return {
            "ok": True,
            encoded_field: base64.b64encode(encoded).decode("ascii"),
            "width": frame.shape[1],
            "height": frame.shape[0],
        }

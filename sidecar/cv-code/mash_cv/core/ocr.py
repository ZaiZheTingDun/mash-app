import sys
from typing import Any, Optional


class OcrService:
    def __init__(self) -> None:
        # Lazy proxy to a disposable OCR worker. RapidOCR/ONNX is never imported in
        # this long-running process; recycling the worker releases its native arenas.
        self.ocr_engine: Any = None
        # Active game server. Drives which OCR model `_get_ocr()` pins.
        # Updated by the `set_server` REPL command (sent by the Rust side after
        # `load_templates` / `load_config`). Defaults to "JP" so older Rust
        # binaries that don't issue `set_server` keep their original behaviour.
        self.current_server: str = "JP"

    def set_server(self, server: str) -> dict:
        """REPL handler for ``{"cmd":"set_server","server":"JP"|"CN"|"TW"}``.

        Normalizes the value, drops the cached OCR engine so the next
        ``find_supports`` rebuilds against the matching rec model, and
        returns the resolved server in the response so the Rust side can log
        what stuck. Unknown values are coerced to ``"JP"`` rather than
        erroring — keeping the sidecar boot-resilient against a future Rust
        binary sending a server token this build doesn't know about.
        """
        requested = (server or "").strip().upper()
        resolved = requested if requested in ("JP", "CN", "TW") else "JP"
        changed = resolved != self.current_server
        self.current_server = resolved
        if changed:
            close = getattr(self.ocr_engine, "close", None)
            if callable(close):
                close("server-changed")
            self.ocr_engine = None
        print(
            f"[mash-cv] set_server -> {resolved} (requested={requested!r}, "
            f"ocr_reset={changed})",
            file=sys.stderr,
        )
        return {"ok": True, "server": resolved, "ocrReset": changed}

    def release_ocr(self, reason: str = "released") -> dict:
        """Stop the disposable OCR worker while keeping stream/template state."""
        worker = self.ocr_engine
        self.ocr_engine = None
        close = getattr(worker, "close", None)
        if callable(close):
            close(reason)
            return {"ok": True, "released": True}
        return {"ok": True, "released": False}

    def get_ocr(self) -> Optional[Any]:
        """Return a lazy RapidOCR-compatible proxy backed by a child process."""
        if self.ocr_engine is not None:
            return self.ocr_engine
        from mash_cv.ocr_client import OcrWorkerClient

        self.ocr_engine = OcrWorkerClient(self.current_server)
        return self.ocr_engine

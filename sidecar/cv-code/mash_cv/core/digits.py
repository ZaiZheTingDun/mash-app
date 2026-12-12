from mash_cv.digit_classifier import get_digit_classifier
from mash_cv.sequence_classifier import get_sequence_classifier


DIGIT_RECOGNITION_MODES = frozenset(("disabled", "enabled", "shadow"))


class DigitSettings:
    def __init__(self) -> None:
        self.digit_recognition_mode = "disabled"
        self.sequence_recognition_mode = "disabled"

    def set_digit_recognition_mode(self, mode: str) -> dict:
        normalized = str(mode).strip().lower()
        if normalized not in DIGIT_RECOGNITION_MODES:
            return {"ok": False, "error": f"unsupported digit recognition mode: {mode}"}
        if normalized != "disabled":
            try:
                get_digit_classifier()
            except Exception as exc:  # noqa: BLE001
                return {"ok": False, "error": f"failed to load digit classifier: {exc}"}
        self.digit_recognition_mode = normalized
        return {"ok": True, "mode": normalized}

    def set_sequence_recognition_mode(self, mode: str) -> dict:
        normalized = str(mode).strip().lower()
        if normalized not in DIGIT_RECOGNITION_MODES:
            return {"ok": False, "error": f"unsupported sequence recognition mode: {mode}"}
        if normalized != "disabled":
            try:
                get_sequence_classifier()
            except Exception as exc:  # noqa: BLE001
                return {"ok": False, "error": f"failed to load sequence classifier: {exc}"}
        self.sequence_recognition_mode = normalized
        return {"ok": True, "mode": normalized}


def _digit_template_key(digit: int, prefix: str, suffix: str) -> str:
    return f"{prefix}{digit}{suffix}"

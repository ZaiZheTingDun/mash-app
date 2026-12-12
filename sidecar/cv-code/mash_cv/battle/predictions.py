import cv2
import numpy as np

from mash_cv.digit_classifier import DigitPrediction, get_digit_classifier
from mash_cv.sequence_classifier import SequencePrediction, get_sequence_classifier


class DigitRecognitionMismatch(RuntimeError):
    """Raised when shadow inference disagrees with the legacy reader."""


# Full Battle-HUD row used by the training cropper for the current turn.
# Non-digit glyphs in this row are deliberately passed through the model and
# ignored unless they are accepted as a numeric class.
TURN_COUNT_DIGIT_REGION = {"x": 0.680, "y": 0.112, "w": 0.075, "h": 0.038}


def _battle_hud_digit_components(
    img: np.ndarray,
    region: dict,
) -> list[tuple[int, int, int, int]]:
    """Segment digit-sized bright components using the training crop rules."""

    height, width = img.shape[:2]
    rx = max(0, min(width - 1, round(float(region["x"]) * width)))
    ry = max(0, min(height - 1, round(float(region["y"]) * height)))
    right = max(rx + 1, min(width, round((float(region["x"]) + float(region["w"])) * width)))
    bottom = max(ry + 1, min(height, round((float(region["y"]) + float(region["h"])) * height)))
    roi = img[ry:bottom, rx:right]
    if roi.size == 0:
        return []

    gray = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
    mask = cv2.inRange(gray, 140, 255)
    count, _labels, stats, _centroids = cv2.connectedComponentsWithStats(mask, 8)
    min_height = max(8, round(height * 0.015))
    max_height = max(min_height, round(height * 0.036))
    min_width = max(2, round(width * 0.0015))
    max_width = max(min_width, round(width * 0.017))
    min_area = max(12, round(width * height * 0.000012))

    boxes: list[tuple[int, int, int, int]] = []
    for index in range(1, count):
        x, y, component_width, component_height, area = [int(value) for value in stats[index]]
        if component_width < min_width or component_width > max_width:
            continue
        if component_height < min_height or component_height > max_height:
            continue
        if area < min_area:
            continue
        padding_x = max(2, round(component_width * 0.18))
        padding_y = max(2, round(component_height * 0.18))
        left = max(0, rx + x - padding_x)
        top = max(0, ry + y - padding_y)
        padded_right = min(width, rx + x + component_width + padding_x)
        padded_bottom = min(height, ry + y + component_height + padding_y)
        boxes.append((left, top, padded_right - left, padded_bottom - top))
    boxes.sort(key=lambda box: box[0])
    return boxes


def _predict_digit_in_region(img: np.ndarray, region: dict) -> DigitPrediction:
    height, width = img.shape[:2]
    x = max(0, min(width - 1, round(float(region["x"]) * width)))
    y = max(0, min(height - 1, round(float(region["y"]) * height)))
    right = max(x + 1, min(width, round((float(region["x"]) + float(region["w"])) * width)))
    bottom = max(y + 1, min(height, round((float(region["y"]) + float(region["h"])) * height)))
    return get_digit_classifier().predict(img[y:bottom, x:right])


def _predict_sequence_in_region(img: np.ndarray, region: dict) -> SequencePrediction:
    height, width = img.shape[:2]
    x = max(0, min(width - 1, round(float(region["x"]) * width)))
    y = max(0, min(height - 1, round(float(region["y"]) * height)))
    right = max(x + 1, min(width, round((float(region["x"]) + float(region["w"])) * width)))
    bottom = max(y + 1, min(height, round((float(region["y"]) + float(region["h"])) * height)))
    return get_sequence_classifier().predict(img[y:bottom, x:right])


def _model_digit_label(prediction: DigitPrediction) -> str:
    return str(prediction.digit) if prediction.digit is not None else "未识别"


def _read_turn_count_model_label(img: np.ndarray) -> str:
    digits: list[str] = []
    for x, y, width, height in _battle_hud_digit_components(
        img,
        TURN_COUNT_DIGIT_REGION,
    ):
        prediction = get_digit_classifier().predict(img[y : y + height, x : x + width])
        if prediction.digit is not None:
            digits.append(str(prediction.digit))
    return "".join(digits) if digits else "未识别"

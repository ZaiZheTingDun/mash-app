"""CN current-level reader: actual glyph crops, independent of full-field OCR."""

import json
import subprocess
import sys

import cv2
import numpy as np
import pytest

from mash_cv.enhancement.current_level import read_current_level, split_current_level

from ..paths import CODE_DIR, DATA_DIR

DATA = DATA_DIR / "enhancement-level-cn"
SOURCE = CODE_DIR


def fixture(level):
    image = cv2.imread(str(DATA / f"current_{level}.png"))
    assert image is not None
    return image


def frame(crop, width=1920):
    image = np.zeros((1080, 1920, 3), dtype=np.uint8)
    image[670:756, 634:893] = crop
    return cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)


def recognizer(text, confidence=1.0):
    return lambda images: ([(text, confidence)], 0.0)


@pytest.mark.parametrize("level", (1, 37, 40, 80))
@pytest.mark.parametrize("width", (1920, 2560))
def test_splits_actual_current_digits_before_recognition(level, width):
    crop, diagnostics = split_current_level(frame(fixture(level), width))
    assert diagnostics["failReason"] is None
    assert diagnostics["digitCount"] == len(str(level))
    bounds = diagnostics["currentBounds"]
    assert bounds["x"] + bounds["w"] < diagnostics["slash"]["x"]
    assert crop is not None
    assert crop.shape[1] == bounds["w"] + 20
    assert np.all(crop[:10] == 255)


@pytest.mark.parametrize("level", (1, 37, 40, 80))
@pytest.mark.parametrize("scale", (0.6, 0.45))
def test_reads_levels_behind_a_dimming_overlay(level, scale):
    """A modal dialog dims the whole field; the ghosted level must still read."""
    dimmed = np.clip(fixture(level).astype(np.float32) * scale, 0, 255).astype(np.uint8)
    result = read_current_level(frame(dimmed), recognizer(str(level)))
    assert result["found"] is True, result
    assert result["current"] == level
    assert result["diagnostics"]["whiteCutoff"] < 235


@pytest.mark.parametrize("level,cap", ((1, 40), (37, 40), (40, 40), (80, 80)))
def test_reads_the_level_cap_right_of_the_slash(level, cap):
    """The cap decides whether a grail/ascension is needed, so it is read too."""
    calls = []

    def sequence_recognizer(images):
        calls.append(len(images))
        text = str(level) if len(calls) == 1 else str(cap)
        return ([(text, 1.0)], 0.0)

    result = read_current_level(frame(fixture(level)), sequence_recognizer)
    assert result["found"] is True
    assert result["current"] == level
    assert result["max"] == cap


def test_cap_stays_unknown_when_its_read_is_rejected():
    """A failed cap read must not invalidate the current level."""
    calls = []

    def sequence_recognizer(images):
        calls.append(1)
        text = "37" if len(calls) == 1 else ""
        return ([(text, 1.0)], 0.0)

    result = read_current_level(frame(fixture(37)), sequence_recognizer)
    assert result["found"] is True
    assert result["current"] == 37
    assert result["max"] is None


def test_undimmed_field_keeps_the_absolute_white_cutoff():
    _, diagnostics = split_current_level(frame(fixture(37)))
    assert diagnostics["whiteCutoff"] == 235


def test_dark_flat_frame_is_rejected_as_low_contrast():
    def unexpected(images):
        pytest.fail("A flat dark field must be rejected before OCR")

    image = np.full((86, 259, 3), 20, dtype=np.uint8)
    result = read_current_level(frame(image), unexpected)
    assert result["found"] is False
    assert result["failReason"] == "low_contrast"


def test_excludes_maximum_even_if_its_text_changes():
    image = fixture(37)
    original, _ = split_current_level(frame(image))
    image[:, 145:] = 0
    changed, diagnostics = split_current_level(frame(image))
    assert diagnostics["digitCount"] == 2
    np.testing.assert_array_equal(original, changed)


@pytest.mark.parametrize("kind", ("blank", "missing_slash", "missing_current", "duplicate_slash", "clipped"))
def test_ambiguous_or_incomplete_field_never_reaches_ocr(kind):
    image = fixture(37)
    if kind == "blank":
        image[:] = 0
    elif kind == "missing_slash":
        image[:, 120:141] = 0
    elif kind == "missing_current":
        image[:, :120] = 0
    elif kind == "duplicate_slash":
        image[26:68, 220:232] = image[26:68, 124:136]
    elif kind == "clipped":
        image = np.roll(image, 50, axis=0)
        image[:50] = 0

    def unexpected(images):
        pytest.fail("Invalid geometry must be rejected before OCR")

    result = read_current_level(frame(image), unexpected)
    assert result["found"] is False
    assert result["current"] is None
    assert result["failReason"]


@pytest.mark.parametrize(
    "text,confidence",
    (
        ("371", 1.0),
        ("3/7", 1.0),
        ("37 40", 1.0),
        ("0", 1.0),
        ("37", 0.8),
        ("37", float("nan")),
        ("", 1.0),
    ),
)
def test_rejects_non_numeric_low_confidence_or_wrong_digit_count(text, confidence):
    result = read_current_level(frame(fixture(37)), recognizer(text, confidence))
    assert result["found"] is False
    assert result["current"] is None


def test_does_not_truncate_371_to_37():
    result = read_current_level(frame(fixture(37)), recognizer("371"))
    assert result["failReason"] == "current_ocr_not_complete_digits"


def test_fullwidth_digits_are_normalized():
    assert read_current_level(frame(fixture(37)), recognizer("３７"))["current"] == 37


def composite_level(text):
    """Compose 3-digit boundary cases from the real game font, not another font."""
    sources = {
        "1": (fixture(1), (90, 24, 14, 41)),
        "3": (fixture(37), (55, 24, 27, 40)),
        "7": (fixture(37), (89, 25, 25, 41)),
        "4": (fixture(40), (57, 24, 26, 41)),
        "0": (fixture(40), (88, 24, 27, 40)),
        "8": (fixture(80), (56, 25, 26, 40)),
    }
    image = fixture(37)
    image[:, :120] = 0
    right = 115
    for digit in reversed(text):
        source, (x, y, w, h) = sources[digit]
        right -= w
        image[24:24 + h, right:right + w] = source[y:y + h, x:x + w]
        right -= 5
    return image


@pytest.mark.parametrize("text,expected", (("100", 100), ("140", 140), ("180", None)))
def test_three_digits_and_current_range(text, expected):
    result = read_current_level(frame(composite_level(text)), recognizer(text))
    assert result["current"] == expected
    assert result["found"] is (expected is not None)


@pytest.fixture(scope="module")
def real_recognizer():
    from mash_cv.core.session import CvSession

    session = CvSession()
    session.ocr_service.set_server("CN")
    try:
        yield session.ocr_service.get_ocr().text_recognizer
    finally:
        session.close()


@pytest.mark.parametrize("level", (1, 37, 40, 80, 100, 140))
@pytest.mark.parametrize("width", (1920, 2560))
def test_actual_recognition_only_model(real_recognizer, level, width):
    image = fixture(level) if level < 100 else composite_level(str(level))
    result = read_current_level(frame(image, width), real_recognizer)
    assert result["found"] is True, result
    assert result["current"] == level


def test_repl_current_level_command_with_request_id(tmp_path):
    image_path = tmp_path / "level-37.png"
    assert cv2.imwrite(str(image_path), frame(fixture(37)))
    commands = [
        {"cmd": "set_server", "server": "CN", "id": 10},
        {"cmd": "read_enhancement_current_level", "imagePath": str(image_path), "id": 11},
        {"cmd": "quit"},
    ]
    result = subprocess.run(
        [sys.executable, "-m", "mash_cv"],
        cwd=SOURCE,
        input="\n".join(json.dumps(command) for command in commands) + "\n",
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert result.returncode == 0, result.stderr
    responses = [json.loads(line) for line in result.stdout.splitlines() if line]
    response = next(item for item in responses if item.get("id") == 11)
    assert response["found"] is True, response
    assert response["current"] == 37
    assert response["max"] == 40

"""Regression coverage for CE level text missed by the OCR detector."""

from types import SimpleNamespace

import cv2
import mash_cv.enhancement.craft_essence as cv_craft_essence
import numpy as np
import pytest

from ..paths import SCREENSHOTS


@pytest.fixture(autouse=True)
def isolated_ocr(cv_session, monkeypatch):
    cv_session.ocr_service.release_ocr()
    monkeypatch.setattr(cv_session.ocr_service, "current_server", "CN")
    yield
    cv_session.ocr_service.release_ocr()


@pytest.mark.parametrize("width", (1920, 1280, 2560))
def test_main_target_recovers_current_level_missed_by_detector(cv_session, width):
    path = SCREENSHOTS / "enhancement/craft_essence/main_level_11_detection_miss.png"
    image = cv2.imread(str(path))
    assert image is not None
    if image.shape[1] != width:
        image = cv2.resize(
            image,
            (width, round(image.shape[0] * width / image.shape[1])),
            interpolation=cv2.INTER_AREA,
        )

    result = cv_craft_essence._read_craft_essence_main_target(cv_session.ocr_service, image)

    assert result["found"] is True
    assert result["level"] == 11
    assert result["levelCap"] == 50


@pytest.mark.parametrize(
    ("text", "confidence", "detected", "expected_level"),
    (
        ("11/50", 0.99, "150", 11),
        ("50/50", 0.99, "150", 50),
        ("6/50", 0.99, "150", 6),
        ("11/50", 0.79, "150", None),
        ("150", 0.99, "150", None),
        ("11/99", 0.99, "150", None),
        ("51/50", 0.99, "150", None),
        ("11/20", 0.99, "150", None),
        ("11/50", 0.99, "120 150", None),
        ("11/50", 0.99, "", 11),
    ),
)
def test_main_target_fallback_requires_confident_consistent_level(
    cv_session, monkeypatch, text, confidence, detected, expected_level
):
    monkeypatch.setattr(
        cv_craft_essence,
        "_ocr_region",
        lambda *_args, **_kwargs: {"fullText": detected, "fragments": []},
    )
    monkeypatch.setattr(
        cv_session.ocr_service,
        "get_ocr",
        lambda: SimpleNamespace(text_recognizer=lambda _images: ([(text, confidence)], 0.0)),
    )

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["found"] is (expected_level is not None)
    assert result["level"] == expected_level
    assert result["levelCap"] == (None if detected == "120 150" else 50)


@pytest.mark.parametrize(
    ("detected", "whole_label", "level", "cap"),
    (
        ("13/30", "", 13, 30),
        ("13/40", "", 13, 40),
        ("1 13/3 /30", "", None, 30),
        ("1 13/3 /30", "13/30", 13, 30),
        ("1 13/3 /30", "13/40", None, 30),
        ("1 13/4 ／40", "", None, 40),
        ("1 13/3 /30 /40", "13/30", None, None),
        ("1 13/3 /35", "", None, None),
        ("1 13/3 /300", "", None, None),
    ),
)
def test_main_target_reads_packet_caps_without_guessing_a_split_level(
    cv_session, monkeypatch, detected, whole_label, level, cap
):
    fragments = [{"text": token} for token in detected.split()]
    monkeypatch.setattr(
        cv_craft_essence,
        "_ocr_region",
        lambda *_args, **_kwargs: {"fullText": detected, "fragments": fragments},
    )
    monkeypatch.setattr(
        cv_session.ocr_service,
        "get_ocr",
        lambda: SimpleNamespace(text_recognizer=lambda _images: ([(whole_label, 0.99)], 0.0)),
    )

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["levelCap"] == cap
    assert result["level"] == level
    assert result["found"] is (level is not None)


def test_main_target_keeps_cap_evidence_if_recognition_fails(cv_session, monkeypatch):
    monkeypatch.setattr(
        cv_craft_essence,
        "_ocr_region",
        lambda *_args, **_kwargs: {"fullText": "150", "fragments": []},
    )

    def fail_recognition(_images):
        raise RuntimeError("OCR worker unavailable")

    monkeypatch.setattr(
        cv_session.ocr_service,
        "get_ocr",
        lambda: SimpleNamespace(text_recognizer=fail_recognition),
    )

    result = cv_craft_essence._read_craft_essence_main_target(
        cv_session.ocr_service, np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    assert result["found"] is False
    assert result["level"] is None
    assert result["levelCap"] == 50

import mash_cv.enhancement.levels as cv_levels
import mash_cv.enhancement.servant as cv_servant
import os
import cv2
import pytest

from mash_cv.core.templates import TemplateLoadError
from . import STREAM_TEST_SIZES
from .cv_helpers import (
    _PROD_TEMPLATES_DIR,
    _TEST_SCREENSHOTS_DIR,
    _make_bgr_image,
)

LEVEL_DIGIT_REGION = {"x": 0.345, "y": 0.626, "w": 0.12, "h": 0.075}


class TestReadLevelDigits:
    @pytest.mark.parametrize("size", [None, *STREAM_TEST_SIZES])
    def test_servant_enhancement_selected_reads_ninety_of_ninety(self, cv_session, size):
        result = cv_session.store.load_templates(_PROD_TEMPLATES_DIR)
        assert result["ok"] is True
        for digit in range(10):
            assert cv_session.store.get_template(f"digit_v2/digit_{digit}_v2") is not None

        img = cv2.imread(
            os.path.join(_TEST_SCREENSHOTS_DIR, "servant_enhancement_level_90.png")
        )
        assert img is not None, "servant_enhancement_level_90.png fixture missing"
        if size:
            img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

        result = cv_levels._read_level_digits(cv_session.store, img, LEVEL_DIGIT_REGION, debug=True)
        assert result["found"] is True, result
        assert result["current"] == 90
        assert result["max"] == 90
        assert result["text"] == "90/90"
        assert [d["value"] for d in result["diagnostics"]["digits"]] == [9, 0, 9, 0]
        for digit in result["diagnostics"]["digits"]:
            region = digit["region"]
            assert 0.345 <= region["x"] < 0.465
            assert 0.626 <= region["y"] < 0.701

    def test_missing_digit_templates_raise_loading_error(self, cv_session):
        img = _make_bgr_image(400, 200, bgr=(255, 255, 255))
        with pytest.raises(TemplateLoadError, match="digit"):
            cv_levels._read_level_digits(cv_session.store, img, LEVEL_DIGIT_REGION, debug=True)


class TestFindEnhancementServantGrid:
    def _load(self, cv_session):
        result = cv_session.store.load_templates(_PROD_TEMPLATES_DIR)
        assert result["ok"] is True
        assert "text_servant_avatar_bottom_line" in cv_session.store.templates

    @pytest.mark.parametrize("size", [None, (1280, 720), (1600, 896)])
    def test_servant_select_partial_grid_infers_reference_col_two(self, cv_session, size):
        self._load(cv_session)
        img = cv2.imread(
            os.path.join(_TEST_SCREENSHOTS_DIR, "servant_select_partial_grid.png")
        )
        assert img is not None
        if size:
            img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

        result = cv_servant._find_enhancement_servant_grid(cv_session.store, img, {"faceTemplatePaths": []})

        assert result["diagnostics"]["failReason"] == "no_face_templates"
        assert len(result["anchors"]) >= 2
        assert result["referenceAnchor"]["col"] == 2
        assert len(result["gridCells"]) >= 21
        assert [c["col"] for c in result["gridCells"][:7]] == list(range(7))

    def test_no_anchor_returns_clear_diagnostics(self, cv_session):
        self._load(cv_session)
        img = _make_bgr_image(800, 600, bgr=(32, 32, 32))

        result = cv_servant._find_enhancement_servant_grid(cv_session.store, img, {"faceTemplatePaths": []})

        assert result["found"] is False
        assert result["diagnostics"]["failReason"] == "no_anchors"
        assert result["anchors"] == []
        assert result["gridCells"] == []

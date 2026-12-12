import os
import cv2
import pytest
import mash_cv
from mash_cv.cv import TemplateLoadError
from . import STREAM_TEST_SIZES
from .cv_helpers import (
    _PROD_TEMPLATES_DIR,
    _TEST_SCREENSHOTS_DIR,
    _make_bgr_image,
)

pytestmark = pytest.mark.usefixtures("clean_cv")


LEVEL_DIGIT_REGION = {"x": 0.345, "y": 0.626, "w": 0.12, "h": 0.075}


class TestReadLevelDigits:
    @pytest.mark.parametrize("size", [None, *STREAM_TEST_SIZES])
    def test_servant_enhancement_selected_reads_ninety_of_ninety(self, size):
        result = mash_cv._load_templates(_PROD_TEMPLATES_DIR)
        assert result["ok"] is True
        for digit in range(10):
            assert mash_cv._get_template(f"digit_v2/digit_{digit}_v2") is not None

        img = cv2.imread(
            os.path.join(_TEST_SCREENSHOTS_DIR, "servant_enhancement_level_90.png")
        )
        assert img is not None, "servant_enhancement_level_90.png fixture missing"
        if size:
            img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

        result = mash_cv._read_level_digits(img, LEVEL_DIGIT_REGION, debug=True)
        assert result["found"] is True, result
        assert result["current"] == 90
        assert result["max"] == 90
        assert result["text"] == "90/90"
        assert [d["value"] for d in result["diagnostics"]["digits"]] == [9, 0, 9, 0]
        for digit in result["diagnostics"]["digits"]:
            region = digit["region"]
            assert 0.345 <= region["x"] < 0.465
            assert 0.626 <= region["y"] < 0.701

    def test_missing_digit_templates_raise_loading_error(self):
        img = _make_bgr_image(400, 200, bgr=(255, 255, 255))
        with pytest.raises(TemplateLoadError, match="digit"):
            mash_cv._read_level_digits(img, LEVEL_DIGIT_REGION, debug=True)


class TestFindEnhancementServantGrid:
    def _load(self):
        result = mash_cv._load_templates(_PROD_TEMPLATES_DIR)
        assert result["ok"] is True
        assert "text_servant_avatar_bottom_line" in mash_cv.templates

    @pytest.mark.parametrize("size", [None, (1280, 720), (1600, 896)])
    def test_servant_select_partial_grid_infers_reference_col_two(self, size):
        self._load()
        img = cv2.imread(
            os.path.join(_TEST_SCREENSHOTS_DIR, "servant_select_partial_grid.png")
        )
        assert img is not None
        if size:
            img = cv2.resize(img, size, interpolation=cv2.INTER_AREA)

        result = mash_cv._find_enhancement_servant_grid(img, {"faceTemplatePaths": []})

        assert result["diagnostics"]["failReason"] == "no_face_templates"
        assert len(result["anchors"]) >= 2
        assert result["referenceAnchor"]["col"] == 2
        assert len(result["gridCells"]) >= 21
        assert [c["col"] for c in result["gridCells"][:7]] == list(range(7))

    def test_no_anchor_returns_clear_diagnostics(self):
        self._load()
        img = _make_bgr_image(800, 600, bgr=(32, 32, 32))

        result = mash_cv._find_enhancement_servant_grid(img, {"faceTemplatePaths": []})

        assert result["found"] is False
        assert result["diagnostics"]["failReason"] == "no_anchors"
        assert result["anchors"] == []
        assert result["gridCells"] == []

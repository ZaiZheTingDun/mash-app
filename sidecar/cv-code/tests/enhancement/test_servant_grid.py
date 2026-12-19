import os

import cv2
import mash_cv.detection.elements as cv_elements
import mash_cv.enhancement.levels as cv_levels
import mash_cv.enhancement.servant as cv_servant
import numpy as np
import pytest
from mash_cv.core.templates import TemplateLoadError

from .. import STREAM_TEST_SIZES
from ..cv_helpers import _make_bgr_image
from ..paths import DATA_DIR, JP_TEMPLATES, SCREENSHOTS, SERVERS

LEVEL_DIGIT_REGION = {"x": 0.345, "y": 0.626, "w": 0.12, "h": 0.075}


class TestReadLevelDigits:
    @pytest.mark.parametrize("size", [None, *STREAM_TEST_SIZES])
    def test_servant_enhancement_selected_reads_ninety_of_ninety(self, cv_session, size):
        result = cv_session.store.load_templates(JP_TEMPLATES)
        assert result["ok"] is True
        for digit in range(10):
            assert cv_session.store.get_template(f"digit_v2/digit_{digit}_v2") is not None

        img = cv2.imread(os.path.join(SCREENSHOTS, "enhancement/servant/level_90.png"))
        assert img is not None, "enhancement/servant/level_90.png fixture missing"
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
        result = cv_session.store.load_templates(JP_TEMPLATES)
        assert result["ok"] is True
        assert "text_servant_avatar_bottom_line" in cv_session.store.templates

    @pytest.mark.parametrize("size", [None, (1280, 720), (1600, 896)])
    def test_servant_select_partial_grid_infers_reference_col_two(self, cv_session, size):
        self._load(cv_session)
        img = cv2.imread(os.path.join(SCREENSHOTS, "enhancement/servant/select_partial_grid.png"))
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

    def test_grid_reports_per_cell_timings_when_requested(self, cv_session):
        self._load(cv_session)
        img = cv2.imread(str(SCREENSHOTS / "enhancement/servant/select_partial_grid.png"))
        assert img is not None
        face = str(
            DATA_DIR / "templates" / "enhancement-cn" / "face_servant_366_1.png"
        )

        result = cv_servant._find_enhancement_servant_grid(
            cv_session.store,
            img,
            {
                "faceTemplatePaths": [face],
                "templateCrop": {"x": 0.195, "y": 0.265, "w": 0.805, "h": 0.438},
                "faceThreshold": 0.85,
                "timings": True,
            },
        )

        assert result["anchors"] and result["gridCells"]
        timings = result["diagnostics"]["timings"]
        assert timings["gridMs"] >= 0
        assert timings["matchMs"] >= 0
        assert timings["totalMs"] >= 0
        grid_matches = [m for m in result["matches"] if m.get("row") is not None]
        assert grid_matches
        assert all(isinstance(m.get("elapsedMs"), float) for m in grid_matches)


class TestCnServantListFallback:
    def _command(self, width, stage=1, **extra):
        command = {
            "region": {"x": 0.05, "y": 0.18, "w": 0.78, "h": 0.76},
            "templateSize": {"w": round(width * 223 / 2560), "h": round(width * 223 / 2560)},
            "templateCrop": {"x": 0.195, "y": 0.265, "w": 0.805, "h": 0.438},
            "faceThreshold": 0.60,
            "faceTemplatePaths": [
                str(
                    DATA_DIR
                    / "templates"
                    / "enhancement-cn"
                    / f"face_servant_366_{stage}.png"
                )
            ],
        }
        command.update(extra)
        return command

    def _image(self, cv_session, width):
        assert cv_session.store.load_templates(str(SERVERS / "cn/templates"))["ok"] is True
        cv_session.ocr_service.set_server("CN")
        image = cv2.imread(str(SCREENSHOTS / "enhancement/servant/cn_partial.png"))
        assert image is not None
        return cv2.resize(image, (width, width * 9 // 16))

    def _grid(self, cv_session, image, command):
        return cv_servant._find_enhancement_servant_grid(
            cv_session.store, image, command, server="CN"
        )

    @pytest.mark.parametrize("width", (1920, 2560))
    def test_real_cn_partial_last_row_is_searched_after_grid_miss(self, cv_session, width):
        image = self._image(cv_session, width)
        result = self._grid(cv_session, image, self._command(width))

        assert result["found"] is True, result["diagnostics"]
        assert result["anchors"]  # Existing anchors still omit the partial last row.
        assert result["diagnostics"]["matchMethod"] == "direct"
        assert result["diagnostics"]["directSearchThreshold"] == 0.85
        assert result["diagnostics"]["failReason"] is None
        assert result["score"] > 0.95
        assert result["x"] == pytest.approx(0.632, abs=0.003)
        assert result["y"] == pytest.approx(0.859, abs=0.003)
        assert result["best"]["row"] is None

    @pytest.mark.parametrize("width", (1920, 2560))
    def test_visible_portrait_matches_without_any_bottom_bar_anchors(self, cv_session, width):
        image = self._image(cv_session, width)
        sparse = np.zeros_like(image)
        # Preserve the real target portrait, with no card-bottom bars anywhere.
        x0, x1 = round(width * 0.595), round(width * 0.669)
        y0, y1 = round(image.shape[0] * 0.823), round(image.shape[0] * 0.895)
        sparse[y0:y1, x0:x1] = image[y0:y1, x0:x1]
        result = self._grid(cv_session, sparse, self._command(width))

        assert result["anchors"] == []
        assert result["gridCells"] == []
        assert result["found"] is True
        assert result["diagnostics"]["gridFailReason"] == "no_anchors"
        assert result["diagnostics"]["failReason"] is None
        assert result["score"] > 0.95

    def test_scale_button_icon_identifies_the_seven_column_layout(self, cv_session):
        # The bottom-left density button shows a 4×4 icon only for the
        # 7-column list the face templates are calibrated for. A 6-column list
        # shows a 2×2 icon, so the probe must miss and the runner clicks it.
        assert cv_session.store.load_templates(str(SERVERS / "cn/templates"))["ok"] is True
        cv_session.ocr_service.set_server("CN")
        command = {
            "templateKey": "enhancement_ce/button_scale_level_3",
            "templateReferenceWidth": 2560,
            "region": {"x": 0.0, "y": 0.89, "w": 0.061, "h": 0.104},
            "threshold": 0.80,
        }
        seven_columns = cv2.imread(
            str(SCREENSHOTS / "enhancement/servant/cn_partial.png")
        )
        six_columns = cv2.imread(
            str(SCREENSHOTS / "enhancement/servant/cn_six_columns.jpg")
        )
        assert seven_columns is not None and six_columns is not None

        assert (
            cv_elements._probe_template(cv_session.store, seven_columns, command)["found"]
            is True
        )
        assert (
            cv_elements._probe_template(cv_session.store, six_columns, command)["found"]
            is False
        )

    def test_no_target_and_explicit_different_portrait_do_not_match(self, cv_session):
        image = self._image(cv_session, 1920)
        wrong = self._grid(cv_session, image, self._command(1920, stage=3))
        assert wrong["found"] is False
        assert wrong["diagnostics"]["directSearchAttempted"] is True
        assert wrong["score"] < 0.85

        empty = self._grid(cv_session, np.zeros_like(image), self._command(1920))
        assert empty["found"] is False
        assert empty["diagnostics"]["failReason"] == "no_anchors"

    def test_skip_grid_goes_straight_to_the_direct_portrait_search(self, cv_session):
        image = self._image(cv_session, 1920)
        command = self._command(1920, skipGrid=True)

        result = self._grid(cv_session, image, command)

        assert result["diagnostics"]["gridSkipped"] is True
        assert result["diagnostics"]["gridFailReason"] == "skipped"
        assert result["anchors"] == []
        assert result["gridCells"] == []
        assert result["diagnostics"]["matchMethod"] == "direct"
        assert result["found"] is True, result["diagnostics"]
        assert result["score"] > 0.95
        assert result["x"] == pytest.approx(0.632, abs=0.003)
        assert result["y"] == pytest.approx(0.859, abs=0.003)

    def test_pyramid_search_keeps_the_full_resolution_decision(self, cv_session):
        image = self._image(cv_session, 1920)
        fast = self._grid(
            cv_session, image, self._command(1920, skipGrid=True, timings=True)
        )
        full = self._grid(
            cv_session,
            image,
            self._command(1920, skipGrid=True, disablePyramid=True, timings=True),
        )

        assert fast["found"] == full["found"]
        assert fast["score"] == pytest.approx(full["score"], abs=1e-6)
        assert fast["x"] == pytest.approx(full["x"], abs=1e-9)
        assert fast["y"] == pytest.approx(full["y"], abs=1e-9)
        assert (
            full["diagnostics"]["timings"]["directSearchMs"]
            > fast["diagnostics"]["timings"]["directSearchMs"]
        )

    def test_direct_search_respects_list_region_and_requested_threshold(self, cv_session):
        image = self._image(cv_session, 1920)
        outside = self._command(
            1920, region={"x": 0.05, "y": 0.18, "w": 0.78, "h": 0.60}
        )
        assert self._grid(cv_session, image, outside)["found"] is False
        strict = self._grid(cv_session, image, self._command(1920, faceThreshold=0.999))
        assert strict["found"] is False
        assert strict["diagnostics"]["directSearchThreshold"] == 0.999

    @pytest.mark.parametrize("width, expected", ((1920, 167), (2560, 223)))
    def test_template_size_defaults_to_frame_scale(self, cv_session, width, expected):
        image = self._image(cv_session, width)
        command = self._command(width)
        command.pop("templateSize")

        result = self._grid(cv_session, image, command)

        assert result["templateSize"] == {"w": expected, "h": expected}
        assert result["found"] is True, result["diagnostics"]

    def test_direct_search_threshold_can_be_lowered_for_tuning(self, cv_session):
        image = self._image(cv_session, 1920)

        strict = self._command(1920, faceThreshold=0.999)
        assert self._grid(cv_session, image, strict)["found"] is False

        tuned = self._command(1920, faceThreshold=0.999, directSearchThreshold=0.60)
        result = self._grid(cv_session, image, tuned)

        assert result["found"] is True, result["diagnostics"]
        assert result["diagnostics"]["directSearchThreshold"] == 0.60
        assert result["diagnostics"]["matchMethod"] == "direct"

    def test_direct_search_preserves_two_exp_mask(self, cv_session):
        image = self._image(cv_session, 1920)
        # Cover the badge rectangle inside the real portrait crop.
        image[909:946, 1153:1274] = (0, 0, 255)
        command = self._command(
            1920, maskRegion={"x": 0.05, "y": 0.25, "w": 0.90, "h": 0.50}
        )
        result = self._grid(cv_session, image, command)
        assert result["found"] is True
        assert result["diagnostics"]["matchMethod"] == "direct"
        assert result["x"] == pytest.approx(0.632, abs=0.003)
        assert result["y"] == pytest.approx(0.859, abs=0.003)
        assert result["score"] > 0.90

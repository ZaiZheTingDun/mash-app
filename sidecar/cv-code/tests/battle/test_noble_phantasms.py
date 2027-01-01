import os

import cv2
import pytest

import mash_cv.battle.gauge as cv_gauge
import mash_cv.battle.noble_phantasms as cv_noble_phantasms
import mash_cv.battle.predictions as cv_predictions
import mash_cv.core.geometry as cv_geometry
import mash_cv.digits.regions as cv_digit_regions

from ..cv_helpers import _make_bgr_image
from ..paths import CN_TEMPLATES, JP_TEMPLATES, SCREENSHOTS


class TestFindNoblePhantasms:
    """Exercise the NP readiness detector.

    The live detector uses the bright cap near the bottom NP gauge. Digit
    counts and upper-card texture scores are returned for debugging but do
    not participate in the current ready flag.
    """

    def test_shadow_mode_reports_np_hundreds_disagreement(self, cv_session, monkeypatch):

        from mash_cv.digits.classifier import DigitPrediction

        monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "shadow")
        monkeypatch.setattr(
            cv_gauge,
            "_np_gauge_hundreds_slot_visible_legacy",
            lambda _store, _img, _region: True,
        )
        monkeypatch.setattr(
            cv_gauge,
            "_np_gauge_hundreds_slot_visible_model",
            lambda _img, _region: (
                False,
                DigitPrediction("invalid", 0.8, 0.6, False),
            ),
        )
        monkeypatch.setattr(
            cv_predictions,
            "_predict_digit_in_region",
            lambda _img, _region: DigitPrediction("invalid", 0.8, 0.6, False),
        )
        monkeypatch.setattr(
            cv_noble_phantasms,
            "_read_turn_count_model_label",
            lambda _img: "4",
        )

        result = cv_noble_phantasms._find_noble_phantasms(
            cv_session.digits,
            cv_session.store,
            _make_bgr_image(1920, 1080),
            list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS),
        )

        assert result["slots"] == []
        assert "图像识别影子模式不一致" in result["error"]
        assert "影子模式数字验证：回合=4" in result["error"]
        assert "宝具1[百=未识别 十=未识别 个=未识别]" in result["error"]

    def test_shadow_mode_returns_all_three_np_model_digits(self, cv_session, monkeypatch):

        from mash_cv.digits.classifier import DigitPrediction

        monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "shadow")
        monkeypatch.setattr(
            cv_gauge,
            "_np_gauge_hundreds_slot_visible_legacy",
            lambda _store, _img, _region: True,
        )
        predictions = iter(
            [
                DigitPrediction("1", 0.99, 0.90, True),
                DigitPrediction("2", 0.98, 0.88, True),
                DigitPrediction("3", 0.97, 0.86, True),
            ]
        )
        monkeypatch.setattr(
            cv_gauge,
            "_np_gauge_hundreds_slot_visible_model",
            lambda _img, _region: (True, next(predictions)),
        )
        remaining_predictions = iter(
            [
                DigitPrediction("0", 0.99, 0.90, True),
                DigitPrediction("0", 0.99, 0.90, True),
                DigitPrediction("6", 0.99, 0.90, True),
                DigitPrediction("0", 0.99, 0.90, True),
                DigitPrediction("9", 0.99, 0.90, True),
                DigitPrediction("0", 0.99, 0.90, True),
            ]
        )
        monkeypatch.setattr(
            cv_predictions,
            "_predict_digit_in_region",
            lambda _img, _region: next(remaining_predictions),
        )
        monkeypatch.setattr(
            cv_noble_phantasms,
            "_read_turn_count_model_label",
            lambda _img: "4",
        )

        result = cv_noble_phantasms._find_noble_phantasms(
            cv_session.digits,
            cv_session.store,
            _make_bgr_image(1920, 1080),
            list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS),
        )

        assert [slot["gaugeDigitModelLabels"] for slot in result["slots"]] == [
            ["1", "0", "0"],
            ["2", "6", "0"],
            ["3", "9", "0"],
        ]
        assert {slot["turnCountModelLabel"] for slot in result["slots"]} == {"4"}

    def test_debug_request_reads_all_model_digits_while_runtime_mode_is_disabled(
        self, cv_session, monkeypatch
    ):

        from mash_cv.digits.classifier import DigitPrediction

        monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "disabled")
        monkeypatch.setattr(
            cv_gauge,
            "_np_gauge_hundreds_slot_visible_legacy",
            lambda _store, _img, _region: False,
        )
        labels = iter(("1", "0", "0", "2", "6", "0", "3", "9", "0"))
        monkeypatch.setattr(
            cv_predictions,
            "_predict_digit_in_region",
            lambda _img, _region: DigitPrediction(next(labels), 0.99, 0.90, True),
        )
        monkeypatch.setattr(
            cv_noble_phantasms,
            "_read_turn_count_model_label",
            lambda _img: "4",
        )

        result = cv_noble_phantasms._find_noble_phantasms(
            cv_session.digits,
            cv_session.store,
            _make_bgr_image(1920, 1080),
            list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS),
            include_digit_model_debug=True,
        )

        assert [slot["gaugeDigitModelLabels"] for slot in result["slots"]] == [
            ["1", "0", "0"],
            ["2", "6", "0"],
            ["3", "9", "0"],
        ]
        assert {slot["turnCountModelLabel"] for slot in result["slots"]} == {"4"}
        assert [slot["gaugeHundredsVisible"] for slot in result["slots"]] == [
            False,
            False,
            False,
        ]

    def test_model_mode_keeps_low_confidence_hundreds_unknown(self, cv_session, monkeypatch):

        from mash_cv.digits.classifier import DigitPrediction

        monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "enabled")
        monkeypatch.setattr(
            cv_predictions,
            "_predict_digit_in_region",
            lambda _img, _region: DigitPrediction("1", 0.55, 0.10, False),
        )

        visible = cv_gauge._np_gauge_hundreds_slot_visible(
            cv_session.digits,
            cv_session.store,
            _make_bgr_image(1920, 1080),
            {"x": 0.1, "y": 0.1, "w": 0.02, "h": 0.03},
        )

        assert visible is None

    def test_returns_empty_when_no_regions(self, cv_session):
        img = _make_bgr_image(2560, 1440)
        result = cv_noble_phantasms._find_noble_phantasms(cv_session.digits, cv_session.store, img, [])
        assert result["slots"] == []
        assert result["edgeThreshold"] == pytest.approx(0.0)

    def test_blank_image_marks_all_not_ready(self, cv_session):
        """A flat-colour image has a dark glow cap and is not ready."""
        img = _make_bgr_image(2560, 1440, bgr=(20, 20, 20))
        result = cv_noble_phantasms._find_noble_phantasms(
            cv_session.digits, cv_session.store, img, list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS)
        )
        assert len(result["slots"]) == 3
        for slot, s in enumerate(result["slots"]):
            assert s["slot"] == slot
            assert "cardRegion" in s
            assert s["ready"] is False
            assert s["readySource"] == "glow"
            assert s["gaugeDigitCount"] is None
            assert s["npGlowScore"] < 0.5
            assert s["edgeFrac"] == pytest.approx(0.0, abs=1e-6)
            assert s["stdBgr"] == pytest.approx(0.0, abs=1e-6)

    def test_custom_regions_passthrough(self, cv_session):
        img = _make_bgr_image(2560, 1440)
        custom = [{"x": 0.10, "y": 0.20, "w": 0.05, "h": 0.05}]
        result = cv_noble_phantasms._find_noble_phantasms(cv_session.digits, cv_session.store, img, custom)
        assert len(result["slots"]) == 1
        box = result["slots"][0]["cardRegion"]
        # Snap to integer pixel boundaries so allow a tiny tolerance.
        assert box["x"] == pytest.approx(0.10, abs=1e-3)
        assert box["y"] == pytest.approx(0.20, abs=1e-3)
        assert box["w"] == pytest.approx(0.05, abs=1e-3)
        assert box["h"] == pytest.approx(0.05, abs=1e-3)

    def test_fixed_hundreds_slot_accepts_broken_digit_body(self):

        img = _make_bgr_image(320, 160, bgr=(0, 0, 0))
        gauge = {"x": 0.20, "y": 0.35, "w": 0.30, "h": 0.30}
        hundreds = cv_geometry._child_norm_rect(
            gauge, cv_digit_regions.DEFAULT_NP_GAUGE_DIGIT_SLOT_REGIONS[0]
        )
        h, w = img.shape[:2]
        x = int(round(hundreds["x"] * w))
        y = int(round(hundreds["y"] * h))
        rw = int(round(hundreds["w"] * w))
        rh = int(round(hundreds["h"] * h))
        cv2.rectangle(
            img,
            (x + rw // 3, y + 3),
            (x + rw // 2, y + rh - 4),
            (255, 255, 255),
            -1,
        )
        cv2.rectangle(
            img,
            (x + rw // 2 + 3, y + 3),
            (x + rw - 4, y + rh - 4),
            (255, 255, 255),
            -1,
        )

        assert cv_gauge._np_gauge_digit_slot_visible(img, hundreds) is True

    def test_fixed_hundreds_slot_rejects_bottom_gauge_line(self):

        img = _make_bgr_image(320, 160, bgr=(0, 0, 0))
        gauge = {"x": 0.20, "y": 0.35, "w": 0.30, "h": 0.30}
        hundreds = cv_geometry._child_norm_rect(
            gauge, cv_digit_regions.DEFAULT_NP_GAUGE_DIGIT_SLOT_REGIONS[0]
        )
        h, w = img.shape[:2]
        x = int(round(hundreds["x"] * w))
        y = int(round(hundreds["y"] * h))
        rw = int(round(hundreds["w"] * w))
        rh = int(round(hundreds["h"] * h))
        cv2.rectangle(
            img,
            (x, y + rh - 5),
            (x + rw - 1, y + rh - 2),
            (255, 255, 255),
            -1,
        )

        assert cv_gauge._np_gauge_digit_slot_visible(img, hundreds) is False

    def test_fixed_hundreds_slot_accepts_low_contrast_valid_digit(self, cv_session, monkeypatch):

        img = _make_bgr_image(320, 160, bgr=(0, 0, 0))
        gauge = {"x": 0.20, "y": 0.35, "w": 0.30, "h": 0.30}
        hundreds = cv_geometry._child_norm_rect(
            gauge, cv_digit_regions.DEFAULT_NP_GAUGE_DIGIT_SLOT_REGIONS[0]
        )
        monkeypatch.setattr(cv_gauge, "_np_gauge_digit_slot_visible", lambda _img, _region: True)
        monkeypatch.setattr(cv_gauge, "_load_crit_digit_templates", lambda _store, _prefix, _suffix: {})
        monkeypatch.setattr(
            cv_gauge,
            "_best_crit_digit_in_region",
            lambda _img, _region, _refs, **_kwargs: (2, 0.23),
        )

        assert (
            cv_gauge._np_gauge_hundreds_slot_visible(cv_session.digits, cv_session.store, img, hundreds)
            is True
        )

    @pytest.mark.parametrize("width", (1920, 2560))
    def test_fixed_hundreds_slot_reads_200_in_dimmed_gauge(self, cv_session, width):

        screenshot = os.path.join(SCREENSHOTS, "battle/np/cn_gauge_dimmed_6_11_200.png")
        img = cv2.imread(screenshot)
        assert img is not None
        if width != img.shape[1]:
            img = cv2.resize(img, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)
        cv_session.store.load_templates(CN_TEMPLATES)

        result = cv_noble_phantasms._find_noble_phantasms(
            cv_session.digits, cv_session.store, img, list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS)
        )
        assert [slot["gaugeHundredsVisible"] for slot in result["slots"]] == [False, False, True]

    @pytest.mark.parametrize(
        ("filename", "expected_counts"),
        [
            ("battle/np/cn_gauge_50_40_70.png", [2, 2, 2]),
            ("battle/np/cn_gauge_100_obscured_90.png", [3, None, 2]),
            ("battle/np/cn_gauge_100_60_190.png", [3, 2, 3]),
            ("battle/np/cn_gauge_100_100_200.png", [3, 3, 3]),
            ("battle/np/cn_gauge_dimmed_100_100_200.png", [3, 3, 3]),
            ("battle/np/cn_gauge_120_60_90.jpg", [3, 2, 2]),
            ("battle/np/cn_gauge_120_60_90_label_occluded.jpg", [3, 3, 2]),
        ],
    )
    def test_cn_bottom_np_glow_drives_readiness(self, cv_session, filename, expected_counts):
        screenshot = os.path.join(SCREENSHOTS, filename)
        if not os.path.isfile(screenshot):
            pytest.skip(f"{filename} fixture not available")

        img = cv2.imread(screenshot)
        assert img is not None

        if os.path.isdir(CN_TEMPLATES):
            cv_session.store.load_templates(CN_TEMPLATES)

        result = cv_noble_phantasms._find_noble_phantasms(
            cv_session.digits,
            cv_session.store,
            img,
            list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS),
        )
        slots = result["slots"]
        assert len(slots) == 3

        assert [s.get("gaugeDigitCount") for s in slots] == expected_counts
        assert [s.get("gaugeHundredsVisible") for s in slots] == [
            count == 3 if count is not None else False for count in expected_counts
        ]
        for slot in slots:
            assert slot["readySource"] == "glow"
            assert slot["npGlowScore"] is not None
            assert 0.0 <= slot["npGlowScore"] <= 1.0
            assert slot["npGlowRegion"] is not None
            assert slot["npGlowReady"] is (slot["npGlowScore"] >= 0.5)
            assert slot["ready"] is slot["npGlowReady"]
            assert "cardReady" in slot
            assert 0.0 <= slot["edgeFrac"] <= 1.0
            assert slot["stdBgr"] >= 0.0


@pytest.mark.parametrize("slot,dy", [(0, -9), (1, 0), (2, 9)])
@pytest.mark.parametrize("size", [(1280, 720), (1920, 1080)])
def test_touko_title_follows_floating_card_only_in_requested_slot(cv_session, slot, dy, size):
    cv_session.store.load_templates(JP_TEMPLATES)
    img = cv2.imread(str(SCREENSHOTS / "battle/np/jp_touko_zero_np.png"))
    # The source card is in slot 3. Move it by one or two slot pitches.
    shifted = img.copy()
    shifted[:] = 0
    left = 732 + (slot - 2) * 235
    shifted[180+dy:335+dy, left:left+286] = img[180:335, 732:1018]
    frame = cv2.resize(shifted, size)
    find = cv_noble_phantasms.find_touko_np_slots
    assert find(cv_session.store, frame, [0, 1, 2]) == [slot]
    assert find(cv_session.store, frame, [i for i in range(3) if i != slot]) == []

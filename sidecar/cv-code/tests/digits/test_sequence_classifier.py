import cv2
import numpy as np
import pytest

import mash_cv.battle.gauge as cv_gauge
import mash_cv.battle.noble_phantasms as cv_noble_phantasms
import mash_cv.battle.predictions as cv_predictions
import mash_cv.battle.scene as cv_scene
import mash_cv.core.resampling as cv_resampling
import mash_cv.digits.regions as cv_digit_regions
from mash_cv.digits import settings as digit_settings
from mash_cv.digits.regions import (
    BATTLE_SEQUENCE_REGIONS,
    DEFAULT_NP_GAUGE_DIGIT_REGIONS,
)
from mash_cv.digits.sequence import (
    DEFAULT_METADATA_PATH,
    DEFAULT_MODEL_PATH,
    SequencePrediction,
    decode_sequence,
    get_sequence_classifier,
    normalize_sequence_crop,
)

from .. import STREAM_TEST_SIZES
from ..paths import DATA_DIR, SCREENSHOTS, SERVERS


@pytest.fixture
def np_templates(cv_session):
    directory = SERVERS / "cn/templates"
    cv_session.store.load_templates(str(directory))
    yield
    cv_session.store.templates.clear()
    cv_session.store.template_dirs.clear()


def test_complete_np_regions_add_a_narrow_right_margin_without_moving_digit_slots():
    regions = BATTLE_SEQUENCE_REGIONS["np_gauge"]
    assert [region["x"] for region in regions] == [0.182, 0.430, 0.677]
    assert all(region["w"] == 0.0308 for region in regions)
    assert all(region["w"] == 0.0297 for region in DEFAULT_NP_GAUGE_DIGIT_REGIONS)


def test_ctc_confidence_averages_run_peaks_and_separates_repeated_digits():
    # 00 separated by a blank, immediately followed by 1. The first 0
    # peaks in the middle, so using either endpoint gives a lower score.
    logits = np.full((7, 11), -100.0)
    for t, (digit, score) in enumerate(
        [(0, .51), (0, .95), (0, .63), (10, 1), (0, .60), (0, .76), (1, .81)]
    ):
        logits[t, digit] = np.log(score)
        if digit != 10:
            logits[t, 10] = np.log(1 - score)

    value, confidence = decode_sequence(logits, tuple("0123456789"), 10)
    assert value == "001"
    np.testing.assert_allclose(confidence, (.95 + .76 + .81) / 3)

    logits[:, 10] = 10
    assert decode_sequence(logits, tuple("0123456789"), 10) == ("", 0.0)


def test_dim_sequence_preserves_strokes_without_promoting_dark_background():
    pixels = np.array([[80, 120, 180]], dtype=np.uint8)
    crop = normalize_sequence_crop(pixels, output_size=(3, 1))
    np.testing.assert_array_equal(crop, [[0, 1, 1]])
    assert not normalize_sequence_crop(pixels[:, :2]).any()


def test_bundled_sequence_classifier_contract():
    assert DEFAULT_MODEL_PATH.is_file()
    assert DEFAULT_METADATA_PATH.is_file()
    classifier = get_sequence_classifier()
    assert classifier.input_size == (192, 32)
    assert classifier.labels == tuple(str(value) for value in range(10))
    assert classifier.blank_index == 10
    assert classifier.minimum_confidence == 0.65


def test_runtime_sequence_crop_matches_training_shape():
    image = np.zeros((30, 58, 3), dtype=np.uint8)
    image[4:26, 10:18] = 255
    normalized = normalize_sequence_crop(image)
    assert normalized.shape == (32, 192)
    assert normalized.dtype == np.float32
    assert normalized.max() == 1.0


def test_bundled_model_reads_np_sequences_at_native_and_stream_resolution():
    image = cv2.imread(str(SCREENSHOTS / "battle/np/cn_gauge_100_100_200.png"))
    assert image is not None
    for frame in (image, cv2.resize(image, (1920, 1080), interpolation=cv2.INTER_AREA)):
        readings = [
            cv_predictions._predict_sequence_in_region(frame, region)
            for region in BATTLE_SEQUENCE_REGIONS["np_gauge"]
        ]
        assert [reading.value for reading in readings] == ["100", "100", "200"]
        assert all(reading.accepted for reading in readings)


def test_bundled_model_reads_battle_progress_at_native_and_stream_resolution():
    image = cv2.imread(str(SCREENSHOTS / "battle/scene/wave_1_of_3.png"))
    assert image is not None
    for frame in (image, cv2.resize(image, (1920, 1080), interpolation=cv2.INTER_AREA)):
        reading = cv_predictions._predict_sequence_in_region(
            frame, BATTLE_SEQUENCE_REGIONS["battle_progress"][0]
        )
        assert reading.value == "13"
        assert reading.accepted


def test_bundled_model_reads_tw_battle_hud():
    image = cv2.imread(str(DATA_DIR / "tw/battle_wave_2.jpg"))
    assert image is not None
    regions = [
        BATTLE_SEQUENCE_REGIONS["battle_progress"][0],
        BATTLE_SEQUENCE_REGIONS["turn_count"][0],
        *cv_digit_regions.TW_NP_GAUGE_SEQUENCE_REGIONS,
    ]
    readings = [cv_predictions._predict_sequence_in_region(image, region) for region in regions]
    assert [reading.value for reading in readings] == ["22", "2", "0", "0", "50"]
    assert all(reading.accepted for reading in readings)


def test_sequence_mode_rejects_missing_model_without_changing_state(cv_session, monkeypatch):
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "disabled")
    monkeypatch.setattr(
        digit_settings,
        "get_sequence_classifier",
        lambda: (_ for _ in ()).throw(RuntimeError("model missing")),
    )
    result = cv_session.digits.set_sequence_recognition_mode("shadow")
    assert result["ok"] is False
    assert "model missing" in result["error"]
    assert cv_session.digits.sequence_recognition_mode == "disabled"


def test_sequence_battle_scene_shadow_stops_on_disagreement(cv_session, monkeypatch):
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "shadow")
    monkeypatch.setattr(
        cv_scene,
        "_read_battle_scene_digit",
        lambda _digits, _store, _image, _region, _debug: {
            "scene": 1,
            "total": 3,
            "diagnostics": {"anchorBox": [1, 2, 3, 4]},
        },
    )
    monkeypatch.setattr(
        cv_predictions,
        "_predict_sequence_in_region",
        lambda _image, _region: SequencePrediction("23", 0.97, True),
    )
    result = cv_scene._read_battle_scene(
        cv_session.digits, cv_session.store, np.zeros((1080, 1920, 3), dtype=np.uint8), {}
    )
    assert result["scene"] is None
    assert "现有=1/3" in result["error"]
    assert "模型=2/3" in result["error"]


def test_sequence_battle_scene_requires_anchor_before_using_model(cv_session, monkeypatch):
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "enabled")
    monkeypatch.setattr(
        cv_scene,
        "_read_battle_scene_digit",
        lambda _digits, _store, _image, _region, _debug: {
            "scene": None,
            "total": None,
            "diagnostics": {"anchorBox": None},
        },
    )
    monkeypatch.setattr(
        cv_predictions,
        "_predict_sequence_in_region",
        lambda _image, _region: (_ for _ in ()).throw(AssertionError("should not infer")),
    )
    result = cv_scene._read_battle_scene(
        cv_session.digits, cv_session.store, np.zeros((1080, 1920, 3), dtype=np.uint8), {}
    )
    assert result == {"scene": None, "total": None}


def test_sequence_np_shadow_stops_on_full_number_disagreement(cv_session, monkeypatch, np_templates):
    image = cv2.imread(str(SCREENSHOTS / "battle/np/cn_gauge_100_100_200.png"))
    assert image is not None
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "shadow")
    monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "disabled")
    monkeypatch.setattr(
        cv_predictions,
        "_predict_sequence_in_region",
        lambda _image, _region: SequencePrediction("999", 0.99, True),
    )
    result = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits,
        cv_session.store,
        image,
        list(cv_digit_regions.DEFAULT_NP_GAUGE_DIGIT_REGIONS),
        include_sequence_recognition=True,
    )
    assert result["slots"] == []
    assert "CNN-CTC 影子模式不一致" in result["error"]
    assert "宝具1=999" in result["error"]
    assert "宝具2=999" in result["error"]
    assert "宝具3=999" in result["error"]


def test_sequence_np_enabled_does_not_accept_blank_output(cv_session, monkeypatch, np_templates):
    image = cv2.imread(str(SCREENSHOTS / "battle/np/cn_gauge_100_100_200.png"))
    assert image is not None
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "enabled")
    monkeypatch.setattr(
        cv_predictions,
        "_predict_sequence_in_region",
        lambda _image, _region: SequencePrediction("", 0.0, False),
    )
    result = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits,
        cv_session.store,
        image,
        list(cv_digit_regions.DEFAULT_NP_GAUGE_DIGIT_REGIONS),
        include_sequence_recognition=True,
    )
    assert len(result["slots"]) == 3
    assert all(slot["gaugeHundredsVisible"] is None for slot in result["slots"])


def test_sequence_np_enabled_rejects_out_of_range_value(cv_session, monkeypatch, np_templates):
    image = cv2.imread(str(SCREENSHOTS / "battle/np/cn_gauge_100_100_200.png"))
    assert image is not None
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "enabled")
    monkeypatch.setattr(
        cv_predictions,
        "_predict_sequence_in_region",
        lambda _image, _region: SequencePrediction("999", 0.99, True),
    )
    result = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits,
        cv_session.store,
        image,
        list(cv_digit_regions.DEFAULT_NP_GAUGE_DIGIT_REGIONS),
        include_sequence_recognition=True,
    )
    assert all(slot["gaugeHundredsVisible"] is None for slot in result["slots"])
    assert all(slot["gaugeSequenceAccepted"] is False for slot in result["slots"])


def test_sequence_np_enabled_uses_complete_model_number(cv_session, monkeypatch, np_templates):
    image = cv2.imread(str(SCREENSHOTS / "battle/np/cn_gauge_100_100_200.png"))
    assert image is not None
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "enabled")
    result = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits,
        cv_session.store,
        image,
        list(cv_digit_regions.DEFAULT_NP_GAUGE_DIGIT_REGIONS),
        include_sequence_recognition=True,
    )
    assert [slot["gaugeSequenceValue"] for slot in result["slots"]] == ["100", "100", "200"]
    assert all(slot["gaugeHundredsVisible"] for slot in result["slots"])
    assert all(slot["gaugeDigitCount"] == 3 for slot in result["slots"])


def test_pre_attack_np_uses_sequence_with_debug_modes_disabled(cv_session, monkeypatch, np_templates):
    image = cv2.imread(str(SCREENSHOTS / "battle/np/cn_gauge_dimmed_6_11_200.png"))
    assert image is not None
    monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "disabled")
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "disabled")
    card_regions = list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS)

    baseline = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits, cv_session.store, image, card_regions
    )
    assert baseline["slots"][2]["npGlowReady"] is False

    result = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits,
        cv_session.store,
        image,
        card_regions,
        include_sequence_recognition=True,
    )
    assert [slot["gaugeSequenceValue"] for slot in result["slots"]] == ["6", "11", "200"]
    assert all(slot["gaugeSequenceAccepted"] for slot in result["slots"])
    assert [slot["gaugeHundredsVisible"] for slot in result["slots"]] == [False, False, True]


@pytest.mark.parametrize(
    "rejected_prediction",
    [SequencePrediction("12", 0.4, False), SequencePrediction("999", 0.99, True)],
)
def test_pre_attack_np_falls_back_only_for_rejected_slot(
    cv_session,
    monkeypatch,
    np_templates,
    rejected_prediction,
):
    image = cv2.imread(str(SCREENSHOTS / "battle/np/cn_gauge_100_100_200.png"))
    assert image is not None
    monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "disabled")
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "disabled")
    gauge_regions = BATTLE_SEQUENCE_REGIONS["np_gauge"]
    predictions = [
        SequencePrediction("60", 0.98, True),
        rejected_prediction,
        SequencePrediction("200", 0.98, True),
    ]
    monkeypatch.setattr(
        cv_predictions,
        "_predict_sequence_in_region",
        lambda _img, region: predictions[gauge_regions.index(region)],
    )

    result = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits,
        cv_session.store,
        image,
        list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS),
        include_sequence_recognition=True,
    )
    assert [slot["gaugeSequenceAccepted"] for slot in result["slots"]] == [True, False, True]
    assert [slot["gaugeHundredsVisible"] for slot in result["slots"]] == [False, True, True]


def test_pre_attack_np_falls_back_when_sequence_model_is_unavailable(cv_session, monkeypatch, np_templates):
    image = cv2.imread(str(SCREENSHOTS / "battle/np/cn_gauge_dimmed_6_11_200.png"))
    assert image is not None
    monkeypatch.setattr(cv_session.digits, "digit_recognition_mode", "disabled")
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "disabled")

    def missing_model():
        raise FileNotFoundError("missing sequence model")

    monkeypatch.setattr(cv_gauge, "get_sequence_classifier", missing_model)
    monkeypatch.setattr(cv_predictions, "get_sequence_classifier", missing_model)
    result = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits,
        cv_session.store,
        image,
        list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS),
        include_sequence_recognition=True,
    )
    assert [slot["gaugeSequenceValue"] for slot in result["slots"]] == [None, None, None]
    assert [slot["gaugeHundredsVisible"] for slot in result["slots"]] == [False, False, True]


def test_sequence_np_does_not_run_on_attack_card_read(cv_session, monkeypatch, np_templates):
    image = cv2.imread(str(SCREENSHOTS / "battle/np/cn_gauge_100_100_200.png"))
    assert image is not None
    monkeypatch.setattr(cv_session.digits, "sequence_recognition_mode", "shadow")
    monkeypatch.setattr(
        cv_predictions,
        "_predict_sequence_in_region",
        lambda _image, _region: (_ for _ in ()).throw(AssertionError("should not infer")),
    )
    result = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits, cv_session.store, image, list(cv_digit_regions.DEFAULT_NP_GAUGE_DIGIT_REGIONS)
    )
    assert len(result["slots"]) == 3


@pytest.mark.parametrize("size", STREAM_TEST_SIZES)
@pytest.mark.parametrize(
    ("filename", "expected"),
    [
        ("stream/jp_np_20_80_140_896.png", ["20", "80", "140"]),
        ("stream/jp_np_0_10_120_896.png", ["0", "10", "120"]),
        ("stream/jp_np_20_200_40_720.png", ["20", "200", "40"]),
        ("stream/jp_np_20_80_140_904.png", ["20", "80", "140"]),
        ("screenshots/battle/np/cn_gauge_120_60_90.jpg", ["120", "60", "90"]),
        ("screenshots/battle/np/cn_gauge_dimmed_100_100_200.png", ["100", "100", "200"]),
    ],
)
def test_np_gauge_stream_sizes(cv_session, np_templates, filename, expected, size):
    image = cv2.imread(str(DATA_DIR / filename))
    frame = cv2.resize(image, size, interpolation=cv2.INTER_AREA)
    slots = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits,
        cv_session.store,
        frame,
        list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS),
        include_sequence_recognition=True,
    )["slots"]
    assert [s["gaugeSequenceValue"] if s["gaugeSequenceAccepted"] else None for s in slots] == expected
    assert [s["gaugeHundredsVisible"] for s in slots] == [
        int(value) >= 100 for value in expected
    ]


@pytest.mark.parametrize("size", STREAM_TEST_SIZES)
def test_np_gauge_digits_align_with_full_frame_reference(size):
    image = cv2.imread(str(DATA_DIR / "stream/jp_np_20_80_140_896.png"))
    frame = cv2.resize(image, size, interpolation=cv2.INTER_AREA)
    reference = cv2.resize(frame, (1920, 1080), interpolation=cv2.INTER_CUBIC)
    for region in BATTLE_SEQUENCE_REGIONS["np_gauge"]:
        digits = cv_resampling._crop_aligned_reference_region(frame, region)
        x, y = round(region["x"] * 1920), round(region["y"] * 1080)
        right = round((region["x"] + region["w"]) * 1920)
        bottom = round((region["y"] + region["h"]) * 1080)
        assert digits.shape == reference[y:bottom, x:right].shape
        # Fractional resampling may change intensities, but not the nearest pixel.
        search = reference[y - 1 : bottom + 1, x - 1 : right + 1]
        scores = cv2.matchTemplate(search, digits, cv2.TM_SQDIFF)
        assert cv2.minMaxLoc(scores)[2] == (1, 1)


def test_native_720p_eighty_preserves_tens(cv_session, np_templates):
    image = cv2.imread(str(DATA_DIR / "stream/jp_np_20_80_40_720.png"))
    slots = cv_noble_phantasms._find_noble_phantasms(
        cv_session.digits,
        cv_session.store,
        image,
        list(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS),
        include_sequence_recognition=True,
    )["slots"]
    assert [slot["gaugeSequenceValue"] for slot in slots] == ["20", "80", "40"]
    assert all(slot["gaugeSequenceAccepted"] for slot in slots), [
        (slot["gaugeSequenceValue"], slot["gaugeSequenceConfidence"]) for slot in slots
    ]


@pytest.mark.parametrize(
    ("first", "retry", "expected"),
    [
        ("80", SequencePrediction("80", 0.66, True), True),
        ("80", SequencePrediction("80", 0.64, False), False),
        ("80", SequencePrediction("60", 0.99, True), False),
        ("80", SequencePrediction("180", 0.99, True), False),
        ("180", SequencePrediction("180", 0.99, True), False),
        ("0", SequencePrediction("0", 0.99, True), False),
    ],
)
def test_low_resolution_np_requires_confident_agreement_on_retry(monkeypatch, first, retry, expected):
    image = cv2.imread(str(DATA_DIR / "stream/jp_np_20_80_40_720.png"))
    rejected = SequencePrediction(first, 0.649, False)
    readings = iter([rejected, retry])
    monkeypatch.setattr(get_sequence_classifier(), "predict", lambda _crop: next(readings))
    result = cv_gauge._predict_np_gauge_sequence(image, BATTLE_SEQUENCE_REGIONS["np_gauge"][1])
    assert result == (retry if expected else rejected)


@pytest.mark.parametrize("size", [(1920, 1080), (1280, 720)])
def test_np_sequence_crops_follow_session_server_only_for_tw(cv_session, monkeypatch, size):
    from mash_cv.commands import battle, system

    original = cv2.imread(str(DATA_DIR / "tw/battle_wave_2.jpg"))
    assert original is not None
    frame = cv2.resize(original, size, interpolation=cv2.INTER_AREA)
    monkeypatch.setattr(cv_session.frames, "load_frame", lambda cmd: (frame, None))
    observed = []

    class Recorder:
        def predict(self, crop):
            observed.append(crop.copy())
            return SequencePrediction("100", 0.99, True)

    recorder = Recorder()
    monkeypatch.setattr(cv_predictions, "get_sequence_classifier", lambda: recorder)
    monkeypatch.setattr(cv_gauge, "get_sequence_classifier", lambda: recorder)
    reference = cv2.resize(frame, (1920, 1080), interpolation=cv2.INTER_CUBIC)
    for server in ("CN", "TW", "JP"):
        system.set_server(cv_session, {"server": server})
        observed.clear()
        result = battle.find_noble_phantasms(cv_session, {"includeSequenceRecognition": True})
        assert [s["gaugeSequenceValue"] for s in result["slots"]] == ["100"] * 3
        assert len(observed) == 3
        widths = (63, 63, 65) if server == "TW" else (60, 59, 59)
        for crop, x, width in zip(observed, (349, 826, 1300), widths):
            expected = reference[986:1016, x:x + width]
            assert crop.shape == expected.shape
            # The aligned 720p crop uses a local cubic interpolation origin.
            np.testing.assert_allclose(crop, expected, atol=1)

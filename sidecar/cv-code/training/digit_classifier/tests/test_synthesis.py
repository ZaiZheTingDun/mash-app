from dataclasses import replace
from pathlib import Path

import cv2
import numpy as np
import pytest

from digit_training.sequence import SequenceSample
from digit_training.synthesis import SequenceSynthesizer, augment_synthetic
from digit_training.train_ctc import _SequenceDataset, _TrainingSampler, load_config


def _sample(root, source, label, image):
    name = f"{source}-{label}"
    assert cv2.imwrite(str(root / f"{name}.png"), image)
    return SequenceSample(
        sample_id=name, image=f"{name}.png", label=label, source=source,
        server="tw", screenshot_type="battle", parent_id=name, slot=0,
        split="train", frame_height=1080,
    )


def test_stitched_wave_digits_match_label_and_keep_slash(tmp_path):
    image = np.zeros((43, 96, 3), dtype=np.uint8)
    image[:, 13:37] = (90, 0, 0)
    image[12:30, 18:21] = 255
    image[:, 40:56] = 255
    image[:, 60:84] = (0, 0, 90)
    image[12:30, 76:79] = 255
    sample = _sample(tmp_path, "battle_progress", "13", image)
    # None of these files should be read, even as backgrounds.
    others = [
        replace(sample, split="test", image="test.png"),
        replace(sample, split="validation", image="val.png"),
        replace(sample, server="cn", image="other.png"),
    ]
    generator = SequenceSynthesizer([sample, *others], tmp_path)
    labels = set()
    for seed in range(50):
        crop, label, source = generator.generate(seed)
        assert source == "battle_progress"
        labels.add(label)
        assert np.all(crop[20, 19 if label[0] == "1" else 30] > 230)
        assert np.all(crop[20, 30 if label[0] == "1" else 19] < 120)
        assert np.all(crop[20, 77] > 230)
        # Background above the digits must not travel with the glyph.
        np.testing.assert_array_equal(crop[:5], image[:5])
        np.testing.assert_array_equal(crop[:, 37:60], image[:, 37:60])
        np.testing.assert_array_equal(generator.generate(seed)[0], crop)
    assert labels == {"13", "33"}
    with pytest.raises(ValueError, match="training split"):
        SequenceSynthesizer(others, tmp_path)


@pytest.mark.parametrize("value", ["137", "300", "0"])
def test_np_uses_only_available_digits_and_respects_upper_bound(tmp_path, value):
    image = np.zeros((30, 60, 3), dtype=np.uint8)
    sample = _sample(tmp_path, "np_gauge", value, image)
    generator = SequenceSynthesizer([sample], tmp_path)
    for seed in range(30):
        _, label, _ = generator.generate(seed)
        assert label[-1] == value[-1]
        assert len(label) == len(value)
        assert int(label) <= 300


def test_synthetic_rows_are_added_to_training_and_resampled_each_epoch(tmp_path):
    image = np.zeros((41, 144, 3), dtype=np.uint8)
    image[:, 8:31] = 255
    samples = [_sample(tmp_path, "turn_count", str(d), image) for d in range(1, 5)]
    config = load_config(Path(__file__).parents[1] / "configs/sequence_ctc.toml")
    dataset = _SequenceDataset.create(samples, tmp_path, config, augment=True, synthetic_count=8)
    sampler = _TrainingSampler(samples, config.split_seed, synthetic_count=8)
    assert sorted(sampler) == list(range(len(dataset))) == list(range(12))
    first = [dataset[i][1].item() for i in range(4, 12)]
    assert set(first) <= {1, 2, 3, 4}
    dataset.epoch = 1
    assert [dataset[i][1].item() for i in range(4, 12)] != first


@pytest.mark.parametrize("source,width,end", [("enemy_hp", 154, 135), ("ally_hp", 135, 127)])
def test_hp_keeps_thousands_separator_and_scales_slots(tmp_path, source, width, end):
    image = np.zeros((78, 2 * width, 3), dtype=np.uint8)
    comma = slice(2 * (end - 56), 2 * (end - 52))
    image[:, comma] = 175
    image[28:50, 2 * (end - 10):2 * (end - 6)] = 255
    sample = _sample(tmp_path, source, "1234", image)
    generator = SequenceSynthesizer([replace(sample, frame_height=2160)], tmp_path)
    for seed in range(10):
        crop, label, _ = generator.generate(seed)
        assert len(label) == 4
        np.testing.assert_array_equal(crop[:, comma], image[:, comma])
        assert crop[40, 2 * (end - 8), 0] > 220


def test_hp_recombines_within_observed_range_and_keeps_leading_digit(tmp_path):
    image = np.zeros((39, 135, 3), dtype=np.uint8)
    values = ["10000", "15555", "18000"]
    samples = [_sample(tmp_path, "ally_hp", label, image) for label in values]
    generator = SequenceSynthesizer(samples, tmp_path)
    labels = {generator.generate(i)[1] for i in range(100)}
    assert labels - set(values)
    assert all(10000 <= int(value) <= 18000 for value in labels)


def test_synthetic_effects_are_seeded_and_leave_original_unchanged():
    image = np.full((39, 135, 3), 64, dtype=np.uint8)
    image[10:30, 50:55] = 230
    original = image.copy()
    result = augment_synthetic(image, 42)
    np.testing.assert_array_equal(result, augment_synthetic(image, 42))
    np.testing.assert_array_equal(image, original)
    assert result.dtype == image.dtype and result.shape == image.shape
    assert not np.array_equal(result, image)


def test_jp_and_tw_use_separate_labels_glyphs_and_enemy_count_positions(tmp_path):
    jp = np.zeros((41, 144, 3), dtype=np.uint8)
    jp[12:32, 99:105] = 255
    jp[:, 75:80] = 90
    tw = np.zeros_like(jp)
    tw[12:32, 77:83] = 255
    tw[:, 100:104] = 70
    samples = [
        replace(_sample(tmp_path, "enemy_count", "3", jp), server="jp"),
        _sample(tmp_path, "enemy_count", "2", tw),
    ]
    generator = SequenceSynthesizer(samples, tmp_path)
    labels = set()
    for seed in range(20):
        crop, label, _ = generator.generate(seed)
        labels.add(label)
        if crop[0, 76, 0] == 90:
            assert label == "3" and crop[20, 102, 0] > 230
            np.testing.assert_array_equal(crop[:, :83], jp[:, :83])
        else:
            assert label == "2" and crop[20, 80, 0] > 230
            np.testing.assert_array_equal(crop[:, 97:], tw[:, 97:])
    assert labels == {"2", "3"}


@pytest.mark.parametrize("width", [173, 184])
def test_jp_enemy_hp_matches_both_centre_crop_widths(tmp_path, width):
    image = np.zeros((39, width, 3), dtype=np.uint8)
    image[12:26, width - 32:width - 26] = 255
    image[25:32, width - 87:width - 84] = 200
    sample = _sample(tmp_path, "enemy_hp", "1234", image)
    generator = SequenceSynthesizer([replace(sample, server="jp", slot=1)], tmp_path)
    crop, label, _ = generator.generate(0)
    assert label == "1234"
    assert crop[18, width - 29, 0] > 230
    assert crop[29, width - 85, 0] == 200


@pytest.mark.parametrize("bright_width", [0, 15])
def test_jp_shifted_boss_hp_is_not_sampled_for_normal_layout(tmp_path, bright_width):
    image = np.zeros((39, 172, 3), dtype=np.uint8)
    image[12:26, 105:119] = 255
    image[:, 133:133 + bright_width] = 220
    shifted = replace(_sample(tmp_path, "enemy_hp", "00838", image), server="jp", slot=2)
    image[:, 133:] = 0
    image[12:26, 139:149] = 255
    normal = replace(_sample(tmp_path, "enemy_hp", "35353", image), server="jp", slot=2)
    generator = SequenceSynthesizer([shifted, normal], tmp_path)
    assert set(generator.banks["jp", "enemy_hp"]) == {"3", "5"}
    assert generator.generate(1)[1] == "35353"

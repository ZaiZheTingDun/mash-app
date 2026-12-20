from dataclasses import replace
from pathlib import Path

import cv2
import numpy as np

from digit_training import train_ctc
from digit_training.sequence import SequenceSample
from digit_training.train_ctc import (
    BLANK_INDEX,
    greedy_decode,
    normalize_sequence_crop,
)


def _hp():
    return SequenceSample(
        sample_id="hp", image="hp.png", label="12081", source="ally_hp", server="cn",
        screenshot_type="battle", parent_id="frame", slot=1, split="train", frame_height=720,
    )


def test_training_sampler_balances_only_ally_hp_and_preserves_epoch_size():
    hp = _hp()
    samples = [hp] * 4 + [
        replace(hp, frame_height=1440), replace(hp, slot=2), replace(hp, label="8969"),
        replace(hp, source="np_gauge"), replace(hp, source="enemy_hp"),
    ]
    sampler = train_ctc._TrainingSampler(samples, seed=7)
    # Each common example has half the probability of a singleton.
    np.testing.assert_allclose(sampler.probabilities, [0.1] * 4 + [0.2] * 3)
    first = list(sampler)
    assert first == list(train_ctc._TrainingSampler(samples, seed=7))
    for epoch in range(10):
        sampler.epoch = epoch
        order = list(sampler)
        assert len(order) == len(samples)
        assert sorted(i for i in order if i >= 7) == [7, 8]
    assert order != first
    assert sorted(train_ctc._TrainingSampler(samples[-2:], seed=7)) == [0, 1]


def test_ally_hp_mask_is_inside_content_and_only_used_for_training(tmp_path, monkeypatch):
    hp = _hp()
    config = train_ctc.load_config(Path(__file__).parents[1] / "configs/sequence_ctc.toml")
    image = np.full((32, 100, 3), 255, dtype=np.uint8)
    assert cv2.imwrite(str(tmp_path / hp.image), image)
    # Isolate the left mask from the subsequent rotation/translation.
    monkeypatch.setattr(train_ctc, "augment_sequence", lambda image, rng: image)

    def dataset(sample, augment):
        return train_ctc._SequenceDataset.create([sample], tmp_path, config, augment=augment)

    training = dataset(hp, True)
    validation = dataset(replace(hp, split="validation"), False)
    np_training = dataset(replace(hp, source="np_gauge"), True)
    expected = normalize_sequence_crop(image, output_size=(192, 32))
    widths = set()
    for epoch in range(32):
        training.epoch = validation.epoch = np_training.epoch = epoch
        actual = training[0][0][0].numpy()
        width = int(expected[0].sum() - actual[0].sum())
        widths.add(width)
        assert width == 0 or 4 <= width <= 9
        assert not actual[:, :46 + width].any()
        np.testing.assert_array_equal(actual[:, 46 + width:], expected[:, 46 + width:])
        np.testing.assert_array_equal(training[0][0][0].numpy(), actual)
        np.testing.assert_array_equal(validation[0][0][0].numpy(), expected)
        np.testing.assert_array_equal(np_training[0][0][0].numpy(), expected)
    assert 0 in widths and len(widths) > 2


def test_normalize_sequence_crop_preserves_shape_and_foreground():
    image = np.zeros((30, 58, 3), dtype=np.uint8)
    image[4:26, 10:18] = 255

    normalized = normalize_sequence_crop(image)

    assert normalized.shape == (32, 96)
    assert normalized.dtype == np.float32
    assert normalized.max() == 1.0
    assert normalized[:, :10].max() == 0.0


def test_greedy_decode_collapses_repeats_and_blanks():
    logits = np.full((7, 11), -10.0, dtype=np.float32)
    for time, index in enumerate((1, 1, BLANK_INDEX, 1, BLANK_INDEX, 0, 0)):
        logits[time, index] = 10.0

    label, confidence = greedy_decode(logits)

    assert label == "110"
    assert confidence > 0.99

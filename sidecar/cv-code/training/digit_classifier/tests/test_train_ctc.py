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

    value, confidence = greedy_decode(logits)
    assert value == "001"
    np.testing.assert_allclose(confidence, (.95 + .76 + .81) / 3)

    logits[:, 10] = 10
    assert greedy_decode(logits) == ("", 0.0)


def test_dim_sequence_preserves_strokes_without_promoting_dark_background():
    pixels = np.array([[80, 120, 180]], dtype=np.uint8)
    crop = normalize_sequence_crop(pixels, output_size=(3, 1))
    np.testing.assert_array_equal(crop, [[0, 1, 1]])
    assert not normalize_sequence_crop(pixels[:, :2]).any()


def test_greedy_decode_collapses_repeats_and_blanks():
    logits = np.full((7, 11), -10.0, dtype=np.float32)
    for time, index in enumerate((1, 1, BLANK_INDEX, 1, BLANK_INDEX, 0, 0)):
        logits[time, index] = 10.0

    label, confidence = greedy_decode(logits)

    assert label == "110"
    assert confidence > 0.99


def test_finetune_uses_real_samples_and_selects_only_from_second_phase(tmp_path, monkeypatch):
    import json
    import torch

    image = np.zeros((39, 135, 3), dtype=np.uint8)
    image[12:30, 115:120] = 255
    assert cv2.imwrite(str(tmp_path / "hp.png"), image)
    rows = [
        replace(_hp(), server="tw", label="1", frame_height=1080, slot=0,
                split=split, sample_id=split, parent_id=split)
        for split in ("train", "validation", "test")
    ]
    manifest = tmp_path / "manifest.jsonl"
    manifest.touch()
    (tmp_path / "sequence-manifest.jsonl").touch()
    config_path = Path(__file__).parents[1] / "configs/sequence_ctc.toml"
    config = replace(train_ctc.load_config(config_path), batch_size=2, epochs=1, channels=(4, 8))
    monkeypatch.setattr(train_ctc, "load_config", lambda path: config)
    monkeypatch.setattr(train_ctc, "load_verified_sequences", lambda *args, **kwargs: rows)
    monkeypatch.setattr(train_ctc, "_device", lambda torch: torch.device("cpu"))
    monkeypatch.setattr(torch.onnx, "export", lambda model, x, path, **kwargs: path.touch())
    monkeypatch.setattr(train_ctc, "_verify_onnx", lambda *args: {})
    scores = iter([1.0, 0.4, 0.7, 0.7, 0.6])
    monkeypatch.setattr(train_ctc, "_evaluate", lambda *args: {"exactSequenceAccuracy": next(scores)})
    batches = []
    collate = train_ctc._collate

    def record(batch):
        batches.append([item[2] for item in batch])
        return collate(batch)

    monkeypatch.setattr(train_ctc, "_collate", record)
    result = train_ctc.train(
        dataset_root=tmp_path, manifest_path=manifest, config_path=config_path,
        output_dir=tmp_path, synthetic_per_epoch=2, finetune_epochs=2,
    )
    metadata = json.loads(Path(result["metadata"]).read_text())
    assert sorted(batches[0] + batches[1]) == ["synthetic-1", "synthetic-2", "train"]
    assert batches[2:] == [["train"], ["train"]]
    history = metadata["history"]
    assert [row["updates"] for row in history] == [2, 3, 4]
    assert [row["phase"] for row in history] == ["train", "finetune", "finetune"]
    assert history[1]["learningRate"] == 0.2 * history[0]["learningRate"]
    assert metadata["bestEpoch"] == 3


def test_unified_schedule_keeps_real_server_quotas_and_exports_endpoint(tmp_path, monkeypatch):
    import hashlib
    import json
    import torch

    from digit_training import unified

    image = np.zeros((30, 60, 3), dtype=np.uint8)
    image[4:26, 10:18] = 255
    assert cv2.imwrite(str(tmp_path / "hp.png"), image)
    rows = [
        replace(_hp(), server=server, label="1", sample_id=server, parent_id=server)
        for server in ("cn", "jp", "tw")
    ] + [
        replace(_hp(), label="1", split=split, sample_id=split, parent_id=split)
        for split in ("validation", "test")
    ]
    manifest = tmp_path / "manifest.jsonl"
    manifest.touch()
    (tmp_path / "sequence-manifest.jsonl").touch()
    config_path = Path(__file__).parents[1] / "configs/sequence_ctc.toml"
    config = replace(train_ctc.load_config(config_path), channels=(4, 8))
    monkeypatch.setattr(train_ctc, "load_config", lambda path: config)

    def load_samples(*args, **kwargs):
        assert kwargs["split_seed"] == config.split_seed
        return rows

    monkeypatch.setattr(train_ctc, "load_verified_sequences", load_samples)
    monkeypatch.setattr(train_ctc, "_device", lambda torch: torch.device("cpu"))
    monkeypatch.setattr(unified, "INITIAL_STEPS", 1)
    monkeypatch.setattr(unified, "TOTAL_STEPS", 2)
    batches = []
    collate = train_ctc._collate

    def record(batch):
        batches.append([item[2] for item in batch])
        return collate(batch)

    monkeypatch.setattr(train_ctc, "_collate", record)
    result = train_ctc.train(
        dataset_root=tmp_path, manifest_path=manifest, config_path=config_path,
        output_dir=tmp_path, unified_seed=20260918,
    )
    assert batches[:2] == [["cn"] * 32 + ["jp"] * 16 + ["tw"] * 16] * 2
    assert batches[2:] == [["validation"], ["test"]]
    metadata = json.loads(Path(result["metadata"]).read_text())
    assert metadata["updates"] == 2
    assert metadata["experiment"]["seed"] == 20260918
    assert metadata["experiment"]["finalLearningRate"] == 0.2 * config.learning_rate
    assert metadata["decision"]["confidenceAggregation"] == "meanOfRunMaxima"
    assert metadata["onnxSha256"] == hashlib.sha256(Path(result["onnx"]).read_bytes()).hexdigest()


def test_unified_brightness_is_deterministic_and_only_used_on_training_ally_hp(tmp_path, monkeypatch):
    from digit_training import unified

    image = np.full((30, 60, 3), 140, dtype=np.uint8)
    assert cv2.imwrite(str(tmp_path / "hp.png"), image)
    config = train_ctc.load_config(Path(__file__).parents[1] / "configs/sequence_ctc.toml")
    samples = [_hp(), replace(_hp(), source="np_gauge")]
    augmented = [unified.augment_ally_hp(image, config.split_seed, i) for i in range(10)]
    assert any(not np.array_equal(item, image) for item in augmented)
    assert any(np.array_equal(item, image) for item in augmented)
    for i, item in enumerate(augmented):
        np.testing.assert_array_equal(item, unified.augment_ally_hp(image, config.split_seed, i))

    calls = []

    def record(image, seed, offset):
        calls.append((seed, offset))
        return image

    monkeypatch.setattr(unified, "augment_ally_hp", record)
    for training in (True, False):
        dataset = train_ctc._SequenceDataset.create(
            samples, tmp_path, config, augment=training, augment_hp_brightness=True,
        )
        dataset[0]
        dataset[1]
    assert calls == [(config.split_seed, 0)]


def test_unified_mode_reports_missing_server_and_conflicting_schedule(tmp_path):
    import pytest

    config_path = Path(__file__).parents[1] / "configs/sequence_ctc.toml"
    config = train_ctc.load_config(config_path)
    batches = train_ctc._unified_batches([_hp()], tmp_path, config, 20260918)
    with pytest.raises(ValueError, match="training samples for jp"):
        next(batches)
    for extra in ({"synthetic_per_epoch": 1}, {"finetune_epochs": 1}):
        with pytest.raises(ValueError, match="real-only"):
            train_ctc.train(
                dataset_root=tmp_path, manifest_path=tmp_path / "manifest.jsonl",
                config_path=config_path, output_dir=tmp_path, unified_seed=20260918, **extra,
            )

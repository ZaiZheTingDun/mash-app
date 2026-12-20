import json

import cv2
import numpy as np

from digit_training.crop import extract_dataset
from digit_training.schema import VALID_LABELS, load_manifest
from digit_training.suggest import generate_suggestions


def test_suggest_uses_bundled_classifier_on_shared_region_crops(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    raw = tmp_path / "raw" / "battle" / "cn"
    raw.mkdir(parents=True)
    assert cv2.imwrite(str(raw / "frame.png"), np.zeros((720, 1280, 3), dtype=np.uint8))
    extract_dataset(tmp_path)
    manifest = tmp_path / "manifest.jsonl"
    output = tmp_path / "suggestions.json"

    generate_suggestions(dataset_root=tmp_path, manifest_path=manifest, output_path=output)

    suggestions = json.loads(output.read_text(encoding="utf-8"))["suggestions"]
    assert suggestions
    assert set(suggestions) == {sample.sample_id for sample in load_manifest(manifest)}
    assert all(item["label"] in VALID_LABELS for item in suggestions.values())


def test_sequence_suggestions_without_digit_labels(tmp_path):
    from pathlib import Path
    from shutil import copyfile

    from digit_training.suggest_sequences import sequence_suggestions

    raw = tmp_path / "raw" / "battle" / "cn"
    raw.mkdir(parents=True)
    screenshots = Path(__file__).resolve().parents[3] / "tests/test_data/screenshots/battle"
    copyfile(screenshots / "np/cn_gauge_120_60_90.jpg", raw / "frame.jpg")
    extract_dataset(tmp_path)
    manifest = tmp_path / "sequence-manifest.jsonl"
    original = manifest.read_bytes()
    samples = [json.loads(line) for line in original.splitlines()]
    progress = next(item for item in samples if item["source"] == "battle_progress")

    suggestions = sequence_suggestions(tmp_path)

    assert suggestions[progress["id"]]["label"] == "13"
    assert 0 < suggestions[progress["id"]]["confidence"] <= 1
    assert suggestions[progress["id"]]["confident"] is True
    assert len(suggestions) > 1
    assert sequence_suggestions(tmp_path, {progress["id"]}) == {
        progress["id"]: suggestions[progress["id"]]
    }
    assert manifest.read_bytes() == original
    assert all(sample.label is None for sample in load_manifest(tmp_path / "manifest.jsonl"))


def test_sequence_suggestions_keep_low_confidence_and_skip_unusable_crops(tmp_path, monkeypatch):
    from types import SimpleNamespace

    from digit_training import suggest_sequences

    regions = tmp_path / "regions"
    regions.mkdir()
    assert cv2.imwrite(str(regions / "digit.png"), np.zeros((32, 96, 3), dtype=np.uint8))
    (regions / "broken.png").write_bytes(b"bad")
    samples = [
        {"id": "labeled", "label": "12", "image": "regions/digit.png"},
        {"id": "invalid", "label": "invalid", "image": "regions/digit.png"},
        {"id": "missing", "label": None, "image": "regions/missing.png"},
        {"id": "corrupt", "label": None, "image": "regions/broken.png"},
        {"id": "blank", "label": None, "image": "regions/digit.png"},
        {"id": "low", "label": None, "image": "regions/digit.png"},
    ]
    (tmp_path / "sequence-manifest.jsonl").write_text(
        "".join(json.dumps(item) + "\n" for item in samples), encoding="utf-8"
    )
    predictions = iter(["", "007"])

    class Classifier:
        def predict(self, image):
            return SimpleNamespace(value=next(predictions), confidence=0.4, accepted=False)

    monkeypatch.setattr(
        suggest_sequences, "load_runtime_module", lambda name: SimpleNamespace(SequenceClassifier=Classifier)
    )
    assert suggest_sequences.sequence_suggestions(tmp_path) == {
        "low": {"label": "007", "confidence": 0.4, "confident": False}
    }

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

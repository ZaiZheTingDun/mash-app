"""Return CTC suggestions for the labeler without writing any training labels."""

import json
import re
import sys
from pathlib import Path

import cv2
import numpy as np

from .suggest import load_runtime_module


def sequence_suggestions(dataset_root: Path, sample_ids: set[str] | None = None) -> dict[str, dict]:
    classifier = load_runtime_module("sequence").SequenceClassifier()
    regions = (dataset_root / "regions").resolve()
    suggestions = {}
    with (dataset_root / "sequence-manifest.jsonl").open(encoding="utf-8") as manifest:
        for line in manifest:
            if not line.strip():
                continue
            sample = json.loads(line)
            if sample["label"] is not None:
                continue
            if sample_ids is not None and sample["id"] not in sample_ids:
                continue
            path = (dataset_root / sample["image"]).resolve()
            if not path.is_relative_to(regions):
                continue
            try:
                image = cv2.imdecode(np.frombuffer(path.read_bytes(), np.uint8), cv2.IMREAD_COLOR)
                if image is None:
                    continue
                prediction = classifier.predict(image)
            except (OSError, cv2.error, ValueError) as error:
                print(f"{sample['id']}: {error}", file=sys.stderr)
                continue
            if re.fullmatch(r"[0-9]{1,12}", prediction.value):
                suggestions[sample["id"]] = {
                    "label": prediction.value,
                    "confidence": prediction.confidence,
                    "confident": prediction.accepted,
                }
    return suggestions


if __name__ == "__main__":
    print(json.dumps(sequence_suggestions(Path(sys.argv[1]), set(sys.argv[2:]) or None)))

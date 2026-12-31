"""Train and export one shared whole-number CNN-CTC recognizer."""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from dataclasses import asdict, dataclass, replace
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import random
import tomllib
from typing import Any, Sequence

import cv2
import numpy as np

from . import unified
from .schema import load_manifest
from .sequence import SequenceSample, load_verified_sequences, validate_sequence_images
from .synthesis import SequenceSynthesizer, augment_synthetic


DIGITS = tuple(str(value) for value in range(10))
BLANK_INDEX = len(DIGITS)


@dataclass(frozen=True)
class CtcTrainConfig:
    sources: tuple[str, ...]
    screenshot_type: str
    input_width: int
    input_height: int
    split_seed: int
    channels: tuple[int, ...]
    dropout: float
    batch_size: int
    epochs: int
    learning_rate: float
    weight_decay: float
    minimum_sequence_confidence: float


def load_config(path: Path) -> CtcTrainConfig:
    with path.open("rb") as handle:
        raw = tomllib.load(handle)
    return CtcTrainConfig(
        sources=tuple(str(source) for source in raw["dataset"]["sources"]),
        screenshot_type=str(raw["dataset"]["screenshot_type"]),
        input_width=int(raw["dataset"]["input_width"]),
        input_height=int(raw["dataset"]["input_height"]),
        split_seed=int(raw["dataset"]["split_seed"]),
        channels=tuple(int(value) for value in raw["model"]["channels"]),
        dropout=float(raw["model"]["dropout"]),
        batch_size=int(raw["training"]["batch_size"]),
        epochs=int(raw["training"]["epochs"]),
        learning_rate=float(raw["training"]["learning_rate"]),
        weight_decay=float(raw["training"]["weight_decay"]),
        minimum_sequence_confidence=float(
            raw["inference"]["minimum_sequence_confidence"]
        ),
    )


def _torch_modules():
    try:
        import torch
        from torch import nn
        from torch.utils.data import DataLoader, Dataset
    except ImportError as error:
        raise RuntimeError(
            "training dependencies are missing; run `poetry install` in digit_classifier"
        ) from error
    return torch, nn, DataLoader, Dataset


def normalize_sequence_crop(
    image: np.ndarray,
    *,
    output_size: tuple[int, int] = (96, 32),
    bright_threshold: int = 140,
    left_mask_fraction: float = 0.0,
    compensate_dim: bool = True,
) -> np.ndarray:
    """Threshold and letterbox a whole numeric region without segmenting glyphs."""

    if image.size == 0:
        raise ValueError("sequence crop cannot be empty")
    gray = cv2.cvtColor(image, cv2.COLOR_BGR2GRAY) if image.ndim == 3 else image
    if gray.ndim != 2:
        raise ValueError("sequence crop must be grayscale or BGR")
    # Dimmed HUD strokes can peak below 200. Preserve the fixed cutoff for
    # bright crops and never promote an entirely sub-threshold crop.
    peak = int(gray.max())
    if compensate_dim and peak >= bright_threshold:
        bright_threshold = min(bright_threshold, round(0.60 * peak))
    mask = cv2.inRange(gray, int(bright_threshold), 255)
    output_width, output_height = output_size
    scale = min(output_width / mask.shape[1], output_height / mask.shape[0])
    resized_width = max(1, round(mask.shape[1] * scale))
    resized_height = max(1, round(mask.shape[0] * scale))
    interpolation = cv2.INTER_AREA if scale < 1.0 else cv2.INTER_LINEAR
    resized = cv2.resize(
        mask, (resized_width, resized_height), interpolation=interpolation
    )
    canvas = np.zeros((output_height, output_width), dtype=np.float32)
    left = (output_width - resized_width) // 2
    top = (output_height - resized_height) // 2
    canvas[top : top + resized_height, left : left + resized_width] = (
        resized.astype(np.float32) / 255.0
    )
    if left_mask_fraction:
        # Measure the mask inside the resized crop, excluding letterbox padding.
        canvas[:, left : left + round(resized_width * left_mask_fraction)] = 0.0
    return canvas


def augment_sequence(image: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    height, width = image.shape
    scale = float(rng.uniform(0.96, 1.04))
    dx = float(rng.uniform(-3.0, 3.0))
    dy = float(rng.uniform(-1.5, 1.5))
    transform = cv2.getRotationMatrix2D((width / 2.0, height / 2.0), 0.0, scale)
    transform[0, 2] += dx
    transform[1, 2] += dy
    return cv2.warpAffine(
        image,
        transform,
        (width, height),
        flags=cv2.INTER_LINEAR,
        borderMode=cv2.BORDER_CONSTANT,
        borderValue=0.0,
    ).astype(np.float32)


def build_model(config: CtcTrainConfig):
    torch, nn, _data_loader, _dataset = _torch_modules()

    class CnnCtc(nn.Module):
        def __init__(self):
            super().__init__()
            layers: list[Any] = []
            in_channels = 1
            for index, out_channels in enumerate(config.channels):
                layers.extend(
                    (
                        nn.Conv2d(in_channels, out_channels, kernel_size=3, padding=1),
                        nn.BatchNorm2d(out_channels),
                        nn.ReLU(inplace=True),
                    )
                )
                if index < 2:
                    layers.append(nn.MaxPool2d((2, 2)))
                elif index == 2:
                    layers.append(nn.MaxPool2d((2, 1)))
                in_channels = out_channels
            self.features = nn.Sequential(*layers)
            self.dropout = nn.Dropout(config.dropout)
            self.projection = nn.Linear(in_channels, len(DIGITS) + 1)

        def forward(self, image):
            features = self.features(image).mean(dim=2)
            sequence = features.permute(0, 2, 1)
            return self.projection(self.dropout(sequence))

    return CnnCtc()


def _encode(label: str) -> list[int]:
    return [DIGITS.index(character) for character in label]


def greedy_decode(logits: np.ndarray) -> tuple[str, float]:
    """Average each non-blank CTC run's peak, keeping blank-separated repeats."""
    shifted = logits - np.max(logits, axis=1, keepdims=True)
    probabilities = np.exp(shifted)
    probabilities /= np.sum(probabilities, axis=1, keepdims=True)
    indices = np.argmax(probabilities, axis=1)
    label: list[str] = []
    confidences: list[float] = []
    previous = BLANK_INDEX
    for time_index, index_raw in enumerate(indices):
        index = int(index_raw)
        if index != BLANK_INDEX:
            score = float(probabilities[time_index, index])
            if index != previous:
                label.append(DIGITS[index])
                confidences.append(score)
            else:
                confidences[-1] = max(confidences[-1], score)
        previous = index
    confidence = float(np.mean(confidences)) if confidences else 0.0
    return "".join(label), confidence


class _TrainingSampler:
    """Keep the per-source epoch sizes, resampling only ally HP with replacement."""

    def __init__(self, samples: Sequence[SequenceSample], seed: int, synthetic_count: int = 0):
        self.seed = seed
        self.epoch = 0
        self.size = len(samples) + synthetic_count
        self.hp_indices = [i for i, sample in enumerate(samples) if sample.source == "ally_hp"]
        keys = [
            (samples[i].frame_height, samples[i].slot, samples[i].label)
            for i in self.hp_indices
        ]
        counts = Counter(keys)
        weights = np.array([counts[key] ** -0.5 for key in keys])
        self.probabilities = weights / weights.sum() if keys else None

    def __len__(self):
        return self.size

    def __iter__(self):
        rng = np.random.default_rng(self.seed + self.epoch)
        order = np.arange(self.size)
        if self.hp_indices:
            order[self.hp_indices] = rng.choice(
                self.hp_indices, size=len(self.hp_indices), replace=True, p=self.probabilities
            )
        rng.shuffle(order)
        return iter(order.tolist())


class _SequenceDataset:
    @staticmethod
    def create(
        samples: Sequence[SequenceSample],
        dataset_root: Path,
        config: CtcTrainConfig,
        *,
        augment: bool,
        synthetic_count: int = 0,
        augment_hp_brightness: bool = False,
    ):
        torch, _nn, _data_loader, Dataset = _torch_modules()
        synthesizer = SequenceSynthesizer(samples, dataset_root) if synthetic_count else None

        class SequenceDataset(Dataset):
            def __init__(self):
                self.samples = list(samples)
                self.offset_base = 0
                self.epoch = 0

            def __len__(self):
                return len(self.samples) + synthetic_count

            def __getitem__(self, index):
                offset = self.offset_base + self.epoch * len(self) + int(index)
                if synthesizer is not None and index >= len(self.samples):
                    image, label, source = synthesizer.generate(config.split_seed + offset)
                    if augment:
                        image = augment_synthetic(image, 12983 + offset)
                    sample_id = f"synthetic-{offset}"
                else:
                    sample = self.samples[index]
                    image = cv2.imread(str(dataset_root / sample.image), cv2.IMREAD_COLOR)
                    if image is None:
                        raise FileNotFoundError(dataset_root / sample.image)
                    label, source, sample_id = sample.label, sample.source, sample.sample_id
                mask_fraction = 0.0
                if augment and source == "ally_hp":
                    if augment_hp_brightness:
                        image = unified.augment_ally_hp(image, config.split_seed, offset)
                    # Keep mask draws independent of the existing geometric augmentation.
                    mask_rng = np.random.default_rng(8731 + offset)
                    if mask_rng.random() < 0.5:
                        mask_fraction = mask_rng.uniform(0.04, 0.09)
                normalized = normalize_sequence_crop(
                    image, output_size=(config.input_width, config.input_height),
                    left_mask_fraction=mask_fraction,
                    # Keep intentional dimming relative to the original cutoff.
                    compensate_dim=not (augment and augment_hp_brightness and source == "ally_hp"),
                )
                if augment:
                    seed = config.split_seed + offset
                    normalized = augment_sequence(
                        normalized, np.random.default_rng(seed)
                    )
                return (
                    torch.from_numpy(normalized).unsqueeze(0),
                    torch.tensor(_encode(label), dtype=torch.long),
                    sample_id,
                )

        return SequenceDataset()


def _collate(batch):
    torch, _nn, _data_loader, _dataset = _torch_modules()
    images, targets, sample_ids = zip(*batch)
    lengths = torch.tensor([len(target) for target in targets], dtype=torch.long)
    return torch.stack(images), torch.cat(targets), lengths, sample_ids


def _unified_batches(
    samples: Sequence[SequenceSample], root: Path, config: CtcTrainConfig, training_seed: int,
):
    """Cycle each server independently, preserving its original HP sampler."""
    def stream(rows: list[SequenceSample], seed: int):
        sampler = _TrainingSampler(rows, seed)
        dataset = _SequenceDataset.create(
            rows, root, replace(config, split_seed=seed),
            augment=True, augment_hp_brightness=True,
        )
        while True:
            for index in sampler:
                yield dataset[index]
            sampler.epoch += 1
            dataset.epoch += 1

    streams = []
    for server, count in unified.BATCH_SIZES.items():
        rows = [sample for sample in samples if sample.server == server]
        if not rows:
            raise ValueError(f"unified training requires training samples for {server}")
        seed = training_seed + unified.SEED_OFFSETS[server]
        streams.append((stream(rows, seed), count))

    for _ in range(unified.TOTAL_STEPS):
        yield _collate([next(source) for source, count in streams for _ in range(count)])


def _device(torch):
    if torch.backends.mps.is_available():
        return torch.device("mps")
    if torch.cuda.is_available():
        return torch.device("cuda")
    return torch.device("cpu")


def _evaluate(
    model,
    loader,
    samples_by_id,
    minimum_confidence: float,
    device,
    torch,
) -> dict[str, Any]:
    model.eval()
    total = 0
    exact = 0
    accepted = 0
    accepted_exact = 0
    by_server: dict[str, list[int]] = defaultdict(lambda: [0, 0])
    by_source: dict[str, list[int]] = defaultdict(lambda: [0, 0])
    rows = []
    with torch.no_grad():
        for images, _targets, _target_lengths, sample_ids in loader:
            logits = model(images.to(device)).cpu().numpy()
            for sample_logits, sample_id in zip(logits, sample_ids):
                prediction, confidence = greedy_decode(sample_logits)
                sample = samples_by_id[sample_id]
                matched = prediction == sample.label
                is_accepted = bool(prediction) and confidence >= minimum_confidence
                total += 1
                exact += int(matched)
                accepted += int(is_accepted)
                accepted_exact += int(is_accepted and matched)
                by_server[sample.server][0] += int(matched)
                by_server[sample.server][1] += 1
                by_source[sample.source][0] += int(matched)
                by_source[sample.source][1] += 1
                rows.append(
                    {
                        "id": sample_id,
                        "expected": sample.label,
                        "predicted": prediction,
                        "confidence": confidence,
                        "accepted": is_accepted,
                    }
                )
    return {
        "samples": total,
        "exactSequenceAccuracy": exact / total if total else 0.0,
        "coverage": accepted / total if total else 0.0,
        "acceptedSequenceAccuracy": accepted_exact / accepted if accepted else 0.0,
        "byServerAccuracy": {
            key: matched / count for key, (matched, count) in sorted(by_server.items())
        },
        "bySourceAccuracy": {
            key: matched / count for key, (matched, count) in sorted(by_source.items())
        },
        "predictions": rows,
    }


def _verify_onnx(model, path: Path, config: CtcTrainConfig, torch) -> dict[str, Any]:
    rng = np.random.default_rng(config.split_seed)
    batch = rng.random(
        (2, 1, config.input_height, config.input_width), dtype=np.float32
    )
    with torch.no_grad():
        torch_logits = model(torch.from_numpy(batch)).numpy()
    network = cv2.dnn.readNetFromONNX(str(path))
    network.setInput(batch)
    opencv_logits = network.forward()
    difference = float(np.max(np.abs(torch_logits - opencv_logits)))
    decoded_mismatches = sum(
        greedy_decode(torch_item)[0] != greedy_decode(cv_item)[0]
        for torch_item, cv_item in zip(torch_logits, opencv_logits)
    )
    if decoded_mismatches or difference > 1e-3:
        raise RuntimeError(
            "CNN-CTC ONNX/OpenCV verification failed: "
            f"max_abs_difference={difference}, decoded_mismatches={decoded_mismatches}"
        )
    return {
        "batchSize": len(batch),
        "maxAbsDifference": difference,
        "decodedMismatches": decoded_mismatches,
    }


def train(
    *,
    dataset_root: Path,
    manifest_path: Path,
    config_path: Path,
    output_dir: Path,
    synthetic_per_epoch: int = 0,
    finetune_epochs: int = 0,
    unified_seed: int | None = None,
) -> dict[str, Any]:
    if unified_seed is not None and (synthetic_per_epoch or finetune_epochs):
        raise ValueError("unified training uses its own real-only, two-stage schedule")
    if synthetic_per_epoch < 0:
        raise ValueError("synthetic_per_epoch cannot be negative")
    if finetune_epochs < 0:
        raise ValueError("finetune_epochs cannot be negative")
    torch, _nn, DataLoader, _dataset = _torch_modules()
    config = load_config(config_path)
    digit_samples = load_manifest(manifest_path)
    sequence_manifest_path = dataset_root / "sequence-manifest.jsonl"
    samples = load_verified_sequences(
        sequence_manifest_path, digit_samples,
        screenshot_type=config.screenshot_type,
        sources=config.sources,
        split_seed=config.split_seed,
    )
    if not samples:
        raise ValueError("no confirmed whole-number labels were found in sequence-manifest.jsonl")
    validate_sequence_images(dataset_root, samples)
    by_split = {
        split: [sample for sample in samples if sample.split == split]
        for split in ("train", "validation", "test")
    }
    if any(not by_split[split] for split in by_split):
        raise ValueError("sequence samples must cover train, validation, and test splits")

    # Freeze the original screenshot split before applying the training seed.
    seed = config.split_seed if unified_seed is None else unified_seed
    if unified_seed is not None:
        config = replace(config, batch_size=sum(unified.BATCH_SIZES.values()))

    random.seed(seed)
    np.random.seed(seed)
    torch.manual_seed(seed)

    def loader(split: str, synthetic_count: int = 0):
        training = split == "train"
        dataset = _SequenceDataset.create(
            by_split[split], dataset_root, config, augment=training,
            synthetic_count=synthetic_count,
        )
        sampler = (
            _TrainingSampler(by_split[split], config.split_seed, synthetic_count)
            if training else None
        )
        return DataLoader(
            dataset, batch_size=config.batch_size, sampler=sampler,
            num_workers=0, collate_fn=_collate,
        )

    validation_loader = loader("validation")
    test_loader = loader("test")
    device = _device(torch)
    model = build_model(config).to(device)
    criterion = torch.nn.CTCLoss(blank=BLANK_INDEX, zero_infinity=True)
    optimizer = torch.optim.AdamW(
        model.parameters(),
        lr=config.learning_rate,
        weight_decay=config.weight_decay,
    )
    samples_by_id = {sample.sample_id: sample for sample in samples}
    history = []
    updates = 0

    def train_batches(batches):
        nonlocal updates
        model.train()
        for images, targets, target_lengths, _sample_ids in batches:
            if unified_seed is not None and updates == unified.INITIAL_STEPS:
                for group in optimizer.param_groups:
                    group["lr"] = config.learning_rate * 0.2
            images = images.to(device)
            targets = targets.to(device)
            optimizer.zero_grad(set_to_none=True)
            logits = model(images)
            input_lengths = torch.full(
                (len(images),), logits.shape[1], dtype=torch.long
            )
            loss = criterion(
                logits.log_softmax(dim=2).permute(1, 0, 2),
                targets,
                input_lengths,
                target_lengths,
            )
            loss.backward()
            optimizer.step()
            updates += 1
            if unified_seed is not None and updates % 250 == 0:
                print(f"step {updates}/{unified.TOTAL_STEPS}", flush=True)

    if unified_seed is not None:
        train_batches(_unified_batches(by_split["train"], dataset_root, config, unified_seed))
        best_state = model.state_dict()
    else:
        train_loader = loader("train", synthetic_per_epoch)
        total_epochs = config.epochs + finetune_epochs
        best_accuracy = -1.0
        best_epoch = 0
        best_state = None
        for epoch in range(total_epochs):
            finetuning = epoch >= config.epochs
            if epoch == config.epochs:
                # Keep the final weights and AdamW moments. Only real crops are
                # sampled in this stage, including for a real-only control run.
                train_loader = loader("train")
                # Account for the previous, longer epochs so augmentation seeds
                # never repeat when the dataset shrinks.
                train_loader.dataset.offset_base = config.epochs * synthetic_per_epoch
                for group in optimizer.param_groups:
                    group["lr"] *= 0.2
            train_loader.sampler.epoch = epoch
            train_loader.dataset.epoch = epoch
            train_batches(train_loader)
            validation = _evaluate(
                model,
                validation_loader,
                samples_by_id,
                config.minimum_sequence_confidence,
                device,
                torch,
            )
            history.append(
                {
                    "epoch": epoch + 1,
                    "phase": "finetune" if finetuning else "train",
                    "updates": updates,
                    "learningRate": optimizer.param_groups[0]["lr"],
                    "validationExactSequenceAccuracy": validation[
                        "exactSequenceAccuracy"
                    ],
                }
            )
            print(
                f"epoch {epoch + 1:02}/{total_epochs} "
                f"val_exact={validation['exactSequenceAccuracy']:.4f}",
                flush=True,
            )
            if finetune_epochs and not finetuning:
                continue
            if validation["exactSequenceAccuracy"] > best_accuracy:
                best_epoch = epoch + 1
                best_accuracy = validation["exactSequenceAccuracy"]
                best_state = {
                    key: value.detach().cpu().clone()
                    for key, value in model.state_dict().items()
                }

        if best_state is None:
            raise RuntimeError("training did not produce a checkpoint")
        model.load_state_dict(best_state)

    validation = _evaluate(
        model,
        validation_loader,
        samples_by_id,
        config.minimum_sequence_confidence,
        device,
        torch,
    )
    test = _evaluate(
        model,
        test_loader,
        samples_by_id,
        config.minimum_sequence_confidence,
        device,
        torch,
    )

    output_dir.mkdir(parents=True, exist_ok=True)
    checkpoint_path = output_dir / "digit-sequence-ctc-v1.pt"
    onnx_path = output_dir / "digit-sequence-ctc-v1.onnx"
    metadata_path = output_dir / "digit-sequence-ctc-v1.json"
    torch.save({"model": best_state, "config": asdict(config)}, checkpoint_path)
    model_cpu = model.to("cpu").eval()
    dummy = torch.zeros(1, 1, config.input_height, config.input_width)
    torch.onnx.export(
        model_cpu,
        dummy,
        onnx_path,
        input_names=["image"],
        output_names=["logits"],
        dynamic_axes={"image": {0: "batch"}, "logits": {0: "batch"}},
        opset_version=17,
        dynamo=False,
    )
    onnx_verification = _verify_onnx(model_cpu, onnx_path, config, torch)
    metadata = {
        "schemaVersion": 1,
        "modelVersion": "digit-sequence-ctc-v1",
        "createdAt": datetime.now(timezone.utc).isoformat(),
        "labels": list(DIGITS),
        "blankIndex": BLANK_INDEX,
        "input": {
            "width": config.input_width,
            "height": config.input_height,
            "channels": 1,
        },
        "preprocessing": {
            "color": "grayscale",
            "brightThreshold": 140,
            "dimPeakFraction": 0.60,
            "resize": "preserve aspect ratio and center",
        },
        "decision": {
            "minimumSequenceConfidence": config.minimum_sequence_confidence,
            "confidenceAggregation": "meanOfRunMaxima",
        },
        "sources": list(config.sources),
        "screenshotType": config.screenshot_type,
        "syntheticPerEpoch": synthetic_per_epoch,
        "finetuneEpochs": finetune_epochs,
        "onnxSha256": hashlib.sha256(onnx_path.read_bytes()).hexdigest(),
        "manifestSha256": hashlib.sha256(manifest_path.read_bytes()).hexdigest(),
        "sequenceManifestSha256": hashlib.sha256(sequence_manifest_path.read_bytes()).hexdigest(),
        "sampleCounts": {
            split: {
                "total": len(split_samples),
                "bySource": dict(
                    sorted(Counter(sample.source for sample in split_samples).items())
                ),
                "byServer": dict(sorted(Counter(sample.server for sample in split_samples).items())),
                "byLength": dict(
                    sorted(Counter(len(sample.label) for sample in split_samples).items())
                ),
            }
            for split, split_samples in by_split.items()
        },
        "validation": validation,
        "test": test,
        "onnxVerification": onnx_verification,
        "history": history,
    }
    if unified_seed is None:
        metadata["bestEpoch"] = best_epoch
    else:
        metadata["updates"] = updates
        metadata["experiment"] = {
            "seed": unified_seed,
            "serverBatchSizes": unified.BATCH_SIZES,
            "switch": unified.INITIAL_STEPS,
            "learningRate": config.learning_rate,
            "finalLearningRate": optimizer.param_groups[0]["lr"],
            "allyHpPhotometricProbability": unified.HP_PHOTO_PROBABILITY,
        }
    metadata_path.write_text(
        json.dumps(metadata, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    return {
        "device": str(device),
        "samples": len(samples),
        "checkpoint": str(checkpoint_path),
        "onnx": str(onnx_path),
        "metadata": str(metadata_path),
        "validationExactSequenceAccuracy": validation["exactSequenceAccuracy"],
        "testExactSequenceAccuracy": test["exactSequenceAccuracy"],
        "onnxVerification": onnx_verification,
    }


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dataset-root", type=Path, default=Path("data"))
    parser.add_argument("--manifest", type=Path, default=Path("data/manifest.jsonl"))
    parser.add_argument(
        "--config", type=Path, default=Path("configs/sequence_ctc.toml")
    )
    parser.add_argument("--output", type=Path, default=None)
    parser.add_argument(
        "--synthetic-per-epoch", type=int, default=0,
        help="additional JP or TW digit sequences composed from training crops per epoch",
    )
    parser.add_argument(
        "--finetune-epochs", type=int, default=0,
        help="extra real-only epochs at 20%% learning rate, selecting the best of these epochs",
    )
    parser.add_argument(
        "--unified-seed", type=int,
        help="train the shared CN/JP/TW model for 4,166 updates with this random seed",
    )
    return parser


def main() -> None:
    args = _parser().parse_args()
    output = args.output
    if output is None:
        output = Path("runs") / f"sequence-ctc-{datetime.now().strftime('%Y%m%d-%H%M%S')}"
    result = train(
        dataset_root=args.dataset_root,
        manifest_path=args.manifest,
        config_path=args.config,
        output_dir=output,
        synthetic_per_epoch=args.synthetic_per_epoch,
        finetune_epochs=args.finetune_epochs,
        unified_seed=args.unified_seed,
    )
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()

from dataclasses import replace
import json

import cv2
import numpy as np

from digit_training.crop import (
    SCREENSHOT_DEFINITIONS,
    NP_GAUGE_DIGIT_SLOTS,
    NP_GAUGE_SOURCE_REGIONS,
    SourceRegion,
    _component_boxes,
    _fixed_digit_region,
    _pixel_region,
    extract_dataset,
)
from digit_training.schema import load_manifest, save_manifest


def test_component_boxes_find_digit_sized_bright_glyphs_left_to_right():
    image = np.zeros((1080, 1920, 3), dtype=np.uint8)
    cv2.putText(
        image,
        "12",
        (1320, 50),
        cv2.FONT_HERSHEY_SIMPLEX,
        1.0,
        (255, 255, 255),
        2,
        cv2.LINE_8,
    )
    region = SourceRegion("battle_progress", 0, 0.683, 0.012, 0.050, 0.040)

    boxes = _component_boxes(image, region)

    assert len(boxes) == 2
    assert boxes[0][0] < boxes[1][0]


def test_shared_config_contains_all_battle_sources_and_separate_ctc_regions():
    battle = SCREENSHOT_DEFINITIONS["battle"]
    sources = {source.name: source for source in battle.sources}

    assert set(sources) == {
        "enemy_hp",
        "ally_hp",
        "np_gauge",
        "battle_progress",
        "enemy_count",
        "turn_count",
    }
    assert sources["np_gauge"].regions[1].x == 0.429
    assert sources["np_gauge"].sequence_regions[1].x == 0.430
    assert all(region.width == 0.0308 for region in sources["np_gauge"].sequence_regions)
    assert all(region.width == 0.0297 for region in sources["np_gauge"].regions)


def test_middle_enemy_sequence_includes_first_digit_of_seven_digit_hp(tmp_path):
    raw = tmp_path / "raw" / "battle" / "jp"
    raw.mkdir(parents=True)
    for height in (720, 1080, 1440):
        scale = height / 1080
        image = np.zeros((height, round(1920 * scale), 3), dtype=np.uint8)
        # The leading 3 of 3,600,806 starts at x=540 in a 1920-wide JP frame.
        image[round(66 * scale):round(90 * scale), round(540 * scale):round(557 * scale)] = 255
        assert cv2.imwrite(str(raw / f"{height}.png"), image)

    extract_dataset(tmp_path)
    rows = (tmp_path / "sequence-manifest.jsonl").read_text().splitlines()
    middle = [r for r in map(json.loads, rows) if r["source"] == "enemy_hp" and r["slot"] == 1]
    assert len(middle) == 3
    for row in middle:
        width, height = row["resolution"]
        x, _, w, _ = row["sourceBboxPx"]
        assert x < round(540 * height / 1080)
        assert x + w == round(width * 0.375)
        crop = cv2.imread(str(tmp_path / row["image"]))
        original = cv2.imread(str(raw / f"{height}.png"))
        assert np.count_nonzero(crop) == np.count_nonzero(original)


def test_extract_dataset_writes_manifest_and_preserves_existing_labels(tmp_path):
    dataset_root = tmp_path / "data"
    raw_dir = dataset_root / "raw" / "cn"
    raw_dir.mkdir(parents=True)
    image = np.zeros((1080, 1920, 3), dtype=np.uint8)
    cv2.putText(
        image,
        "12",
        (1320, 50),
        cv2.FONT_HERSHEY_SIMPLEX,
        1.0,
        (255, 255, 255),
        2,
        cv2.LINE_8,
    )
    screenshot = raw_dir / "frame.png"
    assert cv2.imwrite(str(screenshot), image)

    first = extract_dataset(dataset_root)
    manifest_path = dataset_root / "manifest.jsonl"
    samples = load_manifest(manifest_path)
    sequence_path = dataset_root / "sequence-manifest.jsonl"
    sequences = [json.loads(line) for line in sequence_path.read_text().splitlines()]

    assert first["screenshots"] == 1
    assert samples
    assert sequences
    assert all((dataset_root / row["image"]).is_file() for row in sequences)
    sequences[0]["label"] = "12"
    sequence_path.write_text("\n".join(json.dumps(row) for row in sequences) + "\n")
    assert all(sample.parent_id.startswith("sha256:") for sample in samples)
    assert all(sample.server == "cn" for sample in samples)
    labeled = replace(samples[0], label="1", notes="checked")
    save_manifest(manifest_path, [labeled, *samples[1:]])

    second = extract_dataset(dataset_root)
    regenerated = {sample.sample_id: sample for sample in load_manifest(manifest_path)}
    regenerated_sequences = {
        row["id"]: row for row in map(json.loads, sequence_path.read_text().splitlines())
    }

    assert second["preservedLabels"] == 1
    assert regenerated[labeled.sample_id].label == "1"
    assert regenerated[labeled.sample_id].notes == "checked"
    assert regenerated_sequences[sequences[0]["id"]]["label"] == "12"
    assert first["screenshotTypes"] == {"battle": 1}
    assert all(sample.screenshot_type == "battle" for sample in samples)
    assert (dataset_root / "previews" / "battle" / "cn" / "frame.png").exists()


def test_extract_dataset_uses_fixed_np_slots_from_shared_config(tmp_path):
    dataset_root = tmp_path / "data"
    raw_dir = dataset_root / "raw" / "cn"
    raw_dir.mkdir(parents=True)
    image = np.zeros((1080, 1920, 3), dtype=np.uint8)
    screenshot = raw_dir / "frame.png"
    assert cv2.imwrite(str(screenshot), image)

    extract_dataset(dataset_root)
    np_samples = [
        sample
        for sample in load_manifest(dataset_root / "manifest.jsonl")
        if sample.source == "np_gauge"
    ]

    assert len(np_samples) == 9
    assert {sample.style for sample in np_samples} == {"battle_hud_fixed_slot"}
    assert [
        sum(position in sample.sample_id for sample in np_samples)
        for position in ("hundreds", "tens", "ones")
    ] == [3, 3, 3]
    expected = _pixel_region(
        _fixed_digit_region(NP_GAUGE_SOURCE_REGIONS[0], NP_GAUGE_DIGIT_SLOTS[0]),
        1920,
        1080,
    )
    first_hundreds = next(
        sample
        for sample in np_samples
        if "hundreds" in sample.sample_id
        and sample.source_bbox_px == expected
    )
    crop = cv2.imread(str(dataset_root / first_hundreds.image), cv2.IMREAD_COLOR)
    assert crop.shape[:2] == (expected[3], expected[2])


def test_extract_dataset_preserves_labeled_legacy_np_component_samples(tmp_path):
    dataset_root = tmp_path / "data"
    raw_dir = dataset_root / "raw" / "cn"
    raw_dir.mkdir(parents=True)
    image = np.zeros((1080, 1920, 3), dtype=np.uint8)
    assert cv2.imwrite(str(raw_dir / "frame.png"), image)

    extract_dataset(dataset_root)
    manifest_path = dataset_root / "manifest.jsonl"
    samples = load_manifest(manifest_path)
    legacy_path = (
        dataset_root / "crops" / "battle" / "cn" / "frame" / "legacy-np.png"
    )
    assert cv2.imwrite(str(legacy_path), np.full((30, 12, 3), 255, dtype=np.uint8))
    legacy = replace(
        next(sample for sample in samples if sample.source == "np_gauge"),
        sample_id="battle-np_gauge-legacy-component",
        image="crops/battle/cn/frame/legacy-np.png",
        style="battle_hud",
        label="1",
        notes="legacy component",
    )
    save_manifest(manifest_path, [*samples, legacy])

    result = extract_dataset(dataset_root)
    regenerated = {sample.sample_id: sample for sample in load_manifest(manifest_path)}

    assert result["preservedLegacyNpSamples"] == 1
    assert regenerated[legacy.sample_id].label == "1"
    assert regenerated[legacy.sample_id].notes == "legacy component"


def test_extract_dataset_reads_canonical_screenshot_type_directory(tmp_path):
    dataset_root = tmp_path / "data"
    raw_dir = dataset_root / "raw" / "battle" / "jp"
    raw_dir.mkdir(parents=True)
    assert cv2.imwrite(
        str(raw_dir / "frame.png"), np.zeros((1080, 1920, 3), dtype=np.uint8)
    )

    result = extract_dataset(dataset_root)
    samples = load_manifest(dataset_root / "manifest.jsonl")

    assert result["screenshotTypes"] == {"battle": 1}
    assert {sample.screenshot_type for sample in samples} == {"battle"}
    assert {sample.server for sample in samples} == {"jp"}
    assert all(sample.image.startswith("crops/battle/jp/") for sample in samples)


def test_extract_tw_battle_for_ctc(tmp_path):
    raw = tmp_path / "raw/battle/tw"
    raw.mkdir(parents=True)
    assert cv2.imwrite(str(raw / "tw.png"), np.zeros((720, 1280, 3), np.uint8))
    assert extract_dataset(tmp_path)["screenshots"] == 1
    samples = load_manifest(tmp_path / "manifest.jsonl")
    assert {s.server for s in samples} == {"tw"}
    rows = (tmp_path / "sequence-manifest.jsonl").read_text().splitlines()
    assert len(rows) == 12
    assert all(json.loads(row)["server"] == "tw" for row in rows)


def test_tw_np_sequence_crops_retain_units_without_moving_fixed_slots(tmp_path):
    # Mark the final stroke and the first column outside each calibrated crop.
    image = np.zeros((1080, 1920, 3), dtype=np.uint8)
    for right in (412, 889, 1365):
        image[999, right - 1] = 255
        image[999, right] = 128
    for i, server in enumerate(("cn", "tw", "jp")):
        folder = tmp_path / "raw" / "battle" / server
        folder.mkdir(parents=True)
        image[0, 0] = i
        assert cv2.imwrite(str(folder / "frame.png"), image)

    extract_dataset(tmp_path)
    rows = (tmp_path / "sequence-manifest.jsonl").read_text().splitlines()
    np_rows = [r for r in map(json.loads, rows) if r["source"] == "np_gauge"]
    assert len(np_rows) == 9
    for row in np_rows:
        slot = row["slot"]
        tw = row["server"] == "tw"
        widths = (63, 63, 65) if tw else (60, 59, 59)
        assert row["sourceBboxPx"] == [(349, 826, 1300)[slot], 986, widths[slot], 30]
        crop = cv2.imread(str(tmp_path / row["image"]))
        assert int(crop[13, -1, 0]) == (255 if tw else 0)
    fixed = load_manifest(tmp_path / "manifest.jsonl")
    boxes = {
        server: sorted(x.source_bbox_px for x in fixed if x.server == server and x.source == "np_gauge")
        for server in ("cn", "jp", "tw")
    }
    assert len(boxes["tw"]) == 9
    assert boxes["tw"] == boxes["cn"] == boxes["jp"]

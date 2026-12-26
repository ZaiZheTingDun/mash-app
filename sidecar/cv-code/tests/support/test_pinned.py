"""Replays use checked-in CN frames. Pixel annotations refer to 1920 x 1080."""

import json
from types import SimpleNamespace

import cv2
import numpy as np
import pytest

from mash_cv.commands.pinned_support import _page
from mash_cv.support.pinned import compare_rows, read_names, row_signature, support_candidates
from mash_cv.support.pinned_assets import asset_scores

from ..cv_helpers import _load_cn_support_templates
from ..paths import DATA_DIR, REPO_ROOT, SERVERS, SUPPORT_FIXTURES

CASES = json.loads((SUPPORT_FIXTURES / "cn_pinned_rows.json").read_text(encoding="utf-8"))
SIZES = [(1280, 720), (1600, 896), (1600, 900), (1600, 904), (1920, 1080), (2560, 1440)]
# Reproduce the individual CV acceptance floors used by the Rust runner. The
# decision to tap, including the second-frame and ambiguity checks, belongs there.
SCORES = {"masterScore": .88, "portraitScore": .90, "nameScore": .80, "npScore": .80}


@pytest.fixture
def cn(cv_session):
    _load_cn_support_templates(cv_session)
    cv_session.ocr_service.set_server("CN")
    return cv_session


def frame(case, size=None):
    image = cv2.imread(str(DATA_DIR / CASES[case]["file"]))
    return cv2.resize(image, size, interpolation=cv2.INTER_AREA) if size else image


def passes(row):
    return all(row[key] is not None and row[key] >= minimum for key, minimum in SCORES.items())


@pytest.mark.parametrize("size", SIZES)
def test_scrollbar_ends_and_short_thumb_near_top(cn, size):
    cn.settings.load_config(str(SERVERS / "shared/cv.json"))
    cn.settings.load_config(str(SERVERS / "cn/cv.json"), merge=True)
    for fixture, top, bottom, start, end in [
        ("cn_skill_levels_5_10_4", True, False, .255, .318),
        ("cn_skill_levels_6_10_10", False, True, .886, .957),
        ("cn_append_skill_levels_1_10_10_10_10", False, False, .263, .266),
    ]:
        image = cv2.imread(str(SUPPORT_FIXTURES / f"{fixture}.png"))
        bar = _page(cn, cv2.resize(image, size, interpolation=cv2.INTER_AREA))["scrollbar"]
        assert (bar["atTop"], bar["atBottom"]) == (top, bottom)
        assert abs(bar["thumbStart"]["x"] - bar["thumbEnd"]["x"]) < .015
        assert bar["thumbStart"]["y"] == pytest.approx(start, abs=.002)
        assert bar["thumbEnd"]["y"] == pytest.approx(end, abs=.002)
        assert bar["thumbStart"]["y"] < bar["thumbEnd"]["y"]

    image = cv2.imread(str(SUPPORT_FIXTURES / "cn_skill_levels_5_10_4.png"))
    image[320:390, 1840:1915] = 0
    partial = _page(cn, cv2.resize(image, size, interpolation=cv2.INTER_AREA))["scrollbar"]
    assert partial["thumbStart"] and partial["thumbEnd"] is None


@pytest.mark.parametrize("case", range(len(CASES)))
def test_same_row_names_and_previews(cn, case):
    rows = support_candidates(cn.store, frame(case))
    names = read_names(cn.ocr_service, rows)
    for row, labels, expected in zip(rows, names, CASES[case]["rows"], strict=True):
        assert row.images.complete() == ("servant" in expected)
        if not row.images.complete():
            continue
        if "master" in expected:
            assert labels["masterName"].replace(" ", "") == expected["master"].replace(" ", "")
        assert labels["servantName"] == expected["servant"]
        assert expected["np"] in labels["npName"]


@pytest.mark.parametrize("size", SIZES)
def test_mixed_grand_ordinary_and_clipped_rows(cn, size):
    width, height = size
    normal = frame(0, (1920, 1080))
    grand = frame(1, (1920, 1080))
    # Reuse the complete Grand row with a message, the ordinary second row,
    # and the clipped third row. Keep the 300px pitch of the original list.
    normal[290:565] = grand[441:716]
    image = cv2.resize(normal, size, interpolation=cv2.INTER_AREA)
    rows = support_candidates(cn.store, image)
    assert len(rows) == 3
    for row, expected in zip(rows, CASES[0]["rows"], strict=True):
        first, last = expected["preview"]
        assert abs(len(row.preview) - (last - first) * height / 1080) <= 2
        # The preview must match this frame, including its first and last scanlines.
        start = round(first * height / 1080)
        left, right = round(67 * width / 1920), round(1813 * width / 1920)
        assert any(
            np.array_equal(row.preview, image[y:y + len(row.preview), left:right])
            for y in range(start - 2, start + 3)
        )
        if "tapY" in expected:
            point = row.anchor
            assert .80 < point["x"] - .030 < .835
            low, high = expected["tapY"]
            assert low <= (point["y"] + point["h"] / 2) * 1080 <= high
    for index, original in enumerate([frame(1), frame(0)]):
        reference = support_candidates(cn.store, original)[index].images
        scores = compare_rows(reference, rows)
        assert [i for i, score in enumerate(scores) if passes(score)] == [index]
        assert scores[-1]["npScore"] is None
        assert rows[index].avatar is not None
    assert rows[-1].images.np is None

    # Crop the first nickname at the list header while leaving its button visible.
    moved = normal.copy()
    moved[260:1006] = normal[317:1063]
    moved[1006:1063] = 0
    clipped = support_candidates(cn.store, cv2.resize(moved, size, interpolation=cv2.INTER_AREA))
    assert clipped[0].images.master is None
    assert not clipped[0].images.complete()
    assert clipped[1].images.complete()


@pytest.mark.parametrize("size", SIZES)
def test_scroll_and_identical_portraits_correspond_to_different_masters(cn, size):
    # Independent captures of the same scroll, including a partially visible
    # row that becomes complete, and two Masters offering the same Louhi.
    before, after = [support_candidates(cn.store, frame(i, size)) for i in (2, 3)]
    result = compare_rows(before[1].images, after)
    assert passes(result[0])
    assert result[1]["portraitScore"] > .95 and result[1]["masterScore"] < .80
    assert not passes(result[1])
    assert result[2]["portraitScore"] is None
    for first, later in ((before[1], after[0]), (before[2], after[1])):
        a = np.array(row_signature(first.images))
        b = np.array(row_signature(later.images))
        assert np.all(np.abs(a - b).reshape(2, 128).mean(axis=1) < 8)


def test_same_master_different_servants_ignored_panels_and_lookalike_name(cn):
    image = cv2.imread(str(SUPPORT_FIXTURES / "cn_skill_levels_5_10_4.png"))
    rows = support_candidates(cn.store, image)
    reference = rows[0].images
    result = compare_rows(reference, rows)
    assert result[1]["masterScore"] > .95
    assert result[1]["portraitScore"] < .90
    assert not passes(result[1])
    # Lossy input can create isolated dark pixels past the last NP glyph.
    compressed = cv2.imencode(".jpg", image, [cv2.IMWRITE_JPEG_QUALITY, 85])[1]
    decoded = cv2.imdecode(compressed, cv2.IMREAD_COLOR)
    assert passes(compare_rows(reference, support_candidates(cn.store, decoded))[0])

    # The login time, skills, CE strip and attack/level label are not identity.
    other = image.copy()
    other[300:550, 1240:1620] = 0
    other[489:550, 90:310] = 0
    other[310:345, 160:305] = 0
    assert passes(compare_rows(reference, support_candidates(cn.store, other))[0])
    # Change just one glyph in a nine-character nickname. A whole-row score
    # would barely move, the local Master comparison must reject it.
    other[300:355, 501:548] = image[300:355, 548:595]
    result = compare_rows(reference, support_candidates(cn.store, other))[0]
    assert result["masterScore"] < .8
    assert all(result[key] > .95 for key in ("portraitScore", "nameScore", "npScore"))


def test_ocr_missing_or_wrong_does_not_change_visual_evidence(cn):
    rows = support_candidates(cn.store, frame(0))
    reference = rows[0].images
    baseline = compare_rows(reference, rows)

    def wrong(images):
        return [("☀_昵称!", .98), ("错别字", .9), ("", 0)] + [None] * (len(images) - 3), 0

    cn.ocr_service.ocr_engine = SimpleNamespace(text_recognizer=wrong)
    labels = read_names(cn.ocr_service, rows)
    assert labels[0]["masterName"] == "☀_昵称!"
    assert labels[0]["servantName"] == "错别字"

    def unavailable(_images):
        raise RuntimeError("worker unavailable")

    cn.ocr_service.ocr_engine.text_recognizer = unavailable
    assert all(not any(item.values()) for item in read_names(cn.ocr_service, rows))
    assert compare_rows(reference, rows) == baseline and passes(baseline[0])


def test_class_and_face_scores_preserve_template_order_and_missing_evidence(cn, tmp_path):
    row = support_candidates(cn.store, frame(0))[0]
    folder = REPO_ROOT / "src-tauri/resources/images/class"
    paths = [folder / f"silver_{name}.png" for name in ("saber", "rider", "missing")]
    saber, rider, missing = asset_scores(row.class_icon, paths, is_class=True)
    assert rider > .75 and rider > saber + .1 and missing is None
    # Reconstruct a square face template from the test screenshot. The
    # bottom (covered by CE in the live list) cannot affect the score.
    avatar = np.zeros((236, 236, 3), np.uint8)
    avatar[:189] = row.avatar
    good, bad = tmp_path / "头像.png", tmp_path / "not_a_match.png"
    good.write_bytes(cv2.imencode(".png", avatar)[1].tobytes())
    bad.write_bytes(cv2.imencode(".png", avatar[:, ::-1])[1].tobytes())
    same, different = asset_scores(row.avatar, [good, bad], is_class=False)
    assert same > .95 and different < .90
    assert asset_scores(None, [good, bad], is_class=False) == [None, None]

    image = frame(0)
    image[260:1020] = image[303:1063].copy()
    clipped = support_candidates(cn.store, image)[0]
    assert clipped.images.complete() and len(clipped.avatar) < len(row.avatar)
    assert asset_scores(clipped.avatar, [good], is_class=False)[0] > .95

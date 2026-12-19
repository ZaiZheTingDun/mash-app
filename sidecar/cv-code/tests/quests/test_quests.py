import cv2
import mash_cv.detection.screen as cv_screen
import mash_cv.quests.rows as cv_rows
import numpy as np
import pytest
from mash_cv.commands.detection import _handle_find_region_command

from ..cv_helpers import _make_bgr_image
from ..paths import DATA_DIR, SCREENSHOTS, SERVERS


def _load_rank_up_quest_assets(cv_session):
    test_data_dir = DATA_DIR
    template_dir = test_data_dir / "templates" / "rank-up-quest"
    for key, filename in (
        ("rank-up-quest/text_rank_up_quest_page", "text_rank_up_quest_page.png"),
        ("rank-up-quest/text_rank_up_quest_anchor", "text_rank_up_quest_anchor.png"),
        ("rank-up-quest/text_cost", "text_cost.png"),
    ):
        template = cv2.imread(str(template_dir / filename), cv2.IMREAD_GRAYSCALE)
        assert template is not None
        cv_session.store.templates[key] = template
        cv_session.store.static_template_keys.add(key)


def _rank_up_quest_fixture(filename: str) -> np.ndarray:
    path = SCREENSHOTS / "quests/rank_up" / filename
    image = cv2.imread(str(path), cv2.IMREAD_COLOR)
    assert image is not None
    return image


@pytest.mark.parametrize("size", ((2560, 1440), (1920, 1080)))
def test_detect_rank_up_quest_page_at_supported_sizes(cv_session, size):
    _load_rank_up_quest_assets(cv_session)
    cv_session.settings.config = {
        "screens": {
            "RankUpQuest": {
                "detect": {
                    "template": "rank-up-quest/text_rank_up_quest_page",
                    "region": {"x": 0.81, "y": 0.0, "w": 0.19, "h": 0.09},
                    "threshold": 0.8,
                }
            }
        }
    }
    image = _rank_up_quest_fixture("cn_bright.png")
    if (image.shape[1], image.shape[0]) != size:
        image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)

    result = cv_screen._detect_screen(cv_session.settings, cv_session.store, image)

    assert result["screen"] == "RankUpQuest"
    assert result["score"] >= 0.8


@pytest.mark.parametrize(
    "filename",
    (
        "cn_bright.png",
        "cn_dark.png",
        "cn_shifted_after_run.png",
    ),
)
@pytest.mark.parametrize("size", ((2560, 1440), (1920, 1080)))
def test_cn_unscoped_detection_recognizes_rank_up_quest_with_bundled_config(cv_session, filename, size):
    """The capture command classifies against all merged production screens."""
    resources = SERVERS
    cv_session.store.load_templates(str(resources / "shared/templates"), key_prefix="shared")
    cv_session.store.load_templates(str(resources / "cn/templates"), append=True)
    cv_session.settings.load_config(str(resources / "shared/cv.json"))
    cv_session.settings.load_config(str(resources / "cn/cv.json"), merge=True)
    image = _rank_up_quest_fixture(filename)
    if (image.shape[1], image.shape[0]) != size:
        image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)

    result = cv_screen._detect_screen(cv_session.settings, cv_session.store, image)

    assert result["screen"] == "RankUpQuest"
    assert result["score"] >= 0.8


@pytest.mark.parametrize("size", ((2560, 1440), (1920, 1080)))
def test_find_rank_up_quest_rows_detects_bright_rows_at_supported_sizes(cv_session, size):

    _load_rank_up_quest_assets(cv_session)
    image = _rank_up_quest_fixture("cn_bright.png")
    if (image.shape[1], image.shape[0]) != size:
        image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)

    result = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, image)

    assert len(result["rows"]) == 3
    assert all(row["rankUpAnchor"] is not None for row in result["rows"])
    assert all(row["actionable"] for row in result["rows"])
    assert [row["region"]["y"] for row in result["rows"]] == sorted(
        row["region"]["y"] for row in result["rows"]
    )


@pytest.mark.parametrize("size", ((2560, 1440), (1920, 1080)))
def test_find_rank_up_quest_rows_matches_the_scaled_header_label(cv_session, size):
    """2026-11 CN builds draw the row header ~0.85x smaller than the reference."""

    _load_rank_up_quest_assets(cv_session)
    image = _rank_up_quest_fixture("scaled-header-cn.png")
    if (image.shape[1], image.shape[0]) != size:
        image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)

    result = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, image)

    assert len(result["rows"]) == 3
    assert all(row["rankUpAnchor"] is not None for row in result["rows"])
    assert all(row["actionable"] for row in result["rows"])


@pytest.mark.parametrize("size", ((2560, 1440), (1920, 1080)))
def test_find_rank_up_quest_rows_keeps_dark_rows_but_disables_them(cv_session, size):

    _load_rank_up_quest_assets(cv_session)
    image = _rank_up_quest_fixture("cn_dark.png")
    if (image.shape[1], image.shape[0]) != size:
        image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)

    result = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, image)

    assert len(result["rows"]) == 3
    assert all(not row["actionable"] for row in result["rows"])
    assert all(row["meanLuma"] < 92 for row in result["rows"])


@pytest.mark.parametrize("width_scales", [(1.0,), (0.8, 1.0, 1.2)])
@pytest.mark.parametrize("alignment,expected_x", [(None, 0.55), ("center", 0.55), ("left", 0.62)])
def test_rank_up_anchor_pair_alignment_is_independent_of_width_scales(
    cv_session,
    monkeypatch,
    width_scales,
    alignment,
    expected_x,
):

    row_config = {"anchorWidthScales": width_scales}
    if alignment is not None:
        row_config["anchorPairAlignment"] = alignment
    cv_session.settings.config = {"screens": {"RankUpQuest": {"rowDetection": row_config}}}
    image = _make_bgr_image(2560, 1440, bgr=(160, 160, 160))
    # One title shares the cost label's left edge; the other shares its center.
    rank_anchors = [
        {"x": 0.62, "y": 0.30, "w": 0.18, "h": 0.04, "score": 0.9},
        {"x": 0.55, "y": 0.30, "w": 0.18, "h": 0.04, "score": 0.9},
    ]
    cost_anchors = [
        {"x": 0.62, "y": 0.368, "w": 0.04, "h": 0.03, "score": 0.9},
    ]

    def fake_matches(_store, _image, key, _region, _threshold, **_options):
        return rank_anchors if key == cv_rows.RANK_UP_QUEST_ROW_TEMPLATE else cost_anchors

    monkeypatch.setattr(cv_rows, "_find_all_template_matches", fake_matches)
    rows = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, image)["rows"]

    assert len(rows) == 1
    assert rows[0]["actionable"] is True
    assert rows[0]["rankUpAnchor"]["x"] == pytest.approx(expected_x)


def test_find_rank_up_quest_rows_does_not_pair_anchors_from_other_rows(cv_session, monkeypatch):

    image = _make_bgr_image(2560, 1440, bgr=(160, 160, 160))
    rank_anchors = [
        {"x": 0.62, "y": 0.20, "w": 0.06, "h": 0.04, "score": 0.9},
    ]
    cost_anchors = [
        {"x": 0.62, "y": 0.40, "w": 0.04, "h": 0.03, "score": 0.9},
    ]

    def fake_matches(_store, _image, key, _region, _threshold, **_options):
        if key == cv_rows.RANK_UP_QUEST_ROW_TEMPLATE:
            return rank_anchors
        return cost_anchors

    monkeypatch.setattr(cv_rows, "_find_all_template_matches", fake_matches)
    result = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, image)

    assert len(result["rows"]) == 1
    assert result["rows"][0]["rankUpAnchor"] is None
    assert result["rows"][0]["actionable"] is False


def test_find_rank_up_quest_rows_drops_top_and_bottom_clipped_rows(cv_session, monkeypatch):

    image = _make_bgr_image(2560, 1440, bgr=(160, 160, 160))
    cost_anchors = [
        {"x": 0.62, "y": 0.15, "w": 0.04, "h": 0.03, "score": 0.9},
        {"x": 0.62, "y": 0.40, "w": 0.04, "h": 0.03, "score": 0.9},
        {"x": 0.62, "y": 0.90, "w": 0.04, "h": 0.03, "score": 0.9},
    ]

    def fake_matches(_store, _image, key, _region, _threshold, **_options):
        return [] if key == cv_rows.RANK_UP_QUEST_ROW_TEMPLATE else cost_anchors

    monkeypatch.setattr(cv_rows, "_find_all_template_matches", fake_matches)
    result = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, image)

    assert len(result["rows"]) == 1
    assert result["rows"][0]["region"]["y"] == pytest.approx(0.316)


@pytest.mark.parametrize("size", ((2560, 1440), (1920, 1080)))
def test_rank_up_quest_signature_tracks_selected_row_after_list_shift(cv_session, size, tmp_path):

    _load_rank_up_quest_assets(cv_session)
    reference_path = SCREENSHOTS / "quests/rank_up" / "cn_bright.png"
    shifted_path = SCREENSHOTS / "quests/rank_up" / "cn_shifted_after_run.png"
    reference = _rank_up_quest_fixture("cn_bright.png")
    shifted = _rank_up_quest_fixture("cn_shifted_after_run.png")
    if (shifted.shape[1], shifted.shape[0]) != size:
        shifted = cv2.resize(shifted, size, interpolation=cv2.INTER_AREA)
        current_path = tmp_path / "shifted.png"
        cv2.imwrite(str(current_path), shifted)
    else:
        current_path = shifted_path

    reference_rows = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, reference)[
        "rows"
    ]
    current_rows = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, shifted)["rows"]
    assert len(reference_rows) == 3
    assert len(current_rows) == 3

    # The task selected in the second row moves to the third visible row after
    # one quest. Match its portrait, name, and class icon instead of reusing Y.
    selected = reference_rows[1]
    weights = (0.45, 0.40, 0.15)
    scores = []
    for row in current_rows:
        score = 0.0
        for region, template_crop, weight in zip(
            row["signatureRegions"], selected["signatureRegions"], weights
        ):
            match = _handle_find_region_command(
                cv_session.frames,
                cv_session.store,
                {
                    "imagePath": str(current_path),
                    "templatePath": str(reference_path),
                    "region": region,
                    "templateCrop": template_crop,
                    # Resize the full reference frame before cropping the
                    # selected row's signature block.
                    "templateSize": {"w": size[0], "h": size[1]},
                    "threshold": 0.0,
                },
            )
            score += float(match["score"]) * weight
        scores.append(score)

    assert int(np.argmax(scores)) == 2
    assert scores[2] >= 0.70
    assert max(scores[:2]) < 0.70

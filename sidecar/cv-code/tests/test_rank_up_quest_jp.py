"""JP rank-up quest recognition against captured game screens."""

from pathlib import Path

import cv2
import mash_cv.detection.elements as cv_elements
import mash_cv.detection.screen as cv_screen
import mash_cv.quests.rows as cv_rows
import pytest
from mash_cv.commands.detection import _handle_find_region_command

DATA = Path(__file__).with_name("test_data")
RESOURCES = Path(__file__).resolve().parents[3] / "src-tauri/resources/servers"


@pytest.fixture(autouse=True)
def jp_assets(cv_session):
    cv_session.store.load_templates(str(RESOURCES / "shared/templates"), key_prefix="shared")
    cv_session.store.load_templates(str(RESOURCES / "jp/templates"), append=True)
    cv_session.store.load_templates(
        str(DATA / "templates/rank-up-quest/jp"),
        append=True,
        key_prefix="rank-up-quest",
    )
    cv_session.settings.load_config(str(RESOURCES / "shared/cv.json"))
    cv_session.settings.load_config(str(RESOURCES / "jp/cv.json"), merge=True)
    yield
    cv_session.store.templates.clear()
    cv_session.store.template_masks.clear()
    cv_session.store.static_template_keys.clear()
    cv_session.store.template_dirs.clear()
    cv_session.store.template_source_paths.clear()
    cv_session.store.templates_dir = None
    cv_session.settings.config = {"screens": {}}


def screenshot(filename, size):
    image = cv2.imread(str(DATA / "screenshots/rank-up-quest" / filename))
    assert image is not None
    return cv2.resize(image, size, interpolation=cv2.INTER_AREA)


@pytest.mark.parametrize("size", [(1920, 1080), (2560, 1440), (1280, 720)])
@pytest.mark.parametrize(
    "filename,actionable,at_top",
    [
        ("list-top-jp.png", [False, False, True], True),
        ("list-scrolled-jp.png", [True, True, False], False),
    ],
)
def test_jp_rank_up_list_detects_complete_rows_and_scroll_position(
    cv_session, size, filename, actionable, at_top
):
    image = screenshot(filename, size)
    # Use the full production screen set, as the capture command does.
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "RankUpQuest"
    rows = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, image)["rows"]
    assert [row["actionable"] for row in rows] == actionable
    assert all(row["region"]["y"] >= cv_rows.RANK_UP_QUEST_VISIBLE_TOP for row in rows)
    assert all(
        row["region"]["y"] + row["region"]["h"] <= cv_rows.RANK_UP_QUEST_VISIBLE_BOTTOM for row in rows
    )
    assert all(len(row["signatureRegions"]) == 3 for row in rows)
    assert (
        cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            image,
            "RankUpQuest",
            "scroll_start",
        )["found"]
        == at_top
    )
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service, cv_session.settings, cv_session.store, image, "RankUpQuest", "scroll_end"
    )["found"]


@pytest.mark.parametrize("size", [(1920, 1080), (2560, 1440), (1280, 720)])
@pytest.mark.parametrize("server,filename", [("jp", "list-top-jp.png"), ("cn", "bright-cn.png")])
def test_rank_up_scroll_end_detects_thumb_at_the_track_bottom(cv_session, size, server, filename):
    # Isolate the boundary probe by moving the captured thumb to the bottom.
    # This checks geometry/scaling; it is not a captured bottom-of-list sample.
    cv_session.settings.load_config(str(RESOURCES / server / "cv.json"), merge=True)
    image = screenshot(filename, (1920, 1080))
    thumb = image[139:228, 1862:1914].copy()
    image[139:884, 1862:1914] = image[400:401, 1862:1914]
    image[795:884, 1862:1914] = thumb
    image = cv2.resize(image, size, interpolation=cv2.INTER_AREA)
    assert cv_elements._find_element_by_name(
        cv_session.ocr_service, cv_session.settings, cv_session.store, image, "RankUpQuest", "scroll_end"
    )["found"]
    assert not cv_elements._find_element_by_name(
        cv_session.ocr_service, cv_session.settings, cv_session.store, image, "RankUpQuest", "scroll_start"
    )["found"]


@pytest.mark.parametrize("size", [(1920, 1080), (1280, 720)])
def test_jp_selected_quest_signature_follows_a_shifted_row(cv_session, size, tmp_path):
    reference = screenshot("list-top-jp.png", (1920, 1080))
    rows = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, reference)["rows"]
    target = rows[2]
    # Move the selected bright row to the first row's slot, including its title.
    shifted = reference.copy()
    delta = round((rows[2]["region"]["y"] - rows[0]["region"]["y"]) * 1080)
    shifted[180:400, 940:1850] = reference[180 + delta : 400 + delta, 940:1850]
    shifted[180 + delta : 400 + delta, 940:1850] = reference[180:400, 940:1850]
    shifted = cv2.resize(shifted, size, interpolation=cv2.INTER_AREA)
    reference_path = tmp_path / "reference.png"
    current_path = tmp_path / "current.png"
    cv2.imwrite(str(reference_path), reference)
    cv2.imwrite(str(current_path), shifted)
    current_rows = cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, shifted)["rows"]
    scores = []
    for row in current_rows:
        score = 0.0
        for region, crop, weight in zip(
            row["signatureRegions"], target["signatureRegions"], (0.45, 0.40, 0.15)
        ):
            result = _handle_find_region_command(
                cv_session.frames,
                cv_session.store,
                {
                    "imagePath": str(current_path),
                    "templatePath": str(reference_path),
                    "region": region,
                    "templateCrop": crop,
                    "templateSize": {"w": size[0], "h": size[1]},
                    "threshold": 0.0,
                },
            )
            score += result["score"] * weight
        scores.append(score)
    assert scores[0] >= 0.70
    assert scores[1] < 0.70
    assert scores[2] < 0.70


def test_jp_shipped_templates_are_packaged_and_recognize_quests(cv_session):
    import json

    cv_session.store.load_templates(str(RESOURCES / "jp/templates"), append=True)
    image = screenshot("list-scrolled-jp.png", (1920, 1080))
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == "RankUpQuest"
    assert [
        row["actionable"]
        for row in cv_rows._find_rank_up_quest_rows(cv_session.settings, cv_session.store, image)["rows"]
    ] == [True, True, False]
    config = json.loads((RESOURCES.parents[1] / "tauri.conf.json").read_text())
    assert "resources/servers/jp/templates/rank-up-quest/*" in config["bundle"]["resources"]

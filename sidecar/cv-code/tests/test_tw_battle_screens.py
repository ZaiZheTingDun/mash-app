"""Battle recognition on frames captured from the Traditional Chinese client."""

from pathlib import Path

import cv2
import mash_cv.battle.probes as cv_probes
import mash_cv.battle.scene as cv_scene
import mash_cv.detection.elements as cv_elements
import mash_cv.detection.screen as cv_screen
import mash_cv.support.anchors as cv_anchors
import pytest

RESOURCES = Path(__file__).resolve().parents[3] / "src-tauri/resources/servers"
FRAMES = Path(__file__).with_name("test_data") / "tw"


@pytest.fixture(autouse=True)
def taiwan_templates(cv_session, monkeypatch):
    monkeypatch.setattr(cv_session.store, "templates", {})
    monkeypatch.setattr(cv_session.store, "template_masks", {})
    monkeypatch.setattr(cv_session.store, "static_template_keys", set())
    monkeypatch.setattr(cv_session.store, "template_dirs", [])
    monkeypatch.setattr(cv_session.store, "templates_dir", None)
    monkeypatch.setattr(cv_session.store, "template_source_paths", {})
    monkeypatch.setattr(cv_session.store, "icon_color_sig", {})
    monkeypatch.setattr(cv_session.settings, "config", {})
    cv_session.store.load_templates(str(RESOURCES / "shared/templates"), key_prefix="shared")
    cv_session.store.load_templates(str(RESOURCES / "tw/templates"), append=True)
    cv_session.settings.load_config(str(RESOURCES / "shared/cv.json"))
    cv_session.settings.load_config(str(RESOURCES / "tw/cv.json"), merge=True)


@pytest.mark.parametrize("width", [1280, 1600, 1920, 2560])
@pytest.mark.parametrize(
    ("frame", "screen"),
    [
        ("support", "SupportSelect"),
        ("team2", "TeamConfirm"),
        ("team-change", "TeamChange"),
        ("battle2", "Battle"),
        ("cards2", "Attack"),
        ("settlement", "BattleResultBond"),
        ("settlement2", "BattleResultMasterLevelUp"),
        ("settlement3", "BattleResultExp"),
        ("settlement4", "BattleResultLoot"),
        ("settlement5", "BattleResultFriendRequest"),
        ("repeat", "BattleResultContinue"),
        ("ap", "APRecovery"),
    ],
)
def test_taiwan_screen_routing(cv_session, frame, screen, width):
    image = cv2.imread(str(FRAMES / f"{frame}.jpg"))
    assert image is not None
    if width != image.shape[1]:
        image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)
    assert cv_screen._detect_screen(cv_session.settings, cv_session.store, image)["screen"] == screen


@pytest.mark.parametrize("width", [1280, 1600, 1920, 2560])
def test_taiwan_friend_request_action_finds_the_apply_button(cv_session, width):
    image = cv2.imread(str(FRAMES / "settlement5.jpg"))
    assert image is not None
    if width != image.shape[1]:
        image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)
    button = cv_elements._find_element_by_name(
        cv_session.ocr_service,
        cv_session.settings,
        cv_session.store,
        image,
        "BattleResultFriendRequest",
        "friend_request",
    )
    assert button["found"]
    assert 0.70 < button["x"] < 0.79
    assert 0.82 < button["y"] < 0.89


def test_support_confirmation_buttons_anchor_multiple_taiwan_rows(cv_session):
    image = cv2.imread(str(FRAMES / "support.jpg"))
    assert image is not None
    anchors = cv_anchors._support_find_confirm_button_template_anchors(cv_session.store, image)
    assert len(anchors) == 3
    assert all(0.84 <= anchor["x"] < 0.88 for anchor in anchors)


@pytest.mark.parametrize(("frame", "scene"), [("battle1-retry", 1), ("battle2", 2)])
def test_taiwan_battle_hud_reads_the_current_and_total_waves(cv_session, frame, scene):
    image = cv2.imread(str(FRAMES / f"{frame}.jpg"))
    assert image is not None
    region = {"x": 0.587, "y": 0.0, "w": 0.160, "h": 0.062}
    assert cv_scene._read_battle_scene_legacy(cv_session.store, image, region) == {"scene": scene, "total": 2}


@pytest.mark.parametrize(
    ("frame", "has_confirmation"),
    [
        ("skill-dialog", True),
        ("battle2", False),
    ],
)
def test_taiwan_skill_confirmation(cv_session, frame, has_confirmation):
    image = cv2.imread(str(FRAMES / f"{frame}.jpg"))
    assert image is not None
    result = cv_probes._probe_skill_use_dialog(
        cv_session.store,
        image,
        "battle/dialog_skill_use",
        {"x": 0.421, "y": 0.211, "w": 0.135, "h": 0.08},
        0.8,
        {"x": 0.566, "y": 0.565, "w": 0.039, "h": 0.044},
    )
    assert result["found"] == has_confirmation
    if has_confirmation:
        assert result["meanLuma"] >= 210.0

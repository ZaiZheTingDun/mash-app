"""Battle recognition on frames captured from the Traditional Chinese client."""

from pathlib import Path

import cv2
import pytest

from mash_cv import cv


RESOURCES = Path(__file__).resolve().parents[3] / "src-tauri/resources/servers"
FRAMES = Path(__file__).with_name("test_data") / "tw"


@pytest.fixture(autouse=True)
def taiwan_templates(monkeypatch):
    monkeypatch.setattr(cv, "templates", {})
    monkeypatch.setattr(cv, "template_masks", {})
    monkeypatch.setattr(cv, "static_template_keys", set())
    monkeypatch.setattr(cv, "template_dirs", [])
    monkeypatch.setattr(cv, "templates_dir", None)
    monkeypatch.setattr(cv, "_template_source_paths", {})
    monkeypatch.setattr(cv, "_icon_color_sig", {})
    monkeypatch.setattr(cv, "config", {})
    cv._load_templates(str(RESOURCES / "shared/templates"), key_prefix="shared")
    cv._load_templates(str(RESOURCES / "tw/templates"), append=True)
    cv._load_config(str(RESOURCES / "shared/cv.json"))
    cv._load_config(str(RESOURCES / "tw/cv.json"), merge=True)


@pytest.mark.parametrize("width", [1280, 1600, 1920, 2560])
@pytest.mark.parametrize(("frame", "screen"), [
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
])
def test_taiwan_screen_routing(frame, screen, width):
    image = cv2.imread(str(FRAMES / f"{frame}.jpg"))
    assert image is not None
    if width != image.shape[1]:
        image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)
    assert cv._detect_screen(image)["screen"] == screen


@pytest.mark.parametrize("width", [1280, 1600, 1920, 2560])
def test_taiwan_friend_request_action_finds_the_apply_button(width):
    image = cv2.imread(str(FRAMES / "settlement5.jpg"))
    assert image is not None
    if width != image.shape[1]:
        image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)
    button = cv._find_element_by_name(image, "BattleResultFriendRequest", "friend_request")
    assert button["found"]
    assert 0.70 < button["x"] < 0.79
    assert 0.82 < button["y"] < 0.89


def test_support_confirmation_buttons_anchor_multiple_taiwan_rows():
    image = cv2.imread(str(FRAMES / "support.jpg"))
    assert image is not None
    anchors = cv._support_find_confirm_button_template_anchors(image)
    assert len(anchors) == 3
    assert all(0.84 <= anchor["x"] < 0.88 for anchor in anchors)


@pytest.mark.parametrize(("frame", "scene"), [("battle1-retry", 1), ("battle2", 2)])
def test_taiwan_battle_hud_reads_the_current_and_total_waves(frame, scene):
    image = cv2.imread(str(FRAMES / f"{frame}.jpg"))
    assert image is not None
    region = {"x": 0.587, "y": 0.0, "w": 0.160, "h": 0.062}
    assert cv._read_battle_scene_legacy(image, region) == {"scene": scene, "total": 2}


@pytest.mark.parametrize(("frame", "has_confirmation"), [
    ("skill-dialog", True),
    ("battle2", False),
])
def test_taiwan_skill_confirmation(frame, has_confirmation):
    image = cv2.imread(str(FRAMES / f"{frame}.jpg"))
    assert image is not None
    result = cv._probe_skill_use_dialog(
        image,
        "battle/dialog_skill_use",
        {"x": 0.421, "y": 0.211, "w": 0.135, "h": 0.08},
        0.8,
        {"x": 0.566, "y": 0.565, "w": 0.039, "h": 0.044},
    )
    assert result["found"] == has_confirmation
    if has_confirmation:
        assert result["meanLuma"] >= 210.0

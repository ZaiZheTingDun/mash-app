"""Battle recognition on frames captured from the Traditional Chinese client."""

import cv2
import mash_cv.battle.probes as cv_probes
import mash_cv.battle.scene as cv_scene
import mash_cv.detection.elements as cv_elements
import mash_cv.detection.screen as cv_screen
import mash_cv.support.anchors as cv_anchors
import pytest

from ..cv_helpers import BATTLE_SCENE_REGION, _make_bgr_image
from ..paths import DATA_DIR, SERVERS

FRAMES = DATA_DIR / "tw"


@pytest.fixture(autouse=True)
def taiwan_templates(cv_session, monkeypatch):
    monkeypatch.setattr(cv_session.store, "templates", {})
    monkeypatch.setattr(cv_session.store, "template_masks", {})
    monkeypatch.setattr(cv_session.store, "static_template_keys", set())
    monkeypatch.setattr(cv_session.store, "template_dirs", [])
    monkeypatch.setattr(cv_session.store, "template_source_paths", {})
    monkeypatch.setattr(cv_session.settings, "config", {})
    cv_session.store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")
    cv_session.store.load_templates(str(SERVERS / "tw/templates"), append=True)
    cv_session.settings.load_config(str(SERVERS / "shared/cv.json"))
    cv_session.settings.load_config(str(SERVERS / "tw/cv.json"), merge=True)


@pytest.mark.parametrize("width", [1280, 1600, 1920, 2560])
@pytest.mark.parametrize(
    ("frame", "screen"),
    [
        ("support_select", "SupportSelect"),
        ("team_confirm", "TeamConfirm"),
        ("team_change", "TeamChange"),
        ("battle_wave_2", "Battle"),
        ("command_cards", "Attack"),
        ("result_bond", "BattleResultBond"),
        ("result_master_level_up", "BattleResultMasterLevelUp"),
        ("result_exp", "BattleResultExp"),
        ("result_loot", "BattleResultLoot"),
        ("result_friend_request", "BattleResultFriendRequest"),
        ("result_continue", "BattleResultContinue"),
        ("ap_recovery", "APRecovery"),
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
    image = cv2.imread(str(FRAMES / "result_friend_request.jpg"))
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
    image = cv2.imread(str(FRAMES / "support_select.jpg"))
    assert image is not None
    anchors = cv_anchors._support_find_confirm_button_template_anchors(cv_session.store, image)
    assert len(anchors) == 3
    assert all(0.84 <= anchor["x"] < 0.88 for anchor in anchors)


@pytest.mark.parametrize(("frame", "scene"), [("battle_wave_1_retry", 1), ("battle_wave_2", 2)])
def test_taiwan_battle_hud_reads_the_current_and_total_waves(cv_session, frame, scene):
    image = cv2.imread(str(FRAMES / f"{frame}.jpg"))
    assert image is not None
    result = cv_scene._read_battle_scene_legacy(cv_session.store, image, BATTLE_SCENE_REGION)
    assert result == {"scene": scene, "total": 2}


def _taiwan_wave_frame(scene):
    # Restore the HUD crop at its original position in the 1080p stream.
    hud = cv2.imread(str(FRAMES / f"tw_battle_wave_{scene}_of_3.png"))
    assert hud is not None
    image = _make_bgr_image(1920, 1080)
    x = int(BATTLE_SCENE_REGION["x"] * image.shape[1])
    image[: hud.shape[0], x : x + hud.shape[1]] = hud
    return image


def _read_taiwan_wave(cv_session, image, width):
    if width != image.shape[1]:
        image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_CUBIC)
    return cv_scene._read_battle_scene(cv_session.digits, cv_session.store, image, BATTLE_SCENE_REGION)


@pytest.mark.parametrize("width", [1280, 1600, 1920, 2560])
@pytest.mark.parametrize("scene", [1, 2])
def test_taiwan_battle_hud_reads_three_wave_quest(cv_session, width, scene):
    image = _taiwan_wave_frame(scene)
    assert _read_taiwan_wave(cv_session, image, width) == {"scene": scene, "total": 3}


@pytest.mark.parametrize("width", [1280, 1600, 1920, 2560])
@pytest.mark.parametrize("total", range(4, 11))
def test_taiwan_wave_counter_with_turn_digits(cv_session, width, total):
    # Simulate 1/n and n/n with TURN glyphs on either side of the original slash.
    image = _taiwan_wave_frame(1)
    digits = cv2.imread(str(FRAMES / f"tw_turn_{total}.png"))
    assert digits is not None
    height, length = digits.shape[:2]
    image[18 : 18 + height, 1371 : 1371 + length] = digits
    assert _read_taiwan_wave(cv_session, image, width) == {"scene": 1, "total": total}
    image[18 : 18 + height, 1348 - length : 1348] = digits
    assert _read_taiwan_wave(cv_session, image, width) == {"scene": total, "total": total}


@pytest.mark.parametrize(
    ("frame", "has_confirmation"),
    [
        ("skill_dialog", True),
        ("battle_wave_2", False),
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

"""Attack controls, presentation and selection on actual game frames."""

import cv2
import pytest

from mash_cv.commands.battle import probe_attack_frame
from mash_cv.battle.selection import observe_selection
from mash_cv.detection.screen import _detect_screen
from ..paths import DATA_DIR, SCREENSHOTS
from .test_skill_dialogs import load_battle


ROOT = SCREENSHOTS / "battle"


def frame(session, file):
    return probe_attack_frame(session, {"imagePath": str(ROOT / file), "checkBattle": True})


def test_entrance_and_hand_submission_use_distinct_controls(cv_session):
    load_battle(cv_session, "cn")
    battle = frame(cv_session, "actions/cn_action_menu_real_capture.png")
    assert battle["attack"] and battle["menu"] and not battle["battleDialog"]
    assert not battle["returnVisible"] and not battle["badges"]
    target = frame(cv_session, "actions/cn_skill_target.jpg")
    assert target["attack"] and target["menu"] and target["battleDialog"]
    assert not target["npUnavailable"]
    first = frame(cv_session, "actions/cn_speed_1.png")
    assert first["speedOne"] and not first["speedTwo"]
    assert first["upright"] and first["returnVisible"]
    tilted = frame(cv_session, "cards/cn_command_tilted.jpg")
    assert tilted["speedTwo"] and tilted["returnVisible"] and not tilted["upright"]
    ready = frame(cv_session, "cards/cn_command_upright.jpg")
    assert ready["upright"] and ready["returnVisible"] and not ready["badges"]
    submitted = frame(cv_session, "cards/cn_order_submitted.jpg")
    assert submitted["speedTwo"] and submitted["upright"] and not submitted["returnVisible"]
    assert not submitted["playedCards"]
    for phase in ("chain", "queue"):
        playing = frame(cv_session, f"cards/cn_order_{phase}.jpg")
        assert playing["playedCards"] and not playing["returnVisible"]
        assert not playing["badges"] and not playing["upright"]


@pytest.mark.parametrize("width", (960, 1080, 1280, 1600, 1920, 2560))
def test_animated_and_settled_badges_with_np_and_command_cards(cv_session, width):
    load_battle(cv_session, "cn")

    def snapshot(file, close=False):
        source = cv2.imread(str(ROOT / file))
        img = cv2.resize(source, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)
        attack = _detect_screen(cv_session.settings, cv_session.store, img, ["Attack"])
        return observe_selection(cv_session.store, img, close, return_visible=attack["screen"] == "Attack")

    for count, label in enumerate(("one", "two", "three"), 1):
        showing = snapshot(f"cards/cn_order_{label}_growing.jpg")
        assert showing["returnVisible"] and not showing["playedCards"]
        assert showing["badges"] == [
            {"kind": "card", "slot": i, "expanding": i + 1 == count} for i in range(count)
        ]
    full = snapshot("cards/cn_order_three.jpg")
    assert full["returnVisible"] and not full["playedCards"]
    assert full["badges"] == [
        {"kind": "card", "slot": i, "expanding": False}
        for i in range(3)
    ]
    mixed = snapshot("cards/cn_order_np_then_card.png")
    assert mixed["badges"] == [
        {"kind": "card", "slot": 0, "expanding": False},
        {"kind": "np", "slot": 2, "expanding": False},
    ]
    for name in ("cn_command_crit", "cn_command_no_np", "cn_command_sleep", "cn_command_seal"):
        result = snapshot(f"cards/{name}.png" if name.endswith(("sleep", "seal")) else f"cards/{name}.jpg")
        assert not result["badges"] and not result["playedCards"]
    # These two empty hands have large gold highlights near the badge radius.
    for file in ("np/noble_phantasm.png", "np/selection_wave_1_of_2.png"):
        assert not snapshot(file)["badges"]
    for phase in ("chain", "queue"):
        assert snapshot(f"cards/cn_order_{phase}.jpg")["playedCards"]
    assert snapshot("np/cn_cannot_use_np.png", True)["npUnavailable"]
    assert not snapshot("np/cn_cannot_use_np.png")["npUnavailable"]
    assert not snapshot("actions/cn_skill_use_dialog_confirm.png", True)["npUnavailable"]


@pytest.mark.parametrize("size", [(960, 540), (1280, 720), (1600, 896), (1920, 1080), (2560, 1440)])
def test_gold_portrait_on_unselected_cards_is_not_a_badge(cv_session, size):
    load_battle(cv_session, "cn")
    source = cv2.imread(str(ROOT / "cards/cn_command_sleep_blonde.png"))
    img = cv2.resize(source, size, interpolation=cv2.INTER_AREA)
    attack = _detect_screen(cv_session.settings, cv_session.store, img, ["Attack"])
    result = observe_selection(cv_session.store, img, False, return_visible=attack["screen"] == "Attack")
    assert result["returnVisible"] and result["upright"]
    assert not result["badges"] and not result["playedCards"]


@pytest.mark.parametrize("server,file", [("jp", ROOT / "cards/jp_command.png"), ("tw", DATA_DIR / "tw/command_cards.jpg")])
def test_shared_return_on_unselected_international_hand(cv_session, server, file):
    load_battle(cv_session, server)
    result = probe_attack_frame(cv_session, {"imagePath": str(file)})
    assert result["returnVisible"] and result["upright"] and not result["badges"]
    assert not result["playedCards"] and not result["npUnavailable"]


def test_missing_speed_templates_do_not_hide_an_editable_hand(cv_session, monkeypatch):
    from mash_cv.core.templates import TemplateLoadError

    load_battle(cv_session, "cn")
    original = cv_session.store.get_template

    def without_speed(key):
        if key.startswith("battle/button_battle_speed_"):
            raise TemplateLoadError(key)
        return original(key)

    monkeypatch.setattr(cv_session.store, "get_template", without_speed)
    hand = frame(cv_session, "actions/cn_speed_1.png")
    assert hand["returnVisible"] and hand["upright"] and not hand["dialog"]
    assert hand["speedOne"] is None and hand["speedTwo"] is None


def test_newer_frame_is_required_for_progress(cv_session, monkeypatch):
    load_battle(cv_session, "cn")
    cursor = {"streamId": "s", "frameId": 10}
    newer = {"streamId": "s", "frameId": 11, "decodedAtMs": 1080}

    class Frames:
        def frame_cursor(self):
            return newer

        def is_decoder_alive(self):
            return True

        def wait_for_new_snapshot(self, after, timeout):
            if after == 10:
                return cv2.imread(str(ROOT / "cards/cn_order_three.jpg")), newer
            return None, None

    monkeypatch.setattr(cv_session.frames, "stream", Frames())
    result = probe_attack_frame(cv_session, {"after": cursor})
    assert result["frame"] == newer and len(result["badges"]) == 3
    assert probe_attack_frame(cv_session, {"after": newer}) == {"frame": None}


def test_missing_turn_model_preserves_selected_pair_and_wave(cv_session, monkeypatch):
    from ..cv_helpers import BATTLE_SCENE_REGION
    from mash_cv.commands import battle

    def missing(_img):
        raise FileNotFoundError("unavailable turn model")

    load_battle(cv_session, "cn")
    monkeypatch.setattr(battle, "_read_turn_count_model_label", missing)
    result = probe_attack_frame(cv_session, {
        "imagePath": str(ROOT / "cards/cn_order_two_growing.jpg"), "sceneRegion": BATTLE_SCENE_REGION,
    })
    assert len(result["badges"]) == 2 and result["scene"] == [1, 2] and "turn" not in result


def test_optional_entry_hud_failure_preserves_actionable_controls(cv_session, monkeypatch):
    from ..cv_helpers import BATTLE_SCENE_REGION
    from mash_cv.commands import battle
    from mash_cv.core.templates import TemplateLoadError

    def missing(*_args):
        raise TemplateLoadError("battle/text_battle_label")

    load_battle(cv_session, "cn")
    monkeypatch.setattr(battle, "_read_battle_scene", missing)
    result = probe_attack_frame(cv_session, {
        "imagePath": str(ROOT / "actions/cn_attack_button_six_enemies.png"),
        "sceneRegion": BATTLE_SCENE_REGION, "checkBattle": True,
    })
    assert result["attack"] and result["menu"] and not result["battleDialog"]
    assert "scene" not in result and "turn" not in result


def test_entry_hud_keeps_explicit_shadow_mismatches(cv_session, monkeypatch):
    from ..cv_helpers import BATTLE_SCENE_REGION
    from mash_cv.commands import battle

    mismatch = {"errorCode": "shadow_mismatch", "error": "different waves"}
    load_battle(cv_session, "cn")
    monkeypatch.setattr(battle, "_read_battle_scene", lambda *_args: mismatch)
    result = probe_attack_frame(cv_session, {
        "imagePath": str(ROOT / "actions/cn_attack_button_six_enemies.png"),
        "sceneRegion": BATTLE_SCENE_REGION, "checkBattle": True,
    })
    assert result["errorCode"] == "shadow_mismatch" and "attack" not in result

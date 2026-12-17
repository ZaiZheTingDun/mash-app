"""Battle dialog recognition against full game captures."""

import json

import cv2
import pytest

from mash_cv.commands.skill import probe_skill_frame
from mash_cv.detection.elements import _find_element_by_name

from ..paths import DATA_DIR, SCREENSHOTS, SERVERS


ACTIONS = SCREENSHOTS / "battle/actions"
SIMULATION = json.loads((DATA_DIR / "battle_simulation.json").read_text(encoding="utf-8"))


def load_battle(session, server):
    for name in ("shared", server):
        local = name != "shared"
        root = SERVERS / name
        session.store.load_templates(str(root / "templates"), append=local, key_prefix="" if local else "shared")
        assert session.settings.load_config(str(root / "cv.json"), merge=local)["ok"]


@pytest.mark.parametrize("name", SIMULATION["frames"])
def test_battle_simulation_frame(cv_session, name):
    """Keep the Rust runner's replay frames in sync with recognition on the original captures."""
    case = SIMULATION["frames"][name]
    load_battle(cv_session, case["server"])
    actual = probe_skill_frame(cv_session, {
        "imagePath": str(DATA_DIR / case["image"]),
        **SIMULATION["common"],
        **case["probe"],
    })
    expected = case["result"]
    assert actual["elements"] == expected["elements"]
    assert actual["dialog"]["found"] is expected["dialog"]["found"]
    assert actual["dialog"]["meanLuma"] == pytest.approx(expected["dialog"]["meanLuma"], abs=1)
    for key in ("masterPanel", "selection"):
        if key in case["probe"]:
            assert actual[key] is expected[key]
    if actual.get("selection"):
        assert actual["selectionSample"] == pytest.approx(expected["selectionSample"], abs=1)
    if "slot" in case["probe"]:
        assert actual["slot"] == {
            **expected["slot"], "ok": True,
            "sampleLumas": pytest.approx(expected["slot"]["sampleLumas"], abs=1),
        }


@pytest.mark.parametrize("width", [1280, 1600, 1920, 2560])
@pytest.mark.parametrize("server,filename,expected", [
    ("cn", "cn_spell_target.png", True),
    ("cn", "cn_spell_np_confirm.png", False),
    ("jp", "select.png", True),
    ("jp", "jp_order_change_confirm.png", False),
])
def test_localized_target_title(cv_session, server, filename, expected, width):
    load_battle(cv_session, server)
    image = cv2.imread(str(ACTIONS / filename))
    image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)
    for frame in (image, cv2.imdecode(cv2.imencode(".jpg", image, [cv2.IMWRITE_JPEG_QUALITY, 70])[1], 1)):
        match = _find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, frame, "Battle", "target_picker_title"
        )
        assert "error" not in match
        assert match["found"] is expected, match


@pytest.mark.parametrize("server,path,modal,swap", [
    ("cn", ACTIONS / "cn_skill_cooldown_580.jpg", False, False),
    ("jp", ACTIONS / "equipment.png", False, False),
    ("tw", DATA_DIR / "tw/battle_wave_1_retry.jpg", False, False),
    ("jp", ACTIONS / "jp_order_change_confirm.png", True, True),
    ("cn", ACTIONS / "cn_spell_target.png", True, False),
    ("jp", ACTIONS / "select.png", True, False),
    ("tw", DATA_DIR / "tw/skill_target.png", True, False),
])
def test_battle_controls_and_swap_do_not_need_the_picker_template(cv_session, server, path, modal, swap):
    load_battle(cv_session, server)
    # Simulate a missing localized PNG, including the lazy disk lookup.
    del cv_session.store.templates["battle/text_target_picker"]
    cv_session.store.template_dirs.clear()
    request = {
        "imagePath": str(path),
        "elements": ["battle_action_menu", "attack_button", "order_change_close_button",
                     "battle_dialog_close_button"],
        "dialog": SIMULATION["common"]["dialog"],
        "masterPanel": True,
    }
    result = probe_skill_frame(cv_session, request)
    assert result["elements"]["battle_dialog_close_button"] is modal
    assert result["elements"]["order_change_close_button"] is swap
    assert "target_picker_title" not in result["elements"]
    if path.name == "equipment.png":
        assert result["masterPanel"] is True
    # A picker request still returns independent evidence from the same
    # frame. Neither absence nor ownership of a picker is established.
    checked = probe_skill_frame(cv_session, {**request, "excludeSpellTarget": True})
    assert checked == {**result, "spellTarget": None}


@pytest.mark.parametrize("filename,opened", [
    ("cn_spell_np_confirm.png", True),
    ("cn_spell_target.png", True),
    ("cn_skill_use_dialog_confirm.png", True),
    ("cn_skill_use_dialog_already_used.png", True),
    ("cn_order_change_confirm.png", True),
    ("jp_order_change_confirm.png", True),
    ("select.png", True),
    ("equipment.png", False),
    ("cn_action_menu_real_capture.png", False),
    ("cn_attack_button_six_enemies.png", False),
])
def test_battle_modal_while_hud_is_visible(cv_session, filename, opened):
    load_battle(cv_session, "jp" if filename.startswith("jp_") or filename in ("select.png", "equipment.png") else "cn")
    img = cv2.imread(str(ACTIONS / filename))
    for width in (1280, 1920, 2560):
        frame = cv2.resize(img, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)

        def visible(name):
            result = _find_element_by_name(
                cv_session.ocr_service, cv_session.settings, cv_session.store, frame, "Battle", name
            )
            assert "error" not in result
            return result["found"]

        if filename in ("cn_spell_np_confirm.png", "cn_spell_target.png"):
            assert visible("attack_button") and visible("battle_action_menu")
        assert visible("battle_dialog_close_button") is opened


@pytest.mark.parametrize("filename,is_target", [
    ("cn_skill_np_choice.png", False),
    ("cn_spell_target.png", True),
])
def test_np_choice_and_target_share_close_button_but_not_title(cv_session, filename, is_target):
    load_battle(cv_session, "cn")
    result = probe_skill_frame(cv_session, {
        "imagePath": str(ACTIONS / filename),
        "elements": ["skill_target_close_button", "target_picker_title"],
        "selection": {"templateKey": "shared/battle/battle_close_button",
                      "region": {"x": .820, "y": .158, "w": .076, "h": .102}},
    })
    assert result["selection"] and result["elements"]["skill_target_close_button"]
    assert result["elements"]["target_picker_title"] is is_target

"""Distinguish the two command spells and the origin of an ally picker."""

import cv2
import pytest

from mash_cv.battle.command_spells import probe_command_spell, spell_picker_source
from mash_cv.commands.skill import probe_skill_frame

from ..paths import DATA_DIR, SCREENSHOTS
from .test_skill_dialogs import load_battle


ACTIONS = SCREENSHOTS / "battle/actions"
OPEN = {"command_spell_close_button": True, "target_picker_title": False}


@pytest.mark.parametrize("server,path,state,source", [
    ("cn", ACTIONS / "cn_spell_menu.png", "menu", None),
    ("jp", ACTIONS / "jp_spell_menu.png", "menu", None),
    ("cn", ACTIONS / "cn_spell_np_confirm.png", "npRelease", None),
    ("cn", ACTIONS / "cn_spell_restore_confirm.png", "restore", None),
    ("cn", ACTIONS / "cn_spell_target.png", "target", True),
    ("cn", ACTIONS / "cn_skill_target.jpg", "unknown", False),
    ("jp", ACTIONS / "select.png", "unknown", False),
    ("tw", DATA_DIR / "tw/skill_target.png", "unknown", False),
    ("cn", ACTIONS / "cn_skill_np_choice.png", "unknown", None),
])
def test_command_spell_stage_on_the_same_frame(cv_session, monkeypatch, server, path, state, source):
    load_battle(cv_session, server)
    cv_session.ocr_service.set_server(server)
    img = cv2.imread(str(path))
    for size in ((1280, 720), (1600, 896), (1600, 904), (1920, 1080), (2560, 1440)):
        scaled = cv2.resize(img, size, interpolation=cv2.INTER_AREA)
        encoded = cv2.imencode(".jpg", scaled, [cv2.IMWRITE_JPEG_QUALITY, 70])[1]
        for frame in (scaled, cv2.imdecode(encoded, 1)):
            monkeypatch.setattr(cv_session.frames, "load_frame", lambda _: (frame, None))
            result = probe_skill_frame(cv_session, {"commandSpell": True, "excludeSpellTarget": True})
            spell = result["commandSpell"]
            assert spell["state"] == state, (size, spell)
            assert result["spellTarget"] is source
            if state == "menu":
                assert spell["menuEnabled"] == [True, True]
            if state in ("npRelease", "restore"):
                assert spell["enabled"] is True


@pytest.mark.parametrize("row", [0, 1])
def test_one_dimmed_menu_action_does_not_authorize_its_tap(row):
    # Synthetic dimming of only one row, preserving the other action.
    img = cv2.resize(cv2.imread(str(ACTIONS / "cn_spell_menu.png")), (1440, 810))
    img[326+row*169:480+row*169, 270:1170] //= 2
    spell = probe_command_spell(img, OPEN, "CN")
    assert spell["state"] == "menu"
    assert spell["menuEnabled"][row] is False and spell["menuEnabled"][1-row] is True


def test_a_confirm_requires_its_own_name_and_enabled_button():
    img = cv2.resize(cv2.imread(str(ACTIONS / "cn_spell_restore_confirm.png")), (1440, 810))
    faded = img.copy()
    faded[440:518, 784:1110] = faded[440:518, 784:1110] * .8
    assert probe_command_spell(faded, OPEN, "CN")["enabled"] is None
    disabled = img.copy()
    disabled[440:518, 784:1110] //= 2
    assert probe_command_spell(disabled, OPEN, "CN")["enabled"] is False
    img[285:326, 600:837] = 0  # Confirmation name missing, both buttons remain.
    assert probe_command_spell(img, OPEN, "CN")["state"] == "unknown"


def test_title_and_close_button_alone_do_not_prove_a_spell_target():
    frame = cv2.resize(cv2.imread(str(ACTIONS / "cn_spell_target.png")), (1440, 810))
    target = {**OPEN, "target_picker_title": True}
    assert probe_command_spell(frame, OPEN, "CN")["state"] == "unknown"
    assert probe_command_spell(frame, {"target_picker_title": True}, "CN")["state"] == "unknown"
    assert probe_command_spell(frame, target, "XX")["state"] == "unknown"
    frame[147:189, 179:410] = 0
    assert spell_picker_source(frame) is None
    assert probe_command_spell(frame, target, "CN")["state"] == "unknown"

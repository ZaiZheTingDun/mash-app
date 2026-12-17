"""Command spell and enemy target feedback through the public probe command."""

from ..paths import SCREENSHOTS, SERVERS
from .test_contract import exchange


def test_optional_target_cues_are_independent_and_serializable():
    def probe(name, **args):
        path = SCREENSHOTS / "battle/actions" / name
        return {"cmd": "probe_skill_frame", "imagePath": str(path), **args}

    *_, legacy, menu, restore, picker, enemy, no_frame, ping = exchange(
        {"cmd": "set_server", "server": "CN"},
        {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
        {"cmd": "load_config", "path": str(SERVERS / "cn/cv.json"), "merge": True},
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates"), "append": True},
        probe("cn_spell_menu.png"),
        probe("cn_spell_menu.png", commandSpell=True, enemyTarget=True),
        probe("cn_spell_restore_confirm.png", commandSpell=True),
        probe("cn_spell_target.png", excludeSpellTarget=True),
        probe("cn_attack_button_six_enemies.png", enemyTarget=True),
        {"cmd": "probe_skill_frame", "commandSpell": True, "enemyTarget": True},
        {"cmd": "ping"},
    )
    assert legacy == {"frame": {"source": "image"}, "elements": {}}
    assert menu["commandSpell"] == {"state": "menu", "enabled": None, "menuEnabled": [True, True]}
    assert menu["enemyTarget"]["layout"] is None
    assert restore["commandSpell"]["state"] == "restore" and restore["commandSpell"]["enabled"]
    assert picker["spellTarget"] is True and "commandSpell" not in picker
    assert enemy["enemyTarget"] == {"layout": 6, "visible": [True] * 6, "wave": 1, "selected": 6}
    assert no_frame["frame"] is None and "error" in no_frame
    assert ping["ok"]


def test_missing_picker_template_keeps_unrelated_cues_and_required_template_errors():
    # Keep configured localized elements, but only load shared templates.
    image = str(SCREENSHOTS / "battle/actions/cn_spell_target.png")
    request = {"cmd": "probe_skill_frame", "imagePath": image}
    *_, unknown, required, ping = exchange(
        {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
        {"cmd": "load_config", "path": str(SERVERS / "cn/cv.json"), "merge": True},
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        {**request, "elements": ["skill_target_close_button"], "excludeSpellTarget": True,
         "commandSpell": True},
        {**request, "elements": ["battle_scene_anchor"]},
        {"cmd": "ping"},
    )
    assert unknown["elements"] == {"skill_target_close_button": True, "command_spell_close_button": True}
    assert unknown["spellTarget"] is None and unknown["commandSpell"]["state"] == "unknown"
    assert required["errorCode"] == "template_load_failed"
    assert ping["ok"]

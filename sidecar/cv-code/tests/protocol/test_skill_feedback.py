"""Exercise the optional skill icon and selection fields through the JSON-lines REPL."""

from ..paths import SCREENSHOTS, SERVERS
from .test_contract import exchange


def test_skill_feedback_extensions_are_optional_and_use_the_requested_frame():
    folder = SCREENSHOTS / "battle/actions"
    select = {
        "templateKey": "shared/battle/battle_close_button",
        "region": {"x": .829, "y": .196, "w": .077, "h": .106},
    }
    option = {**select, "kind": "SelectAddInfo", "optionCount": 2, "option": {"x": .749, "y": .584}}
    icon = {"x": .553, "y": .807}

    def probe(name, **args):
        return {"cmd": "probe_skill_frame", "imagePath": str(folder / name), **args}

    _, legacy, before, after, disabled, opening, invalid, missing, ping = exchange(
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        probe("cn_skill_text_disabled.png", selection=select),
        probe("cn_skill_cooldown_580.jpg", skillIcon=icon),
        probe("cn_skill_cooldown_690.jpg", skillIcon=icon),
        probe("cn_skill_text_disabled.png", selection=option),
        probe("cn_skill_add_info.jpg", selection=option),
        probe("cn_skill_text_disabled.png", skillIcon={"x": 4}, selection={**option, "optionCount": 1}),
        probe("cn_skill_cooldown_580.jpg", selection=option),
        {"cmd": "ping"},
    )
    assert legacy["selection"] and len(legacy["selectionSample"]) == 32
    assert "skillIcon" not in legacy and "selectionEnabled" not in legacy
    for result, state in ((before, "ready"), (after, "cooldown"), (invalid, "unknown")):
        assert result["skillIcon"]["state"] == state
        assert len(result["skillIcon"]["sample"]) == 32
        assert all(0 <= n <= 255 for n in result["skillIcon"]["sample"])
    assert disabled["selection"] and disabled["selectionEnabled"] is False
    assert opening["selection"] and opening["selectionEnabled"] is None
    assert invalid["selection"] and invalid["selectionEnabled"] is None
    assert not missing["selection"] and missing["selectionEnabled"] is None
    assert ping["ok"]

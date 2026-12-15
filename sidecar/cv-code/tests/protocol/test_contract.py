"""Black-box checks shared by the original and modular sidecar."""

import hashlib
import io
import json
import subprocess
import sys
from pathlib import Path
from types import SimpleNamespace

import cv2
import numpy as np
import pytest

from ..paths import CODE_DIR

# All image commands have a useful response even before a stream is started.
NO_FRAME = {
    "detect": {"screen": "Unknown", "score": 0.0},
    "find_element": {"found": False},
    "find_element_by_name": {"found": False},
    "find_rank_up_quest_rows": {"rows": []},
    "find_interlude_rows": {},
    "read_region_luma": {"ok": False, "meanLuma": 0.0},
    "probe_order_change_selection": {"selected": False, "sampleLumas": []},
    "probe_ap_recovery": {"frame": None},
    "probe_skill_frame": {"frame": None},
    "probe_skill_use_dialog": {"found": False, "score": 0.0},
    "read_battle_scene": {"scene": None, "total": None},
    "find_command_cards": {"cards": []},
    "probe_attack_frame": {"frame": None},
    "find_noble_phantasms": {"slots": []},
    "find_supports": {"supports": []},
    "ocr_region": {"fragments": [], "fullText": ""},
    "read_bond_level_up": {"ok": False, "reason": "frame_unavailable"},
    "read_level_digits": {"found": False, "current": None, "max": None},
    "verify_team_slots": {},
    "recognize_owned_grand_ce": {},
    "verify_support_ce": {"passed": False, "score": 0.0},
    "find_region": {"found": False},
    "find_item_grid": {"found": False},
    "find_enhancement_servant_grid": {"found": False},
    "read_craft_essence_grid": {"found": False},
    "read_craft_essence_main_target": {"found": False},
}


def exchange(*commands):
    lines = [cmd if isinstance(cmd, str) else json.dumps(cmd) for cmd in commands]
    proc = subprocess.run(
        [sys.executable, "-m", "mash_cv"],
        cwd=CODE_DIR,
        input="\n".join([*lines, '{"cmd":"quit"}', '{"cmd":"ping"}', ""]),
        text=True,
        capture_output=True,
        timeout=30,
        check=True,
    )
    replies = list(map(json.loads, proc.stdout.splitlines()))
    assert len(replies) == len(commands)
    return replies


def test_frame_errors_preserve_request_and_command_specific_results():
    replies = exchange(*({"id": i, "cmd": cmd} for i, cmd in enumerate(NO_FRAME)))
    for i, (cmd, reply) in enumerate(zip(NO_FRAME, replies, strict=True)):
        assert reply["id"] == i
        assert "no frame available" in reply["error"]
        assert {k: reply[k] for k in NO_FRAME[cmd]} == NO_FRAME[cmd]
    support = replies[list(NO_FRAME).index("find_supports")]["diagnostics"]
    assert support["requireNpMatch"] is False
    assert Path(support["cvFile"]).name == "cv.py"
    entry = CODE_DIR / "mash_cv" / "cv.py"
    assert Path(support["cvFile"]).samefile(entry)
    assert support["cvFingerprint"] == hashlib.sha256(entry.read_bytes()).hexdigest()[:12]


def test_bad_input_and_stream_failures_leave_repl_available():
    invalid, unknown, start, touch, frame, stop, ping = exchange(
        "{",
        {"cmd": "missing", "id": 8},
        {"cmd": "start_stream"},
        {"cmd": "scrcpy_touch"},
        {"cmd": "get_frame"},
        {"cmd": "stop_stream"},
        {"cmd": "ping"},
    )
    assert invalid["error"].startswith("invalid JSON:")
    assert unknown == {"id": 8, "error": "unknown command: missing"}
    assert start == {"ok": False, "error": "missing 'jarPath'"}
    assert touch == frame == {"ok": False, "error": "stream not started"}
    assert stop == {"ok": True, "running": False}
    assert ping == {"ok": True, "recognitionDiagnosticsVersion": 1}


def test_session_configuration_and_reload(tmp_path):
    image = tmp_path / "tile.png"
    assert cv2.imwrite(str(image), np.full((16, 16, 3), 130, np.uint8))
    config = tmp_path / "cv.json"
    config.write_text('{"screens":{}}', encoding="utf-8")
    replies = exchange(
        {"cmd": "load_config", "path": str(config)},
        {"cmd": "load_templates", "dir": str(tmp_path), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(tmp_path), "append": True},
        {"cmd": "set_server", "server": "CN"},
        {"cmd": "set_server", "server": "cn"},
        {"cmd": "set_server", "server": "unrecognized"},
        {"cmd": "set_digit_recognition_mode", "mode": "disabled"},
        {"cmd": "set_sequence_recognition_mode", "mode": "disabled"},
        {"cmd": "configure_recognition_diagnostics"},
        {"cmd": "get_recognition_diagnostics"},
        {"cmd": "release_ocr"},
        {"cmd": "read_region_luma", "imagePath": str(image)},
        {"cmd": "load_templates", "dir": str(tmp_path / "missing"), "id": 12},
        {"cmd": "ping", "id": 13},
    )
    assert replies[0] == {"ok": True, "screens": 0}
    assert replies[1]["keyPrefix"] == "shared/"
    assert replies[2] == {"ok": True, "count": 1, "append": True}
    assert [r["ocrReset"] for r in replies[3:6]] == [True, False, True]
    assert replies[5]["server"] == "JP"
    assert replies[6] == replies[7] == {"ok": True, "mode": "disabled"}
    assert replies[8]["ok"] and "error" not in replies[9]
    assert replies[10] == {"ok": True, "released": False}
    assert replies[11]["meanLuma"] == 130
    assert replies[12]["errorCode"] == "template_load_failed" and replies[12]["id"] == 12
    assert replies[13]["ok"] and replies[13]["id"] == 13


def test_release_ocr_keeps_frame_and_templates(cv_session, monkeypatch):

    frame = np.ones((4, 4, 3), np.uint8)

    class Stream:
        def wait_for_frame(self, timeout):
            return frame

    monkeypatch.setattr(cv_session.frames, "stream", Stream())
    monkeypatch.setitem(cv_session.store.templates, "example", frame)
    first = cv_session.ocr_service.get_ocr()
    assert cv_session.ocr_service.get_ocr() is first
    assert cv_session.ocr_service.release_ocr()["released"]
    assert cv_session.frames.load_frame({})[0] is frame
    assert cv_session.store.get_template("example") is frame
    assert cv_session.ocr_service.get_ocr() is not first
    cv_session.ocr_service.release_ocr()


@pytest.mark.parametrize("wire", ["", '{"cmd":"quit"}\n{"cmd":"ping"}\n'])
def test_exit_releases_stream_and_worker_without_reply(cv_session, monkeypatch, capsys, wire):
    from mash_cv import cv

    closed = []
    cv_session.frames.stream = SimpleNamespace(stop=lambda: closed.append("stream"))
    cv_session.ocr_service.ocr_engine = SimpleNamespace(close=lambda reason: closed.append("worker"))
    monkeypatch.delenv("MASH_CV_PROCESS_MODE", raising=False)
    monkeypatch.setattr(cv, "CvSession", lambda: cv_session)
    monkeypatch.setattr(cv, "configure_stdio", lambda: None)
    monkeypatch.setattr(sys, "stdin", io.StringIO(wire))
    cv.main()
    assert sorted(closed) == ["stream", "worker"]
    assert capsys.readouterr().out == ""


def test_skill_frame_groups_dialog_and_elements_without_inventing_negative_results():
    from ..paths import CN_TEMPLATES, SCREENSHOTS

    _, result = exchange(
        {"cmd": "load_templates", "dir": CN_TEMPLATES},
        {"cmd": "probe_skill_frame", "capture": True, "elements": ["missing"],
         "imagePath": str(SCREENSHOTS / "battle/actions/cn_skill_use_dialog_confirm.png"),
         "dialog": {"templateKey": "battle/dialog_skill_use",
                    "dialogRegion": {"x": 0.421, "y": 0.211, "w": 0.135, "h": 0.08},
                    "confirmRegion": {"x": 0.566, "y": 0.565, "w": 0.039, "h": 0.044}}},
    )
    assert result["frame"]["source"] == "image"
    assert result["dialog"]["found"] and result["dialog"]["meanLuma"] > 210
    assert result["elements"] == {}
    assert result["jpegB64"]


def test_skill_frame_waits_for_new_pixels_and_handles_stream_restart(cv_session, monkeypatch):
    from mash_cv.commands import skill

    pixels = np.zeros((32, 32, 3), dtype=np.uint8)
    cursor = {"streamId": "live", "frameId": 10}
    reads = []

    def match(*args):
        reads.append(args[3])
        return {"found": args[-1] == "attack_button"}

    def wait(frame_id, timeout):
        assert timeout > 0
        return (None, None) if frame_id == 10 else (pixels, cursor)

    monkeypatch.setattr(skill, "_find_element_by_name", match)
    cv_session.frames.stream = SimpleNamespace(
        frame_cursor=lambda: cursor, wait_for_new_snapshot=wait, is_decoder_alive=lambda: True,
        get_latest_snapshot=lambda: (pixels, cursor), stop=lambda: None,
    )
    probe = skill.probe_skill_frame
    assert probe(cv_session, {"cursorOnly": True}) == {"frame": cursor}
    cmd = {"elements": ["battle_action_menu", "attack_button"], "after": cursor}
    assert probe(cv_session, cmd) == {"frame": None}
    assert not reads
    for after in ({"streamId": "live", "frameId": 9}, {"streamId": "previous", "frameId": 200}):
        result = probe(cv_session, {**cmd, "after": after})
        assert result["frame"] == cursor
        assert result["elements"] == {"battle_action_menu": False, "attack_button": True}
    assert len(reads) == 4 and all(image is pixels for image in reads)


def test_skill_frame_reports_panel_selection_and_order_change_cues():
    from ..paths import SCREENSHOTS, SERVERS

    shared = SERVERS / "shared"
    folder = SCREENSHOTS / "battle/actions"
    _, _, panel, target, order = exchange(
        {"cmd": "load_config", "path": str(shared / "cv.json")},
        {"cmd": "load_templates", "dir": str(shared / "templates"), "keyPrefix": "shared"},
        {"cmd": "probe_skill_frame", "masterPanel": True, "imagePath": str(folder / "equipment.png")},
        {"cmd": "probe_skill_frame", "imagePath": str(folder / "select.png"),
         "selection": {"templateKey": "shared/battle/battle_close_button",
                       "region": {"x": .822, "y": .161, "w": .074, "h": .1}}},
        {"cmd": "probe_skill_frame", "imagePath": str(folder / "jp_order_change_confirm.png"),
         "elements": ["order_change_close_button"], "slot": {"x": .264, "y": 368 / 1440}},
    )
    assert panel["masterPanel"] is True
    assert target["selection"] is True and len(target["selectionSample"]) == 32
    assert order["elements"]["order_change_close_button"] is True and order["slot"]["selected"] is True
    assert "frontSelected" not in order["slot"] and "confirmEnabled" not in order["slot"]


def test_order_change_final_frame_includes_both_configured_slots_and_button():
    from ..paths import SCREENSHOTS, SERVERS

    def request(name, front, back):
        def position(index):
            return {"x": (274 + 400 * (index - 1)) / 2560, "y": 368 / 1440}

        return {"cmd": "probe_skill_frame", "imagePath": str(SCREENSHOTS / "battle/actions" / name),
                "elements": ["order_change_close_button"],
                "slot": position(back), "frontSlot": position(front)}

    shared = SERVERS / "shared"
    _, _, ready, back_only, wrong_front, wrong_back, missing = exchange(
        {"cmd": "load_config", "path": str(shared / "cv.json")},
        {"cmd": "load_templates", "dir": str(shared / "templates"), "keyPrefix": "shared"},
        request("cn_order_change_confirm.png", 2, 4),
        request("cn_order_change_back_only.png", 2, 5),
        request("jp_order_change_confirm.png", 1, 4),
        request("jp_order_change_confirm_current.png", 1, 5),
        request("cn_order_change_confirm.png", 9, 4),
    )
    for result, front, back, enabled in (
        (ready, True, True, True),
        (back_only, False, True, False),
        (wrong_front, False, True, True),
        (wrong_back, True, False, True),
    ):
        assert result["elements"]["order_change_close_button"]
        assert result["slot"]["frontSelected"] is front
        assert result["slot"]["selected"] is back
        assert result["slot"]["confirmEnabled"] is enabled
    assert "frontSelected" not in missing["slot"]


def test_command_confirmation_and_target_share_only_the_close_button():
    from ..paths import SCREENSHOTS, SERVERS

    folder = SCREENSHOTS / "battle/actions"
    buttons = ["skill_target_close_button", "command_spell_close_button"]
    *_, confirm, target = exchange(
        {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
        {"cmd": "load_config", "path": str(SERVERS / "cn/cv.json"), "merge": True},
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates"), "append": True},
        *({"cmd": "probe_skill_frame", "imagePath": str(folder / name),
           "elements": [*buttons, "target_picker_title"]}
          for name in ("cn_spell_np_confirm.png", "cn_spell_target.png")),
    )
    for button in buttons:
        assert confirm["elements"][button] and target["elements"][button]
    assert not confirm["elements"]["target_picker_title"]
    assert target["elements"]["target_picker_title"]


def test_attack_probe_returns_slots_and_np_dialog_separately():
    from ..cv_helpers import BATTLE_SCENE_REGION
    from ..paths import SCREENSHOTS, SERVERS

    def request(file, check_battle):
        return {
            "cmd": "probe_attack_frame", "imagePath": str(SCREENSHOTS / "battle" / file),
            "sceneRegion": BATTLE_SCENE_REGION, "checkBattle": check_battle,
        }

    *_, entry, target, mixed, blocked = exchange(
        {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
        {"cmd": "load_config", "path": str(SERVERS / "cn/cv.json"), "merge": True},
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates"), "append": True},
        request("actions/cn_attack_button_six_enemies.png", True),
        request("actions/cn_skill_target.jpg", True),
        request("cards/cn_order_np_then_card.png", False),
        {"cmd": "probe_attack_frame", "imagePath": str(SCREENSHOTS / "battle/np/cn_cannot_use_np.png")},
    )
    # The right NP hides TURN on this hand, but not on the Battle frame.
    assert entry["attack"] and entry["menu"] and not entry["battleDialog"]
    assert entry["scene"] == [1, 1] and entry["turn"] == 1 and "exitScreen" not in entry
    assert target["battleDialog"] and "scene" not in target
    assert mixed["scene"] == [1, 1] and "turn" not in mixed
    assert mixed["frame"] is None and mixed["speedTwo"] and "menu" not in mixed
    assert mixed["badges"] == [
        {"kind": "card", "slot": 0, "expanding": False},
        {"kind": "np", "slot": 2, "expanding": False},
    ]
    assert not mixed["npUnavailable"] and not mixed["dialog"]
    assert blocked["npUnavailable"] and blocked["dialog"] and not blocked["badges"]


def test_attack_probe_only_reports_progress_on_exit_from_the_hand():
    from ..cv_helpers import BATTLE_SCENE_REGION
    from ..paths import SCREENSHOTS, SERVERS

    def request(file):
        return {
            "cmd": "probe_attack_frame", "imagePath": str(SCREENSHOTS / file),
            "sceneRegion": BATTLE_SCENE_REGION, "checkBattle": True,
            "exitScreens": ["Battle", "BattleResultBondLevelUp", "Attack"],
        }

    *_, before, battle, result, dialog = exchange(
        {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
        {"cmd": "load_config", "path": str(SERVERS / "cn/cv.json"), "merge": True},
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates"), "append": True},
        request("battle/cards/cn_order_two_growing.jpg"),
        request("battle/np/cn_gauge_100_100_200.png"),
        request("battle_result/cn_bond_level_up.jpg"),
        request("battle/np/cn_cannot_use_np.png"),
    )
    assert before["scene"] == [1, 2] and before["turn"] == 1 and "exitScreen" not in before
    assert battle["exitScreen"] == "Battle" and battle["scene"] == [3, 3] and battle["turn"] == 4
    assert result["exitScreen"] == "BattleResultBondLevelUp" and "scene" not in result
    assert "exitScreen" not in dialog and "scene" not in dialog

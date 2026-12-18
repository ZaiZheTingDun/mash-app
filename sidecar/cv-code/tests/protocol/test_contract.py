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

from ..paths import CODE_DIR, SCREENSHOTS, SERVERS

# All image commands have a useful response even before a stream is started.
NO_FRAME = {
    "detect": {"screen": "Unknown", "score": 0.0},
    "find_element": {"found": False},
    "find_element_by_name": {"found": False},
    "find_rank_up_quest_rows": {"rows": []},
    "find_interlude_rows": {},
    "read_friend_inventory": {},
    "read_region_luma": {"ok": False, "meanLuma": 0.0},
    "probe_order_change_selection": {"selected": False, "sampleLumas": []},
    "probe_skill_use_dialog": {"found": False, "score": 0.0},
    "read_battle_scene": {"scene": None, "total": None},
    "find_command_cards": {"cards": []},
    "find_noble_phantasms": {"slots": []},
    "find_skill_targets": {},
    "find_skill_slots": {"slots": [], "candidates": []},
    "find_supports": {"supports": []},
    "ocr_region": {"fragments": [], "fullText": ""},
    "probe_template": {"found": False, "score": 0.0},
    "recognize_strips": {"texts": []},
    "read_bond_level_up": {"ok": False, "reason": "frame_unavailable"},
    "read_level_digits": {"found": False, "current": None, "max": None},
    "read_enhancement_current_level": {"found": False, "current": None, "text": ""},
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


def test_probe_and_reliability_commands_keep_defaults_and_response_fields(tmp_path):
    patch = np.tile(np.arange(20, dtype=np.uint8) * 12, (20, 1))
    template_dir = tmp_path / "templates"
    template_dir.mkdir()
    assert cv2.imwrite(str(template_dir / "probe.png"), patch)
    image = np.zeros((200, 200, 3), dtype=np.uint8)
    image[80:100, 40:60] = cv2.merge([patch, patch, patch])
    image_path = tmp_path / "frame.png"
    assert cv2.imwrite(str(image_path), image)
    skill_image = np.zeros((200, 200, 3), dtype=np.uint8)
    skill_image[150:152, :] = 255
    skill_path = tmp_path / "skills.png"
    assert cv2.imwrite(str(skill_path), skill_image)

    replies = exchange(
        {"cmd": "load_templates", "dir": str(template_dir)},
        {
            "cmd": "probe_template",
            "imagePath": str(image_path),
            "templateKey": "probe",
            "region": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
            "threshold": 0.8,
        },
        {
            "cmd": "find_skill_slots",
            "imagePath": str(skill_path),
            "points": [{"x": 0.25, "y": 0.45}],
        },
        {"cmd": "recognize_strips", "imagePath": str(image_path), "regions": []},
        {"cmd": "find_skill_targets", "imagePath": str(image_path)},
    )
    loaded, probe, slots, strips, targets = replies
    assert loaded == {"ok": True, "count": 1}
    assert probe["found"] is True
    assert probe["score"] > 0.99
    assert probe["x"] == pytest.approx(0.25, abs=0.01)
    assert probe["y"] == pytest.approx(0.45, abs=0.01)
    assert slots["slots"][0]["present"] is True
    assert slots["slots"][0]["index"] == 0
    assert strips == {"texts": []}
    assert targets == {"targets": []}


def test_friend_inventory_uses_loaded_templates_and_requested_frame():
    frame = SCREENSHOTS / "friend_point_summon" / "inventory_sale_ten.jpg"
    loaded, result = exchange(
        {"cmd": "load_templates", "dir": str(SERVERS / "cn" / "templates")},
        {"cmd": "read_friend_inventory", "imagePath": str(frame), "id": 42},
    )
    assert loaded["ok"]
    assert result["id"] == 42
    assert result["page"] == "sale"
    assert result["selected"] and not result["clear"]


def test_ce_grid_reports_current_target_even_without_neighbouring_bars(tmp_path):
    frame = cv2.imread(str(SCREENSHOTS / "enhancement/craft_essence/select_ce_with_existing_target.png"))
    # Keep only the selected, locked 44/50 card. All other slots are empty.
    frame[484:, :] = 0
    frame[:, 304:] = 0
    path = tmp_path / "single_ce.png"
    assert cv2.imwrite(str(path), frame)
    *_, result = exchange(
        {"cmd": "set_server", "server": "CN"},
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates"), "append": True},
        {
            "cmd": "read_craft_essence_grid", "imagePath": str(path), "id": 42,
            "anchorTemplateKey": "enhancement_ce/item_ce_bar_bronze", "anchorTemplateReferenceWidth": 1920,
        },
    )
    assert result["id"] == 42 and result["found"]
    (target,) = result["cells"]
    assert target["currentTarget"] and target["locked"]
    assert (target["level"], target["levelCap"]) == (44, 50)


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


def test_native_commands_reject_bad_targets_without_starting_android():
    start, snapshot, unknown, touch, ping = exchange(
        {"id": 21, "cmd": "start_mumu_stream", "source": "scrcpy", "jarPath": __file__},
        {"id": 22, "cmd": "mumu_snapshot"},
        {"id": 23, "cmd": "start_stream", "source": "other"},
        {"id": 24, "cmd": "touch"},
        {"id": 25, "cmd": "ping"},
    )
    assert start["id"] == 21 and not start["ok"] and "MuMu" in start["error"]
    assert snapshot["id"] == 22 and not snapshot["ok"] and "MuMu" in snapshot["error"]
    assert "unsupported stream source" in unknown["error"]
    assert touch["error"] == "stream not started"
    assert ping["ok"]

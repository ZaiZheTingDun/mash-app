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

from ..paths import CODE_DIR, SCREENSHOTS, SERVERS, SUPPORT_FIXTURES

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
    "find_supports": {"supports": []},
    "ocr_region": {"fragments": [], "fullText": ""},
    "read_bond_level_up": {"ok": False, "reason": "frame_unavailable"},
    "read_bond_columns": {"columns": []},
    "read_bond_limit_page": {"page": "other"},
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


def test_find_supports_only_rejects_clear_competing_faces(tmp_path):
    screenshot = SUPPORT_FIXTURES / "cn_skill_levels_6_10_6.png"
    image = cv2.imread(str(screenshot))
    # Construct two face templates from the visible part of each 1080p row.
    first, second = [tmp_path / f"助战头像_{i}.png" for i in range(2)]
    for path, top in [(first, 300), (second, 600)]:
        face = np.zeros((236, 236, 3), np.uint8)
        face[:189] = image[top:top + 189, 77:313]
        path.write_bytes(cv2.imencode(".png", face)[1].tobytes())
    # Give both portraits the same name and NP, as on the two short-name BBs.
    image[680:850, 500:1230] = image[380:550, 500:1230]
    same_text = tmp_path / "shared_labels.png"
    same_text.write_bytes(cv2.imencode(".png", image)[1].tobytes())
    image = cv2.imread(str(screenshot))
    image[380:550, 500:1230] = (170, 140, 110)
    missed = tmp_path / "missing_labels.png"
    missed.write_bytes(cv2.imencode(".png", image)[1].tobytes())
    incompatible = tmp_path / "face_16bit.png"
    incompatible.write_bytes(cv2.imencode(".png", face.astype(np.uint16))[1].tobytes())
    cmd = {
        "cmd": "find_supports", "imagePath": str(screenshot),
        "expectedName": "哈贝特洛特", "expectedNpNames": ["为你纺织的时光之轮"], "requireNpMatch": True,
    }
    first, second = str(first), str(second)
    competing = {"expected": [second], "excluded": [first]}
    own = {"expected": [first], "excluded": [second]}
    without_text = {**cmd, "imagePath": str(missed)}
    target = {"expected": [first], "excluded": [], "competitorSizes": []}
    variant = {"names": [], "excludedNames": [], "npNames": cmd["expectedNpNames"], "excludedNpNames": []}
    replies = exchange(
        {"cmd": "set_server", "server": "CN"},
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates"), "append": True},
        cmd,
        {**cmd, "supportFaces": competing},
        {**cmd, "supportFaces": competing, "supportFullListOcrFallback": True},
        {**cmd, "supportFaces": {"expected": [second, first], "excluded": [second]}},
        {**cmd, "supportFaces": {"expected": [first], "excluded": [first]}},
        {**cmd, "supportFaces": {"expected": [str(tmp_path / "missing.png")], "excluded": [first]}},
        {**cmd, "supportFaces": {"expected": [str(incompatible)], "excluded": [first]}},
        {**cmd, "imagePath": str(same_text), "supportFaces": competing},
        {**without_text, "supportFaces": own},
        {**without_text, "supportFaces": {**own, "sharedLabels": True}, "includeSupportDetails": True},
        {**without_text, "supportFaces": target},
        {**without_text, "supportFaces": {**target, "variant": variant}},
        {**without_text, "supportFaces": {**target, "competitorSizes": [0]}},
        {**cmd, "supportFaces": {**target, "variant": variant}},
        {"cmd": "find_supports", "imagePath": str(screenshot), "matchAnyServant": True},
    )
    ordinary, wrong, retry, correct, tied, missing, unreadable, mixed, distinct, shared = replies[3:13]
    direct, no_form, no_rival, confirmed, any_servant = replies[13:]
    assert len(ordinary["supports"]) == 1
    assert wrong["supports"] == retry["supports"] == []
    assert "error" not in retry
    for reply in [correct, tied, missing, unreadable]:
        assert reply["supports"] == ordinary["supports"]
    assert len(mixed["diagnostics"]["nameCandidates"]) == 2
    selected, = mixed["supports"]
    assert selected["tap"]["y"] > .6
    assert distinct["supports"] == []
    recovered, = shared["supports"]
    assert recovered["scoreAnchor"] == ordinary["supports"][0]["scoreAnchor"]
    assert recovered["skillLevels"] == [6, 10, 6]
    assert recovered["npLevel"] is None
    portrait, = direct["supports"]
    assert portrait["scoreAnchor"] == recovered["scoreAnchor"]
    assert portrait["nameText"] == portrait["npText"] == ""
    assert portrait["nameScore"] == portrait["npScore"] == 0
    assert not direct["diagnostics"]["nameOnlyFallback"]
    assert no_form["supports"] == no_rival["supports"] == []
    assert confirmed["supports"] == ordinary["supports"]
    assert len(any_servant["supports"]) == len(any_servant["diagnostics"]["confirmButtonAnchors"]) >= 2


@pytest.mark.parametrize(
    ("capture", "expected", "mean_range"),
    [
        ("battle_result/cn_bond_level_up_10.jpg", "Unknown", (74, 85)),
        ("battle/scene/cn_wave_counter.png", "Battle", (138, 152)),
    ],
)
def test_battle_diagnostics_preserve_template_score_and_explain_luma_decision(
    capture, expected, mean_range
):
    detect = {"cmd": "detect", "screenNames": ["Battle"], "imagePath": str(SCREENSHOTS / capture)}
    _, _, original, _, plain, recorded, report = exchange(
        {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
        {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates")},
        detect,
        {"cmd": "load_config", "path": str(SERVERS / "cn/cv.json"), "merge": True},
        detect,
        {**detect, "diagnostics": True},
        {"cmd": "get_recognition_diagnostics"},
    )
    assert original["screen"] == "Battle"
    assert recorded == plain
    assert recorded["screen"] == expected
    probe = report["samples"][-1]["candidates"][0]["probes"][0]
    assert probe["score"] == pytest.approx(original["score"])
    assert probe["threshold"] == 0.8
    assert mean_range[0] < probe["meanLuma"] < mean_range[1]
    assert probe["minMeanLuma"] == 120
    assert probe["passed"] == (expected == "Battle")
    assert probe["reason"] == ("label_luma_below_threshold" if expected == "Unknown" else None)


def test_master_skill_reports_the_same_missing_dialog_template_as_the_standard_probe():
    dialog = {
        "cmd": "probe_skill_use_dialog", "templateKey": "battle/dialog_skill_use",
        "imagePath": str(SCREENSHOTS / "battle/actions/equipment.png"),
    }
    _, _, original, master = exchange(
        {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        dialog,
        {**dialog, "masterSkill": True, "id": 12},
    )
    assert master == {**original, "id": 12}
    assert master["errorCode"] == "template_load_failed"
    assert master["templateKey"] == dialog["templateKey"]


def test_master_skill_extends_the_dialog_probe_only_on_request():
    actions = SCREENSHOTS / "battle/actions"
    dialog = {
        "cmd": "probe_skill_use_dialog", "templateKey": "battle/dialog_skill_use",
        "dialogRegion": {"x": .421, "y": .211, "w": .135, "h": .08},
        "confirmRegion": {"x": .566, "y": .565, "w": .039, "h": .044},
        "imagePath": str(actions / "cn_skill_use_dialog_confirm.png"),
    }
    master = {**dialog, "masterSkill": True}
    no_frame, _, config, _, missing, _, original, checked, target, swap = exchange(
        {"cmd": "probe_skill_use_dialog", "masterSkill": True},
        {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
        {"cmd": "load_config", "path": str(SERVERS / "cn/cv.json"), "merge": True},
        {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates")},
        master,
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared", "append": True},
        dialog,
        {**master, "id": 13},
        {**master, "imagePath": str(actions / "select.png")},
        {**master, "imagePath": str(actions / "cn_order_change_confirm.png")},
    )
    assert "no frame" in no_frame["error"] and "masterPanel" not in no_frame
    assert config["ok"] and config["merge"]
    assert missing["target"] is None and missing["dialog"]["found"]
    assert original["found"] and "masterPanel" not in original
    assert checked["id"] == 13 and checked["dialog"] == original
    assert not {"streamId", "frameId"}.intersection(checked)
    assert target["target"] and not target["orderChange"]
    assert swap["orderChange"] and not swap["target"]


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


def test_touko_np_follows_loaded_template_and_requested_zero_slots(tmp_path):
    probe = {"cmd": "find_touko_np", "zeroNpSlots": [0, 1, 2]}
    frame = {"imagePath": str(SCREENSHOTS / "battle/np/jp_touko_zero_np.png")}
    missing, _, no_frame, default, match, _, other, _, cleared = exchange(
        probe,
        {"cmd": "load_templates", "dir": str(SERVERS / "jp/templates")},
        probe,
        {"cmd": "find_touko_np", **frame},
        {**probe, **frame},
        {"cmd": "set_server", "server": "CN"},
        {**probe, **frame},
        {"cmd": "load_templates", "dir": str(tmp_path)},
        {**probe, **frame},
    )
    for skipped in (missing, default, cleared):
        assert skipped["slots"] == [] and "error" not in skipped
    assert no_frame["slots"] == [] and "no frame available" in no_frame["error"]
    assert match["slots"] == other["slots"] == [2]

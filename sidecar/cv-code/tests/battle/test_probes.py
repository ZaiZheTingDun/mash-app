from unittest.mock import Mock

import cv2
import mash_cv.battle.probes as cv_probes
import mash_cv.detection.elements as cv_elements
import pytest
from mash_cv.commands.detection import probe_skill_use_dialog
from mash_cv.streaming.mumu import MumuStream
from mash_cv.streaming.stream import ScrcpyStream

from ..cv_helpers import _make_bgr_image
from ..paths import DATA_DIR, SCREENSHOTS, SERVERS


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
def test_order_change_selection_probe_uses_glow_points_without_templates(width):
    fixture = SCREENSHOTS / "battle/actions/jp_order_change_confirm.png"
    img = cv2.imread(str(fixture))
    assert img is not None
    if width != img.shape[1]:
        img = cv2.resize(img, (width, round(img.shape[0] * width / img.shape[1])))

    slot_xs = (0.107, 0.264, 0.420, 0.576, 0.732, 0.888)
    expected = (False, True, False, True, False, False)
    for slot_x, selected in zip(slot_xs, expected):
        result = cv_probes._probe_order_change_selection(img, slot_x)
        assert result["ok"] is True
        assert result["selected"] is selected, (slot_x, result)
        assert len(result["sampleLumas"]) == 1
        assert result["brightCount"] == (1 if selected else 0)


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
def test_order_change_selection_probe_supports_cn_marker_layout(width):
    fixture = SCREENSHOTS / "battle/actions/cn_order_change_confirm.png"
    img = cv2.imread(str(fixture))
    assert img is not None
    if width != img.shape[1]:
        img = cv2.resize(img, (width, round(img.shape[0] * width / img.shape[1])))

    slot_xs = (0.107, 0.264, 0.420, 0.576, 0.732, 0.888)
    expected = (False, True, False, True, False, False)
    for slot_x, selected in zip(slot_xs, expected):
        result = cv_probes._probe_order_change_selection(img, slot_x, server="CN")
        assert result["ok"] is True
        assert result["selected"] is selected, (slot_x, result)
        assert len(result["sampleLumas"]) == 1
        assert result["brightCount"] == (1 if selected else 0)


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
def test_order_change_selection_probe_matches_current_jp_capture(width):
    fixture = (
        SCREENSHOTS / "battle/actions/jp_order_change_confirm_current.png"
    )
    img = cv2.imread(str(fixture))
    assert img is not None
    if width != img.shape[1]:
        img = cv2.resize(img, (width, round(img.shape[0] * width / img.shape[1])))

    slot_xs = (0.107, 0.264, 0.420, 0.576, 0.732, 0.888)
    expected = (True, False, False, True, False, False)
    for slot_x, selected in zip(slot_xs, expected):
        result = cv_probes._probe_order_change_selection(img, slot_x, server="JP")
        assert result["ok"] is True
        assert result["selected"] is selected, (slot_x, result)
        assert len(result["sampleLumas"]) == 1
        assert result["brightCount"] == (1 if selected else 0)


@pytest.mark.parametrize(
    ("filename", "attack", "target"),
    [
        ("jp_attack_obscured_896.png", False, False),
        ("jp_attack_clear_904.png", True, False),
        ("jp_skill_target_896.png", False, True),
    ],
)
def test_jp_actionable_battle_hud_respects_overlays(cv_session, filename, attack, target):

    shared = SERVERS / "shared"
    cv_session.store.load_templates(str(shared / "templates"), key_prefix="shared")
    cv_session.settings.load_config(str(shared / "cv.json"))
    img = cv2.imread(str(DATA_DIR / "stream" / filename))
    assert cv_elements._find_element_by_name(
        cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Battle", "battle_action_menu"
    )["found"]
    assert (
        cv_elements._find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, img, "Battle", "attack_button"
        )["found"]
        is attack
    )
    assert (
        cv_elements._find_element_by_name(
            cv_session.ocr_service,
            cv_session.settings,
            cv_session.store,
            img,
            "Battle",
            "skill_target_close_button",
        )["found"]
        is target
    )


@pytest.mark.parametrize("width", (1280, 1600, 1920, 2560))
@pytest.mark.parametrize("filename,opened", [
    ("equipment.png", True),
    ("cn_action_menu_real_capture.png", False),
    ("cn_attack_button_six_enemies.png", False),
    ("cn_attack_button_alt_layout.png", False),
])
def test_master_panel_uses_all_three_button_frames(width, filename, opened):
    image = cv2.imread(str(SCREENSHOTS / "battle/actions" / filename))
    image = cv2.resize(image, (width, round(width * 9 / 16)), interpolation=cv2.INTER_AREA)
    assert cv_probes._master_panel_open(image) is opened
    if opened:
        # Simulate one icon still outside its slot during the slide.
        image[:, :round(width * 0.744)] = 0
        assert cv_probes._master_panel_open(image) is None


def _load_skill_probes(cv_session, server):
    cv_session.store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")
    cv_session.store.load_templates(str(SERVERS / server / "templates"), append=True)
    assert cv_session.settings.load_config(str(SERVERS / "shared/cv.json"))["ok"]
    assert cv_session.settings.load_config(str(SERVERS / server / "cv.json"), merge=True)["ok"]
    return {
        "masterSkill": True, "templateKey": "battle/dialog_skill_use",
        "dialogRegion": {"x": .421, "y": .211, "w": .135, "h": .08},
        "confirmRegion": {"x": .566, "y": .565, "w": .039, "h": .044},
    }


@pytest.mark.parametrize("new_frame,expected_panel", [
    (None, True),
    ("equipment.png", True),
    ("select.png", None),
])
def test_master_skill_rechecks_only_panel_on_a_newer_frame(cv_session, new_frame, expected_panel):
    cmd = _load_skill_probes(cv_session, "jp")
    actions = SCREENSHOTS / "battle/actions"
    img = cv2.imread(str(actions / "equipment.png"))
    stream = cv_session.frames.stream = Mock()
    stream.get_latest_snapshot.return_value = img, {"streamId": "s", "frameId": 73}
    stream.wait_for_new_snapshot.return_value = (
        (cv2.imread(str(actions / new_frame)), {"streamId": "s", "frameId": 74})
        if new_frame else (None, None)
    )
    result = probe_skill_use_dialog(cv_session, cmd)
    stream.get_latest_snapshot.assert_called_once_with()
    stream.wait_for_new_snapshot.assert_called_once_with(73, 0)
    stream.wait_for_frame.assert_not_called()
    assert result.pop("dialog")["found"] is False
    assert result == {
        "streamId": "s", "frameId": 73, "masterPanel": expected_panel, "menu": True, "attack": True,
        "target": False, "orderChange": False,
    }
    stream.get_latest_snapshot.return_value = img, {"source": "image"}
    unmarked = probe_skill_use_dialog(cv_session, cmd)
    assert unmarked["masterPanel"] and not {"streamId", "frameId"}.intersection(unmarked)
    stream.wait_for_new_snapshot.assert_called_once_with(73, 0)


def test_master_probe_keeps_the_same_frame_id_until_scrcpy_publishes_again(cv_session, monkeypatch):
    cmd = _load_skill_probes(cv_session, "cn")
    stream = cv_session.frames.stream = ScrcpyStream("unused.jar")
    monkeypatch.setattr(stream, "is_decoder_alive", lambda: True)
    assert probe_skill_use_dialog(cv_session, cmd) == {"error": "no frame available"}

    actions = SCREENSHOTS / "battle/actions"
    stream._publish_frame(cv2.imread(str(actions / "cn_action_menu_real_capture.png")))
    before = probe_skill_use_dialog(cv_session, cmd)
    assert before["menu"] and before["masterPanel"] is False
    stream._publish_frame(cv2.imread(str(actions / "cn_skill_use_dialog_confirm.png")))
    dialog = probe_skill_use_dialog(cv_session, {**cmd, "masterSkill": False})
    assert dialog["found"] and dialog["meanLuma"] >= 210
    for _ in range(2):
        frozen = probe_skill_use_dialog(cv_session, cmd)
        assert frozen["dialog"] == dialog
        assert frozen["streamId"] == before["streamId"]
        assert frozen["frameId"] == before["frameId"] + 1
        assert frozen["target"] is False and frozen["orderChange"] is False


def test_master_probe_reports_stopped_scrcpy_even_with_a_cached_dialog(cv_session, monkeypatch):
    cmd = _load_skill_probes(cv_session, "cn")
    stream = cv_session.frames.stream = ScrcpyStream("unused.jar")
    image = SCREENSHOTS / "battle/actions/cn_skill_use_dialog_confirm.png"
    monkeypatch.setattr(stream, "is_decoder_alive", lambda: True)
    stream._publish_frame(cv2.imread(str(image)))
    live = probe_skill_use_dialog(cv_session, cmd)
    assert live["dialog"]["found"]

    monkeypatch.setattr(stream, "is_decoder_alive", lambda: False)
    cached, metadata = stream.get_latest_snapshot()
    assert cached is not None and metadata["frameId"] == live["frameId"]
    assert probe_skill_use_dialog(cv_session, cmd) == {"error": stream.stopped_error}
    offline = probe_skill_use_dialog(cv_session, {**cmd, "imagePath": str(image)})
    assert offline["dialog"] == live["dialog"]


def test_master_probe_preserves_mumu_capture_failure(cv_session):
    stream = cv_session.frames.stream = MumuStream({})
    stream._publish_frame(_make_bgr_image(3, 2))
    stream._last_publication -= 6
    master = probe_skill_use_dialog(cv_session, {"masterSkill": True})
    ordinary = probe_skill_use_dialog(cv_session, {})
    assert master == {"error": "MuMu capture timed out, reconnect"}
    assert ordinary["error"] == master["error"]

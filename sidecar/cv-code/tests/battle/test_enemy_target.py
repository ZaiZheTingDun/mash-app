"""Read the enemy slot, target highlight and wave from the same battle frame."""

import cv2
import pytest

from mash_cv.battle import enemy_target
from mash_cv.commands.skill import probe_skill_frame

from ..paths import DATA_DIR, SCREENSHOTS
from .test_skill_dialogs import load_battle


ACTIONS = SCREENSHOTS / "battle/actions"
HUD = {"attack_button": True, "battle_action_menu": True, "battle_dialog_close_button": False}


@pytest.mark.parametrize("server,path,layout,slots,selected", [
    ("cn", ACTIONS / "cn_enemy_target_middle.png", 3, [1, 2, 3], 2),
    ("cn", ACTIONS / "cn_action_menu_real_capture.png", 3, [1, 2, 3], 3),
    ("cn", ACTIONS / "cn_attack_button_six_enemies.png", 6, [1, 2, 3, 4, 5, 6], 6),
    ("jp", ACTIONS / "equipment.png", 3, [1, 2, 3], 3),
    ("tw", DATA_DIR / "tw/battle_wave_1_retry.jpg", 3, [3], 3),
])
def test_targets_on_three_and_six_enemy_layouts(cv_session, monkeypatch, server, path, layout, slots, selected):
    load_battle(cv_session, server)
    cv_session.ocr_service.set_server(server)
    img = cv2.imread(str(path))
    for size in ((1280, 720), (1600, 896), (1600, 904), (1920, 1080), (2560, 1440)):
        scaled = cv2.resize(img, size, interpolation=cv2.INTER_AREA)
        encoded = cv2.imencode(".jpg", scaled, [cv2.IMWRITE_JPEG_QUALITY, 70])[1]
        for frame in (scaled, cv2.imdecode(encoded, 1)):
            monkeypatch.setattr(cv_session.frames, "load_frame", lambda _: (frame, None))
            observed = probe_skill_frame(cv_session, {"enemyTarget": True})["enemyTarget"]
            assert observed == {
                "layout": layout, "visible": [n in slots for n in range(1, 7)],
                "wave": 1, "selected": selected,
            }, (size, observed)


def test_empty_or_ambiguous_marker_preserves_visible_enemies(cv_session):
    load_battle(cv_session, "cn")
    frame = cv2.resize(cv2.imread(str(ACTIONS / "cn_enemy_target_middle.png")), (960, 540))

    def observe():
        return enemy_target.probe_enemy_target(frame, cv_session.digits, cv_session.store, HUD, "CN")

    # A synthetic second highlight must not be resolved arbitrarily.
    cv2.line(frame, (8, 27), (33, 2), (255, 170, 45), 3)
    cv2.line(frame, (33, 2), (58, 27), (255, 170, 45), 3)
    assert observe()["selected"] is None
    frame[:29, :61] = 0
    frame[:29, 194:247] = 0
    result = observe()
    assert result["selected"] is None
    assert result["visible"] == [True, True, True, False, False, False]
    frame[:55, 188:372] = 0
    assert observe()["visible"] == [True, False, True, False, False, False]


def test_synthetic_highlight_tracks_each_row_of_the_staggered_six_slot_layout(cv_session):
    load_battle(cv_session, "cn")
    src = cv2.resize(cv2.imread(str(ACTIONS / "cn_attack_button_six_enemies.png")), (960, 540))
    src[71:98, 305:356] = 0  # Mask original lower-right blue glow.
    centers = ((106, 25), (256, 25), (406, 25), (32, 98), (182, 98), (332, 98))
    for slot, (x, y) in enumerate(centers, 1):
        frame = src.copy()
        cv2.line(frame, (x-21, y-3), (x, y-24), (255, 170, 45), 3)
        cv2.line(frame, (x, y-24), (x+21, y-3), (255, 170, 45), 3)
        result = enemy_target.probe_enemy_target(frame, cv_session.digits, cv_session.store, HUD, "CN")
        assert result["layout"] == 6 and all(result["visible"]) and result["selected"] == slot


def test_an_unreadable_wave_does_not_erase_the_layout_or_authorize_a_wave(cv_session, monkeypatch):
    def missing_scene(*_):
        raise FileNotFoundError

    img = cv2.imread(str(ACTIONS / "cn_action_menu_real_capture.png"))
    monkeypatch.setattr(enemy_target, "_read_battle_scene", missing_scene)
    result = enemy_target.probe_enemy_target(img, cv_session.digits, cv_session.store, HUD, "CN")
    assert result["layout"] == 3 and result["selected"] == 3 and result["wave"] is None


def test_obscured_or_unknown_battle_does_not_report_an_enemy(cv_session):
    load_battle(cv_session, "cn")
    img = cv2.imread(str(ACTIONS / "cn_spell_menu.png"))
    for hud, server in (({**HUD, "battle_dialog_close_button": True}, "CN"), ({}, "CN"), (HUD, "XX")):
        result = enemy_target.probe_enemy_target(img, cv_session.digits, cv_session.store, hud, server)
        assert not any(result["visible"])
        assert result["selected"] is result["layout"] is result["wave"] is None

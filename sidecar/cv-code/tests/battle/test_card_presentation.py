"""Regression coverage for ready frames and optional command-card work."""

import os

import cv2
import mash_cv.battle.cards as cv_cards
import mash_cv.battle.noble_phantasms as cv_noble_phantasms
import mash_cv.battle.presentation as cv_presentation
import mash_cv.core.geometry as cv_geometry
import numpy as np
import pytest

from mash_cv.commands.battle import find_command_cards, find_noble_phantasms

from ..paths import CN_TEMPLATES, SCREENSHOTS, SERVERS


@pytest.mark.parametrize("size", [(1280, 720), (1600, 896), (1920, 1080), (2560, 1440)])
def test_waits_for_upright_cards_and_noble_phantasm_reveal(cv_session, monkeypatch, size):
    width, height = size
    regions = cv_cards.DEFAULT_COMMAND_CARD_SLOTS
    tilted = np.full((height, width, 3), 20, dtype=np.uint8)
    upright = tilted.copy()
    for region in regions:
        x, y, w, h = cv_geometry._slot_to_pixels(region, width, height)
        start = (x + round(w * 0.17), y + round(h * 0.25))
        end_y = y + round(h * 0.56)
        cv2.line(tilted, start, (start[0] + round(w * 0.15), end_y), (255, 255, 255), 4)
        cv2.line(upright, start, (start[0], end_y), (255, 255, 255), 4)

    revealing = upright.copy()
    x, y, w, h = cv_geometry._slot_to_pixels(cv_noble_phantasms.DEFAULT_NP_CARD_SLOTS[0], width, height)
    gradient = np.linspace(0, 255, w, dtype=np.uint8)
    revealing[y : y + h, x : x + w, :] = gradient[None, :, None]
    assert not cv_presentation._command_cards_upright(tilted, regions)
    assert cv_presentation._command_cards_upright(upright, regions)
    assert cv_presentation._np_cards_revealing(revealing)
    assert not cv_presentation._np_cards_revealing(upright)

    class Frames:
        def __init__(self):
            self.requested_after = []

        def get_latest_snapshot(self):
            return tilted, {"frameId": 1, "decodedAtMs": 1000}

        def wait_for_new_snapshot(self, frame_id, timeout):
            self.requested_after.append(frame_id)
            assert timeout > 0
            index = frame_id - 1
            frames = [upright, revealing, upright]
            return frames[index], {"frameId": frame_id + 1, "decodedAtMs": 1100 + index * 120}

    stream = Frames()
    monkeypatch.setattr(cv_session.frames, "stream", stream)
    frame, error = cv_presentation._load_command_card_frame(
        cv_session.frames, {"awaitCardPresentation": True}, regions
    )
    assert error is None
    assert frame is upright
    assert stream.requested_after == [1, 2, 3]


def test_cn_attack_waits_past_the_first_upright_frame_to_read_np(cv_session, monkeypatch):
    assert cv_session.store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")["ok"]
    assert cv_session.store.load_templates(CN_TEMPLATES, append=True)["ok"]

    # Zero-based frames and 90 kHz PTS from the first Attack in mash_battle_20261215_184134_001.mp4.
    def snapshot(frame_id, pts, name):
        image = cv2.imread(str(SCREENSHOTS / f"battle/cards/cn_command_{name}.jpg"))
        assert image is not None
        return image, {"frameId": frame_id, "decodedAtMs": pts / 90}

    tilted = snapshot(2018, 6118774, "tilted")
    upright = snapshot(2022, 6130723, "upright")
    reveal = snapshot(2025, 6139742, "np_reveal")

    class Replay:
        current = tilted

        def get_latest_snapshot(self):
            return self.current

        def wait_for_new_snapshot(self, frame_id, timeout):
            assert timeout > 0
            self.current = {2018: upright, 2022: reveal}[frame_id]
            return self.current

        def wait_for_frame(self, timeout):
            return self.current[0]

    stream = Replay()
    monkeypatch.setattr(cv_session.frames, "stream", stream)
    cards = find_command_cards(cv_session, {"awaitCardPresentation": True, "includeCriticalChance": False})
    assert stream.current is reveal
    assert [card["suit"] for card in cards["cards"]] == list("bqaaq")
    assert all(card["iconRegion"] for card in cards["cards"])
    slots = find_noble_phantasms(cv_session, {})["slots"]
    assert [slot["cardReady"] for slot in slots] == [True, False, False]


def test_cn_cards_with_shifted_edge_settle_before_timeout(cv_session, monkeypatch, capsys):
    image_path = SCREENSHOTS / "battle/cards/cn_command_crit_100.jpg"
    ready = cv2.imread(str(image_path))
    assert ready is not None
    settled = ready.copy()

    class Frames:
        def get_latest_snapshot(self):
            return ready, {"frameId": 1, "decodedAtMs": 1000}

        def wait_for_new_snapshot(self, frame_id, timeout):
            assert timeout > 0
            if frame_id == 1:
                return ready, {"frameId": 2, "decodedAtMs": 1099}
            if frame_id == 2:
                return settled, {"frameId": 3, "decodedAtMs": 1100}
            return None, None

    monkeypatch.setattr(cv_session.frames, "stream", Frames())
    frame, error = cv_presentation._load_command_card_frame(
        cv_session.frames, {"awaitCardPresentation": True}, cv_cards.DEFAULT_COMMAND_CARD_SLOTS
    )

    assert error is None
    assert frame is settled
    assert "card presentation wait timed out" not in capsys.readouterr().err


def test_reports_faces_in_slot_order_with_or_without_critical_chance(cv_session, monkeypatch, tmp_path):
    slots = cv_cards.DEFAULT_COMMAND_CARD_SLOTS
    img = np.zeros((1080, 1920, 3), dtype=np.uint8)
    read_slots = []

    def read_critical(_store, _image, regions):
        read_slots.append(regions)
        return 80, []

    def identify(_store, _gray, slot, _servants, _assets_dir, _threshold):
        owner = slot[0] // 384 + 1
        return {"servantId": owner, "ascension": 1, "faceScore": 0.9}

    monkeypatch.setattr(cv_cards, "_read_crit_digits", read_critical)
    monkeypatch.setattr(cv_cards, "_identify_servant_in_slot", identify)
    monkeypatch.setattr(cv_cards, "_ensure_icon_color_sigs", lambda _store, _: None)
    monkeypatch.setattr(cv_cards, "_command_card_is_stunned", lambda *args: False)
    monkeypatch.setattr(cv_cards, "_classify_suit_in_slot", lambda *args: None)
    monkeypatch.setattr(cv_session.store, "get_template", lambda _: None)
    monkeypatch.setattr(os, "cpu_count", lambda: 3)

    candidates = [1, 2, 3, 4, 5]
    without_crit = cv_cards._find_command_cards(
        cv_session.store, img, slots, candidates, str(tmp_path), include_critical_chance=False
    )["cards"]
    assert [row["servantId"] for row in without_crit] == candidates
    assert not read_slots
    assert all("critChance" not in row and "critDigitReads" not in row for row in without_crit)

    with_crit = cv_cards._find_command_cards(cv_session.store, img, slots, candidates, str(tmp_path))["cards"]
    assert [row["servantId"] for row in with_crit] == candidates
    assert len(read_slots) == len(slots)
    assert [row["critChance"] for row in with_crit] == [80] * len(slots)


def test_repeated_frame_does_not_finish_wait_and_timeout_uses_latest(cv_session, monkeypatch, capsys):
    path = SCREENSHOTS / "battle/cards/cn_command_crit_100.jpg"
    first = cv2.imread(str(path))
    latest = first.copy()
    snapshots = iter(
        [
            (first, {"frameId": 2, "decodedAtMs": 1000}),
            (latest, {"frameId": 3, "decodedAtMs": 1050}),
            (None, None),
        ]
    )

    class Frames:
        def get_latest_snapshot(self):
            return first, {"frameId": 1, "decodedAtMs": 1000}

        def wait_for_new_snapshot(self, frame_id, timeout):
            return next(snapshots)

    monkeypatch.setattr(cv_session.frames, "stream", Frames())
    frame, error = cv_presentation._load_command_card_frame(
        cv_session.frames, {"awaitCardPresentation": True}, cv_cards.DEFAULT_COMMAND_CARD_SLOTS
    )
    assert error is None
    assert frame is latest
    assert "using latest frame" in capsys.readouterr().err


def test_card_image_path_bypasses_live_wait(cv_session, monkeypatch):
    path = SCREENSHOTS / "battle/cards/cn_command_crit_100.jpg"
    monkeypatch.setattr(cv_session.frames, "stream", object())
    frame, error = cv_presentation._load_command_card_frame(
        cv_session.frames,
        {"imagePath": str(path), "awaitCardPresentation": True},
        cv_cards.DEFAULT_COMMAND_CARD_SLOTS,
    )
    assert error is None
    np.testing.assert_array_equal(frame, cv2.imread(str(path)))

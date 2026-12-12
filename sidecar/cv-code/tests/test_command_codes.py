"""Regression tests for optional, per-slot command code recognition."""

import io
import json
import sys
from pathlib import Path

import cv2
import numpy as np
import pytest

import mash_cv.battle.cards as cv_cards
from mash_cv.battle import command_codes
from mash_cv.protocol import repl

SCREENSHOTS = Path(__file__).parent / "test_data/screenshots"
SHARED_TEMPLATES = Path(__file__).resolve().parents[3] / "src-tauri/resources/servers/shared/templates"


@pytest.fixture(autouse=True)
def card_templates(cv_session, monkeypatch):
    monkeypatch.setattr(cv_session.store, "template_dirs", [])
    monkeypatch.setattr(cv_session.store, "templates_dir", None)
    monkeypatch.setattr(cv_session.store, "static_template_keys", set())
    cv_session.store.load_templates(str(SHARED_TEMPLATES / "battle"), key_prefix="shared/battle")
    cv_session.store.load_templates(
        str(SHARED_TEMPLATES.parents[1] / "jp/templates/battle"), append=True, key_prefix="battle"
    )


def make_icon(seed):
    rng = np.random.default_rng(seed)
    icon = cv2.resize(
        rng.integers(30, 230, size=(10, 10, 3), dtype=np.uint8),
        (128, 128),
        interpolation=cv2.INTER_CUBIC,
    )
    alpha = np.zeros((128, 128), dtype=np.uint8)
    cv2.circle(alpha, (64, 64), 57, 255, -1, cv2.LINE_AA)
    return np.dstack((icon, alpha))


def write_icon(path, icon):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(cv2.imencode(".png", icon)[1].tobytes())


def place_icon(img, slot, icon, *, y=287, size=44):
    # At width 960, the right-edge badge overlaps the upper corner of each
    # standing card. Composite its transparent PNG onto an independent frame.
    x = slot * 192 + 132
    icon = cv2.resize(icon, (size, size), interpolation=cv2.INTER_AREA)
    alpha = icon[:, :, 3:4].astype(np.float32) / 255
    dest = img[y : y + size, x : x + size]
    dest[:] = np.round(icon[:, :, :3] * alpha + dest * (1 - alpha))


def gallery(directory, revision="first"):
    return {"directory": str(directory), "ids": [8400120, 8400140], "revision": revision}


@pytest.mark.parametrize(
    ("region", "filename", "slots"),
    [
        ("cn", "battle_command_cn_100_crit.jpg", (3, 4)),
        ("jp", "battle_command_morgan.png", (3, 4)),
        ("jp", "battle_command.png", (2, 3)),
    ],
)
@pytest.mark.parametrize("size", [(1280, 720), (1600, 896), (1920, 1080), (2560, 1440)])
def test_matches_each_card_independently(cv_session, tmp_path, region, filename, slots, size):
    directory = tmp_path / region
    first = make_icon(1)
    second = make_icon(2)
    write_icon(directory / "8400120.png", first)
    write_icon(directory / "8400140.png", second)
    frame = cv2.resize(cv2.imread(str(SCREENSHOTS / filename)), (960, 540))
    place_icon(frame, slots[0], first)
    place_icon(frame, slots[1], second)
    image = cv2.resize(frame, size)

    response = cv_cards._find_command_cards(
        cv_session.store,
        image,
        list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
        [],
        None,
        include_critical_chance=False,
        command_codes=gallery(directory),
    )
    assert response["loadedCommandCodeIds"] == [8400120, 8400140]
    found = {row["slot"]: row["commandCode"] for row in response["cards"] if "commandCode" in row}
    assert {slot: hit["id"] for slot, hit in found.items()} == {
        slots[0]: 8400120,
        slots[1]: 8400140,
    }
    for slot, hit in found.items():
        assert abs(hit["region"]["x"] - (slot * 192 + 132) / 960) < 0.01
        assert abs(hit["region"]["y"] - 287 / 540) < 0.01


@pytest.mark.parametrize("size", [(1280, 720), (1920, 1080), (2560, 1440)])
def test_support_banner_overlaps_bottom_of_command_code(cv_session, tmp_path, size):
    cv_session.store.load_templates(
        str(SHARED_TEMPLATES.parents[1] / "cn/templates/battle"), append=True, key_prefix="battle"
    )
    frame = cv2.resize(
        cv2.imread(str(SCREENSHOTS / "battle_command_cn_100_crit.jpg")),
        (960, 540),
        interpolation=cv2.INTER_AREA,
    )
    banner = frame[306:326].copy()
    for slot, code_id in [(1, 8400120), (2, 8400140)]:
        icon = make_icon(slot)
        icon[:, :, :3] = icon[:, :, :3] // 2 + 40
        write_icon(tmp_path / f"{code_id}.png", icon)
        place_icon(frame, slot, icon, y=269, size=46)
    frame[306:326] = banner

    response = cv_cards._find_command_cards(
        cv_session.store,
        cv2.resize(frame, size),
        list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
        [],
        None,
        include_critical_chance=False,
        command_codes=gallery(tmp_path),
    )
    assert [card["slot"] for card in response["cards"] if card["isSupport"]] == [1, 2]
    hits = {card["slot"]: card["commandCode"] for card in response["cards"] if "commandCode" in card}
    assert {slot: hit["id"] for slot, hit in hits.items()} == {1: 8400120, 2: 8400140}
    for hit in hits.values():
        assert hit["region"]["h"] == pytest.approx(46 / 540, abs=1 / 540)


def test_picks_the_best_code_when_both_templates_look_similar(tmp_path):
    first = make_icon(1)
    second = first.copy()
    second[:, :, :3] = cv2.addWeighted(first[:, :, :3], 0.8, make_icon(2)[:, :, :3], 0.2, 0)
    write_icon(tmp_path / "8400120.png", first)
    write_icon(tmp_path / "8400140.png", second)
    frame = np.zeros((540, 960, 3), dtype=np.uint8)
    place_icon(frame, 1, first)
    place_icon(frame, 3, second)

    matches, _ = command_codes.match_command_codes(
        frame,
        list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
        gallery(tmp_path),
    )
    assert {slot: hit["id"] for slot, hit in enumerate(matches) if hit} == {
        1: 8400120,
        3: 8400140,
    }


def test_empty_and_turning_slots_do_not_match(tmp_path):
    directory = tmp_path / "cn"
    first = make_icon(1)
    second = make_icon(2)
    write_icon(directory / "8400120.png", first)
    write_icon(directory / "8400140.png", second)
    frame = np.zeros((540, 960, 3), dtype=np.uint8)
    place_icon(frame, 2, first)
    frame[240:360, 2 * 192 : 3 * 192] = cv2.warpAffine(
        frame[240:360, 2 * 192 : 3 * 192],
        cv2.getRotationMatrix2D((96, 60), 38, 0.7),
        (192, 120),
    )
    result, _ = command_codes.match_command_codes(
        frame,
        list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS),
        gallery(directory),
    )
    assert result == [None] * 5


def test_missing_gallery_recovers_and_same_version_refresh_reloads(cv_session, tmp_path):
    directory = tmp_path / "国服"
    other_directory = tmp_path / "日服"
    first = make_icon(1)
    second = make_icon(2)
    for path in (directory, other_directory):
        write_icon(path / "8400140.png", second)
    write_icon(other_directory / "8400120.png", make_icon(3))
    frame = np.zeros((540, 960, 3), dtype=np.uint8)
    place_icon(frame, 0, first)
    regions = list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS)

    assert command_codes.match_command_codes(frame, regions, gallery(directory)) == (
        [None] * 5,
        [8400140],
    )
    assert command_codes.match_command_codes(frame, regions, gallery(tmp_path / "empty")) == (
        [None] * 5,
        [],
    )
    write_icon(directory / "8400120.png", first)
    hit = command_codes.match_command_codes(frame, regions, gallery(directory))[0][0]
    assert hit["id"] == 8400120
    configured_other = {**gallery(directory), "ids": [8400140]}
    assert command_codes.match_command_codes(frame, regions, configured_other)[0][0] is None
    assert command_codes.match_command_codes(frame, regions, gallery(other_directory))[0][0] is None
    write_icon(directory / "8400120.png", make_icon(4))
    assert command_codes.match_command_codes(frame, regions, gallery(directory))[0][0]["id"] == 8400120
    assert command_codes.match_command_codes(frame, regions, gallery(directory, "reinstalled"))[0][0] is None

    no_gallery = cv_cards._find_command_cards(
        cv_session.store, frame, regions, [], None, include_critical_chance=False
    )
    assert "loadedCommandCodeIds" not in no_gallery
    assert all("commandCode" not in row for row in no_gallery["cards"])


def test_optional_match_error_preserves_base_cards(cv_session, monkeypatch, tmp_path):
    def fail(*args, **kwargs):
        raise cv2.error("unreadable template")

    monkeypatch.setattr(cv_cards, "match_command_codes", fail)
    frame = cv2.imread(str(SCREENSHOTS / "battle_command_morgan.png"))
    args = (frame, list(cv_cards.DEFAULT_COMMAND_CARD_SLOTS), [], None)
    base = cv_cards._find_command_cards(cv_session.store, *args, include_critical_chance=False)
    read = cv_cards._find_command_cards(
        cv_session.store, *args, include_critical_chance=False, command_codes=gallery(tmp_path)
    )
    assert read["cards"] == base["cards"]
    assert "unreadable template" in read["commandCodeError"]
    assert not read.get("loadedCommandCodeIds")


def test_repl_rereads_command_code_slots_on_the_next_attack(cv_session, tmp_path, monkeypatch, capsys):
    first, second = make_icon(1), make_icon(2)
    write_icon(tmp_path / "8400120.png", first)
    write_icon(tmp_path / "8400140.png", second)
    base = cv2.resize(cv2.imread(str(SCREENSHOTS / "battle_command_morgan.png")), (960, 540))
    requests = []
    for request_id, (slot, icon) in enumerate([(3, first), (4, second)], start=1):
        frame = base.copy()
        place_icon(frame, slot, icon)
        path = tmp_path / f"attack-{request_id}.png"
        write_icon(path, frame)
        requests.append(
            {
                "cmd": "find_command_cards",
                "id": request_id,
                "imagePath": str(path),
                "commandCodes": gallery(tmp_path),
                "includeCriticalChance": False,
            }
        )

    monkeypatch.setattr(sys, "stdin", io.StringIO("\n".join(map(json.dumps, requests))))
    repl._main_repl(cv_session)
    responses = [json.loads(line) for line in capsys.readouterr().out.splitlines()]
    assert [reply["id"] for reply in responses] == [1, 2]
    assert [
        {card["slot"]: card["commandCode"]["id"] for card in reply["cards"] if "commandCode" in card}
        for reply in responses
    ] == [{3: 8400120}, {4: 8400140}]

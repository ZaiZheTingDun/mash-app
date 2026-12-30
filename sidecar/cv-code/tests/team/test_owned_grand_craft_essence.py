"""Offline recognition checks on the recorded CN formation popup."""

import json
import subprocess
import sys

import cv2
import numpy as np
import pytest

from mash_cv.team.owned_grand_ce import CE_RECTANGLES, EMPTY_SLOT_NAMES, recognize_owned_grand_ce

from ..paths import DATA_DIR, SCREENSHOTS, SERVERS, SUPPORT_FIXTURES

RESOURCES = SERVERS / "cn" / "templates"
SHARED_RESOURCES = SERVERS / "shared" / "templates"
POPUP = SCREENSHOTS / "team/cn_grand_ce.jpg"


@pytest.fixture
def recorded(tmp_path):
    frame = cv2.imread(str(POPUP))
    expectations = []
    for ce_id, (left, top, right, bottom) in zip((2052, 411, 910), CE_RECTANGLES, strict=True):
        path = tmp_path / f"ce-{ce_id}.png"
        artwork = cv2.resize(frame[top:bottom, left:right], (150, 68), interpolation=cv2.INTER_AREA)
        assert cv2.imwrite(str(path), artwork)
        expectations.append({"id": ce_id, "templatePath": str(path)})
    def template(path):
        image = cv2.imread(str(path), 0)
        assert image is not None
        return image

    popup_templates = RESOURCES / "team_grand_ce"
    templates = (
        template(popup_templates / "title.png"),
        template(SHARED_RESOURCES / "button_dialog.png"),
        tuple(template(popup_templates / f"{name}.png") for name in EMPTY_SLOT_NAMES),
    )
    return frame, expectations, templates


@pytest.mark.parametrize("size", [(1920, 1080), (2560, 1440), (1280, 720)])
def test_recorded_popup_matches_three_columns_at_stream_resolutions(recorded, size):
    frame, expectations, templates = recorded
    result = recognize_owned_grand_ce(cv2.resize(frame, size), expectations, *templates)
    assert result["popupPresent"]
    assert 725 / 1920 < result["cancel"]["x"] < 822 / 1920
    assert result["cancel"]["y"] == pytest.approx(845 / 1080, abs=.005)
    assert [slot["matchedId"] for slot in result["slots"]] == [2052, 411, 910]


def test_cards_are_recognized_at_their_actual_positions(recorded):
    frame, expectations, templates = recorded
    boxes = [frame[top:bottom, left:right] for left, top, right, bottom in CE_RECTANGLES]
    left = boxes[0].copy()
    boxes[0][:] = boxes[2]
    boxes[2][:] = left
    boxes[1][:20, :36] = 255
    boxes[1][-23:, -38:] = 0
    result = recognize_owned_grand_ce(frame, expectations, *templates)
    assert [slot["matchedId"] for slot in result["slots"]] == [910, 411, 2052]


def test_one_unexpected_artwork_does_not_change_the_other_columns(recorded):
    frame, expectations, templates = recorded
    x0, y0, x1, y1 = CE_RECTANGLES[0]
    x2, y2, x3, y3 = CE_RECTANGLES[2]
    frame[y0:y1, x0:x1] = frame[y2:y3, x2:x3]
    result = recognize_owned_grand_ce(frame, expectations, *templates)
    assert [slot["matchedId"] for slot in result["slots"]] == [910, 411, 910]


def test_unconfigured_columns_supply_no_artwork_or_empty_evidence(recorded):
    frame, expectations, templates = recorded
    expectations = [{"id": None} for _ in expectations]
    result = recognize_owned_grand_ce(frame, expectations, *templates)
    assert [slot["observed"] for slot in result["slots"]] == ["unknown"] * 3


@pytest.mark.parametrize("size", [(1920, 1080), (2560, 1440), (1280, 720)])
@pytest.mark.parametrize(("fixture", "empty_columns"), [
    ("cn_grand_ce_empty_bond.jpg", (1,)),
    ("cn_grand_ce_empty_outer.jpg", (0, 2)),
])
def test_actual_empty_slots_across_stream_resolutions(recorded, fixture, empty_columns, size):
    _, expectations, templates = recorded
    frame = cv2.imread(str(POPUP.with_name(fixture)))
    assert frame is not None
    result = recognize_owned_grand_ce(cv2.resize(frame, size), expectations, *templates)
    for column, slot in enumerate(result["slots"]):
        if column in empty_columns:
            assert slot["observed"] == "empty"
        else:
            assert slot["matchedId"] == expectations[column]["id"]


def test_missing_template_and_unrecognizable_frame_supply_no_identity(recorded, tmp_path):
    frame, expectations, templates = recorded
    expectations[0]["templatePath"] = str(tmp_path / "missing.png")
    x0, y0, x1, y1 = CE_RECTANGLES[1]
    frame[y0:y1, x0:x1] = 0
    result = recognize_owned_grand_ce(frame, expectations, *templates)
    assert not result["slots"][0]["templateAvailable"]
    assert result["slots"][1]["observed"] == "unknown"
    assert result["slots"][2]["matchedId"] == 910
    assert recognize_owned_grand_ce(np.zeros_like(frame), expectations, *templates) == {
        "popupPresent": False, "cancel": None, "slots": None,
    }


def test_an_empty_configured_slot_is_recognized_without_its_card_template(recorded):
    _, expectations, templates = recorded
    frame = cv2.imread(str(POPUP.with_name("cn_grand_ce_empty_bond.jpg")))
    expectations[1]["templatePath"] = None

    result = recognize_owned_grand_ce(frame, expectations, *templates)

    assert result["slots"][1] == {
        "templateAvailable": False, "observed": "empty", "matchedId": None,
    }


@pytest.mark.parametrize("size", [(1920, 1080), (2560, 1440), (1280, 720)])
def test_popup_without_a_visible_cancel_control_has_no_safe_action(recorded, size):
    frame, expectations, templates = recorded
    background = cv2.imread(str(POPUP.with_name("cn_confirm_olga.png")))
    assert background is not None
    background = cv2.resize(background, (1920, 1080))
    frame[780:912, 437:881] = background[780:912, 437:881]
    assert recognize_owned_grand_ce(cv2.resize(frame, size), expectations, *templates) == {
        "popupPresent": True, "cancel": None, "slots": None,
    }


def _recognize_popups_via_repl(*cases):
    requests = [
        {"cmd": "load_templates", "dir": str(SHARED_RESOURCES), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(RESOURCES), "append": True},
    ]
    for path, slots in cases:
        requests.append({"cmd": "recognize_owned_grand_ce", "imagePath": str(path), "slots": slots})
    requests.append({"cmd": "quit"})
    process = subprocess.run(
        [sys.executable, "-m", "mash_cv"],
        input="".join(json.dumps(request) + "\n" for request in requests),
        text=True, capture_output=True, check=True, timeout=30,
    )
    return [json.loads(line) for line in process.stdout.splitlines()[2:]]


def test_repl_loads_cn_templates_and_recognizes_popup(recorded):
    _, expectations, _ = recorded
    filled, one_empty = _recognize_popups_via_repl(
        (POPUP, expectations),
        (POPUP.with_name("cn_grand_ce_empty_bond.jpg"), [expectations[0], {"id": None}, expectations[2]]),
    )
    assert [slot["matchedId"] for slot in filled["slots"]] == [2052, 411, 910]
    assert [slot["observed"] for slot in one_empty["slots"]] == ["matchedArtwork", "unknown", "matchedArtwork"]


def test_olga_bond_ce_recognizes_both_master_portraits_via_repl(recorded, tmp_path):
    frame, expectations, _ = recorded
    installed = DATA_DIR / "templates/ces/2401/card_ce.png"
    expectations[1] = {"id": 2401, "templatePath": str(installed)}
    cases = [(POPUP, expectations)]
    left, top, right, bottom = CE_RECTANGLES[1]
    slot = frame[top:bottom, left:right]
    for artwork in (installed, SUPPORT_FIXTURES / "cn_ce_2401_male.png"):
        card = cv2.resize(cv2.imread(str(artwork)), (right - left, bottom - top))
        # Keep the recorded crest and star. With these overlays the opposite
        # portrait scores below the popup's match threshold.
        card[:54, :54] = slot[:54, :54]
        card[-40:, -40:] = slot[-40:, -40:]
        slot[:] = card
        path = tmp_path / artwork.name
        assert cv2.imwrite(str(path), frame)
        cases.append((path, expectations))

    other, female, male = _recognize_popups_via_repl(*cases)
    assert other["slots"][1]["matchedId"] is None
    for result in (female, male):
        assert [slot["matchedId"] for slot in result["slots"]] == [2052, 2401, 910]


def test_cn_battle_detection_routes_recorded_popups_ahead_of_formation(tmp_path):
    requests = [
        {"cmd": "load_templates", "dir": str(SHARED_RESOURCES), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(RESOURCES), "append": True},
        {"cmd": "load_config", "path": str(SERVERS / "shared" / "cv.json")},
        {"cmd": "load_config", "path": str(SERVERS / "cn" / "cv.json"), "merge": True},
        {"cmd": "set_server", "server": "CN"},
    ]
    screens = ["TeamConfirm", "TeamChange", "OwnedGrandCePopup"]
    for path in sorted(POPUP.parent.glob("cn_grand_ce*.jpg")):
        requests.append({"cmd": "detect", "imagePath": str(path), "screenNames": screens})
    frame = cv2.imread(str(POPUP))
    confirmation = cv2.imread(str(POPUP.with_name("cn_confirm_olga.png")))
    confirmation = cv2.resize(confirmation, (1920, 1080))
    frame[780:912, 437:881] = confirmation[780:912, 437:881]
    without_cancel = tmp_path / "popup-without-cancel.png"
    assert cv2.imwrite(str(without_cancel), cv2.resize(frame, (1280, 720)))
    requests.extend([
        {"cmd": "detect", "imagePath": str(without_cancel), "screenNames": screens},
        {"cmd": "detect", "imagePath": str(POPUP.with_name("cn_confirm_olga.png")),
         "screenNames": screens},
        {"cmd": "quit"},
    ])
    process = subprocess.run(
        [sys.executable, "-m", "mash_cv"],
        input="".join(json.dumps(request) + "\n" for request in requests),
        text=True, capture_output=True, check=True, timeout=30,
    )
    results = [json.loads(line) for line in process.stdout.splitlines()]
    assert [result["screen"] for result in results[5:]] == ["OwnedGrandCePopup"] * 4 + ["TeamConfirm"]

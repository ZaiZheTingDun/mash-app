from functools import partial

import cv2
import pytest

from mash_cv.detection.elements import _find_element_by_name
from mash_cv.detection.screen import _detect_screen

from ..paths import DATA_DIR, SCREENSHOTS, SERVERS


def _load_team_resources(cv_session, server):
    for source in ("shared", server):
        root = SERVERS / source
        cv_session.store.load_templates(
            str(root / "templates"),
            append=source != "shared",
            key_prefix="shared" if source == "shared" else "",
        )
        assert cv_session.settings.load_config(str(root / "cv.json"), merge=source != "shared")["ok"]


@pytest.mark.parametrize(
    ("server", "screen", "button", "frame"),
    [
        ("cn", "TeamConfirm", "mission_start", SCREENSHOTS / "team/cn_confirm_olga.png"),
        ("cn", "TeamConfirm", "mission_start", SCREENSHOTS / "team/cn_confirm_battle_start.png"),
        ("jp", "TeamConfirm", "mission_start", SCREENSHOTS / "team/confirm.png"),
        ("jp", "TeamChange", "confirm", SCREENSHOTS / "team/change.png"),
        ("tw", "TeamConfirm", "mission_start", DATA_DIR / "tw/team_confirm.jpg"),
        ("tw", "TeamChange", "confirm", DATA_DIR / "tw/team_change.jpg"),
    ],
)
def test_team_detection_uses_merged_button_and_marker(cv_session, server, screen, button, frame):
    _load_team_resources(cv_session, server)
    elements = cv_session.settings.config["screens"][screen]["variants"]["main"]["elements"]
    image = cv2.resize(cv2.imread(str(frame)), (1920, 1080), interpolation=cv2.INTER_AREA)
    detect = partial(_detect_screen, cv_session.settings, cv_session.store)
    assert detect(image)["screen"] == screen
    original = elements[button]
    elements[button] = {**original, "region": {**original["region"], "y": 0.0}}
    result = cv_session.diagnostics.detect(image, {}, detect, [screen])
    assert result["screen"] == "Unknown"
    probes = cv_session.diagnostics.export()["samples"][-1]["candidates"][0]["probes"]
    options = original.get("templateOptions", [original])
    assert [probe["template"] for probe in probes] == [
        "shared/screen_team_party", *(option["template"] for option in options)
    ]
    assert all(probe["threshold"] == original["threshold"] for probe in probes[1:])
    del elements[button]
    assert detect(image, [screen])["screen"] == "Unknown"
    elements[button] = original
    assert detect(image)["screen"] == screen
    del elements["party_marker"]
    assert detect(image, [screen])["screen"] == "Unknown"


@pytest.mark.parametrize("width", [1280, 1920, 2560])
@pytest.mark.parametrize(("filename", "expected"), [
    ("cn_confirm_olga.png", "button_mission_start"),
    ("cn_confirm_battle_start.png", "button_battle_start"),
])
def test_cn_start_button_detection_and_lookup(cv_session, width, filename, expected):
    _load_team_resources(cv_session, "cn")
    image = cv2.imread(str(SCREENSHOTS / "team" / filename))
    image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)
    detect = partial(_detect_screen, cv_session.settings, cv_session.store)
    result = cv_session.diagnostics.detect(image, {}, detect, ["TeamConfirm"])
    assert result["screen"] == "TeamConfirm"
    probes = cv_session.diagnostics.export()["samples"][-1]["candidates"][0]["probes"]
    assert probes[0]["threshold"] == 0.75
    assert [p["template"] for p in probes[1:] if p["passed"]] == [f"screen_team_confirm/{expected}"]
    if expected == "button_mission_start":
        assert probes[2]["reason"] == "not_evaluated"
    button = _find_element_by_name(
        cv_session.ocr_service, cv_session.settings, cv_session.store, image, "TeamConfirm", "mission_start"
    )
    assert button["found"] and button["score"] >= 0.8
    assert button["x"] == pytest.approx(0.91, abs=0.01)
    assert button["y"] == pytest.approx(0.93, abs=0.01)

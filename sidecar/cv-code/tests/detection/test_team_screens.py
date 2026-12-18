from functools import partial

import cv2
import pytest

from mash_cv.detection.screen import _detect_screen

from ..paths import DATA_DIR, SCREENSHOTS, SERVERS


@pytest.mark.parametrize(
    ("server", "screen", "button", "frame"),
    [
        ("cn", "TeamConfirm", "mission_start", SCREENSHOTS / "team/cn_confirm_olga.png"),
        ("jp", "TeamConfirm", "mission_start", SCREENSHOTS / "team/confirm.png"),
        ("jp", "TeamChange", "confirm", SCREENSHOTS / "team/change.png"),
        ("tw", "TeamConfirm", "mission_start", DATA_DIR / "tw/team_confirm.jpg"),
        ("tw", "TeamChange", "confirm", DATA_DIR / "tw/team_change.jpg"),
    ],
)
def test_team_detection_uses_merged_button_and_marker(cv_session, server, screen, button, frame):
    for source in ("shared", server):
        root = SERVERS / source
        cv_session.store.load_templates(
            str(root / "templates"),
            append=source != "shared",
            key_prefix="shared" if source == "shared" else "",
        )
        assert cv_session.settings.load_config(str(root / "cv.json"), merge=source != "shared")["ok"]

    elements = cv_session.settings.config["screens"][screen]["variants"]["main"]["elements"]
    image = cv2.resize(cv2.imread(str(frame)), (1920, 1080), interpolation=cv2.INTER_AREA)
    detect = partial(_detect_screen, cv_session.settings, cv_session.store)
    assert detect(image)["screen"] == screen
    original = elements[button]
    elements[button] = {**original, "region": {**original["region"], "y": 0.0}}
    result = cv_session.diagnostics.detect(image, {}, detect, [screen])
    assert result["screen"] == "Unknown"
    probes = cv_session.diagnostics.export()["samples"][-1]["candidates"][0]["probes"]
    assert [probe["template"] for probe in probes] == ["shared/screen_team_party", original["template"]]
    assert probes[1]["threshold"] == original["threshold"]
    del elements[button]
    assert detect(image, [screen])["screen"] == "Unknown"
    elements[button] = original
    assert detect(image)["screen"] == screen
    del elements["party_marker"]
    assert detect(image, [screen])["screen"] == "Unknown"

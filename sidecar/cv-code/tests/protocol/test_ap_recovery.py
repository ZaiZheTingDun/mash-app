"""Exercise the actual JSON-line protocol and the live-frame boundary."""

from unittest.mock import Mock

import cv2

from mash_cv.commands.ap_recovery import probe_ap_recovery

from ..detection.test_ap_recovery import ap_request
from ..paths import SCREENSHOTS, SERVERS
from .test_contract import exchange


def test_ap_recovery_repl_reports_quantity_and_does_not_emit_background():
    *setup, result = exchange(
        {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
        {"cmd": "load_config", "path": str(SERVERS / "cn/cv.json"), "merge": True},
        {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
        {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates"), "append": True},
        {**ap_request("cn"), "id": 17,
         "imagePath": str(SCREENSHOTS / "ap_recovery/cn_copper_dialog.png")},
    )
    assert all("error" not in reply for reply in setup)
    assert result == {
        "id": 17, "frame": {"source": "image"}, "view": "dialog",
        "item": "copper", "quantity": 2, "ready": True,
    }


def test_ap_recovery_never_reuses_previous_snapshot_when_wait_times_out(cv_session):
    after = {"streamId": "A", "frameId": 4}
    stream = Mock()
    stream.frame_cursor.return_value = after
    stream.wait_for_new_snapshot.return_value = None, None
    stream.is_decoder_alive.return_value = True
    cv_session.frames.stream = stream
    request = {**ap_request("cn"), "after": after}
    assert probe_ap_recovery(cv_session, request) == {"frame": None}
    stream.get_latest_snapshot.assert_not_called()
    stream.wait_for_new_snapshot.assert_called_once_with(4, .1)

    cv_session.store.load_templates(str(SERVERS / "shared/templates"), key_prefix="shared")
    cv_session.store.load_templates(str(SERVERS / "cn/templates"), append=True)
    cv_session.settings.load_config(str(SERVERS / "shared/cv.json"))
    cv_session.settings.load_config(str(SERVERS / "cn/cv.json"), merge=True)
    fresh = {"streamId": "B", "frameId": 1}
    stream.frame_cursor.return_value = fresh
    stream.get_latest_snapshot.return_value = (
        cv2.imread(str(SCREENSHOTS / "ap_recovery/cn_enabled_row.png")), fresh,
    )
    result = probe_ap_recovery(cv_session, request)
    assert result["frame"] == fresh
    assert result["view"] == "list"
    stream.get_latest_snapshot.assert_called_once()

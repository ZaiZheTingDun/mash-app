"""Interleave clients to exercise the lifetime of per-profile resources."""

from types import SimpleNamespace

import cv2
import numpy as np
from mash_cv.core.session import CvSession


def test_two_profiles_keep_streams_modes_and_diagnostics_separate(cv_session):
    first, second = cv_session, CvSession()
    for client, value, server in ((first, 1, "CN"), (second, 2, "JP")):
        frame = np.full((2, 2, 3), value, dtype=np.uint8)
        client.frames.stream = SimpleNamespace(
            wait_for_frame=lambda timeout, image=frame: image,
            stop=lambda: None,
        )
        client.store.templates["same"] = frame
        client.ocr_service.set_server(server)
    first.digits.set_digit_recognition_mode("enabled")
    first.diagnostics.no_frame("first only")
    for client, value, server in ((second, 2, "JP"), (first, 1, "CN")):
        assert client.frames.load_frame({})[0][0, 0, 0] == value
        assert client.store.get_template("same")[0, 0, 0] == value
        assert client.ocr_service.get_ocr().server == server
    assert first.digits.digit_recognition_mode == "enabled"
    assert second.digits.digit_recognition_mode == "disabled"
    assert first.diagnostics.export()["samples"]
    assert not second.diagnostics.export()["samples"]
    second.close()
    assert first.frames.load_frame({})[0][0, 0, 0] == 1


def test_reload_overwrites_same_key_and_mask_and_tracks_source(cv_session, tmp_path):
    store = cv_session.store
    for i, channels in enumerate((4, 3)):
        folder = tmp_path / str(i)
        folder.mkdir()
        image = np.full((5, 5, channels), 42 + i, np.uint8)
        path = folder / "test.png"
        assert cv2.imwrite(str(path), image)
        store.load_templates(str(folder), append=bool(i), key_prefix="shared")
        assert ("shared/test" in store.template_masks) == (channels == 4)
        assert store.template_source_path_for_key("shared/test") == str(path)
        assert store.get_template("shared/test")[0, 0] == 42 + i
    store.load_templates(str(folder))
    assert "shared/test" not in store.templates
    assert "test" in store.templates


def test_image_input_takes_priority_and_decoder_errors_stay_distinct(cv_session, tmp_path):
    frames = cv_session.frames
    path = tmp_path / "input.png"
    assert cv2.imwrite(str(path), np.full((2, 2, 3), 77, np.uint8))
    frames.stream = SimpleNamespace(
        wait_for_frame=lambda timeout: None,
        is_alive=lambda: True,
        source="scrcpy",
        stopped_error="scrcpy decoder thread stopped (stream is dead)",
        stop=lambda: None,
    )
    assert frames.load_frame({"imagePath": str(path)})[0][0, 0, 0] == 77
    assert "no frame available yet" in frames.load_frame({})[1]
    frames.stream.is_alive = lambda: False
    assert "decoder thread stopped" in frames.load_frame({})[1]

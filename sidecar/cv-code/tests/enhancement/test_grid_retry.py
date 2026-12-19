"""Static images are read once. Live grids may gain anchors on a later frame."""

import io
import json
import sys
from types import SimpleNamespace

import cv2
import numpy as np
import pytest
from mash_cv.commands import enhancement
from mash_cv.protocol import repl


@pytest.mark.parametrize("static,expected_attempts", [(True, 1), (False, 2)])
def test_stop_on_first_anchor_or_static_image(
    cv_session, monkeypatch, capsys, tmp_path, static, expected_attempts
):
    frames = iter([np.full((2, 2, 3), i, np.uint8) for i in (0, 1)])
    cv_session.frames.stream = SimpleNamespace(
        wait_for_frame=lambda timeout: next(frames),
        stop=lambda: None,
    )

    def recognize(store, image, cmd):
        count = int(image[0, 0, 0])
        return {"found": count > 0, "diagnostics": {"anchorCount": count}}

    monkeypatch.setattr(enhancement, "_find_item_grid", recognize)
    cmd = {"cmd": "find_item_grid", "id": 7, "retrySeconds": 2, "retryIntervalSeconds": 0.02}
    if static:
        path = tmp_path / "empty.png"
        assert cv2.imwrite(str(path), np.zeros((2, 2, 3), np.uint8))
        cmd["imagePath"] = str(path)
    monkeypatch.setattr(sys, "stdin", io.StringIO(json.dumps(cmd)))
    repl._main_repl(cv_session)
    reply = json.loads(capsys.readouterr().out)
    assert reply["id"] == 7
    assert reply["found"] is not static
    assert reply["diagnostics"]["attempts"] == expected_attempts


def test_skipped_grid_replies_after_the_first_direct_search(cv_session, monkeypatch, capsys):
    frames = iter([np.full((2, 2, 3), i, np.uint8) for i in (0, 1)])
    cv_session.frames.stream = SimpleNamespace(
        wait_for_frame=lambda timeout: next(frames),
        stop=lambda: None,
    )
    calls = []

    def recognize(store, image, cmd, **kwargs):
        calls.append(1)
        return {"found": True, "score": 0.99, "diagnostics": {"anchorCount": 0, "gridSkipped": True}}

    monkeypatch.setattr(enhancement, "_find_enhancement_servant_grid", recognize)
    cmd = {
        "cmd": "find_enhancement_servant_grid",
        "id": 9,
        "skipGrid": True,
        "retrySeconds": 2,
        "retryIntervalSeconds": 0.02,
    }
    monkeypatch.setattr(sys, "stdin", io.StringIO(json.dumps(cmd)))
    repl._main_repl(cv_session)
    reply = json.loads(capsys.readouterr().out)
    assert reply["id"] == 9
    assert reply["found"] is True
    assert reply["diagnostics"]["attempts"] == 1
    assert len(calls) == 1

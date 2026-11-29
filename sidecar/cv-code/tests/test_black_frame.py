from types import SimpleNamespace

import numpy as np

from mash_cv import black_frame
from mash_cv.mumu_worker import _read_frame
from mash_cv.stream import ScrcpyStream


_WARNING = "[mash-cv event] sustained-black-frame\n"


def test_scrcpy_warns_for_sustained_black_frames_and_rearms_after_recovery(monkeypatch, capsys):
    clock = iter((0.0, 1.0, 1.5, 2.0, 3.0, 4.5))
    monkeypatch.setattr(black_frame, "monotonic", lambda: next(clock))
    stream = ScrcpyStream(jar_path="scrcpy.jar", warn_black_frames=True)
    black = np.zeros((4, 4, 3), dtype=np.uint8)
    visible = black.copy()
    visible[0, 0] = 20

    stream._publish_frame(black)
    stream._publish_frame(black)
    assert capsys.readouterr().err == ""
    stream._publish_frame(black)
    stream._publish_frame(black)
    assert capsys.readouterr().err == _WARNING
    assert np.array_equal(stream.get_latest_bgr(), black)

    stream._publish_frame(visible)
    stream._publish_frame(black)
    stream._publish_frame(black)
    assert capsys.readouterr().err == _WARNING


def test_mumu_warns_for_black_pixels_but_not_for_missing_frames(monkeypatch, capsys):
    clock = iter((0.0, 2.0, 3.5))
    monkeypatch.setattr(black_frame, "monotonic", lambda: next(clock))
    warning = black_frame.BlackFrameWarning()
    frames = iter((bytes(16), None, bytes(16), bytes(16)))
    renderer = SimpleNamespace(width=2, height=2, read=lambda: next(frames))

    assert _read_frame(renderer, 2, 2, warning) is None
    assert _read_frame(renderer, 2, 2, warning) is None
    assert _read_frame(renderer, 2, 2, warning) is None
    assert capsys.readouterr().err == ""

    assert _read_frame(renderer, 2, 2, warning) is None
    assert capsys.readouterr().err == _WARNING

from contextlib import contextmanager
import threading

import numpy as np
import pytest

from mash_cv.streaming import mumu as native
from mash_cv.host.mumu_sdk import Capture

CMD = dict(source="mumu", installPath="MuMu", vmIndex=3, packageName="game", control=True)


def test_bottom_up_rgba_copy():
    capture = object.__new__(Capture)
    capture.size = (1, 2)
    capture.read = lambda: None
    capture.pixels = np.array([4, 5, 6, 0, 1, 2, 3, 0], np.uint8)
    frame = capture.bgr()
    capture.pixels.fill(0)
    assert frame.tolist() == [[[3, 2, 1]], [[6, 5, 4]]]


def test_invalid_target_cannot_fall_back(cv_session):
    assert "MuMu" in cv_session.frames.start_stream({"source": "mumu", "jarPath": __file__})["error"]


def test_native_session_and_snapshot(monkeypatch, cv_session):
    calls = []
    owners = set()

    class Fake:
        def resolve_display(self, package, index):
            assert (package, index) == ("game", 0)
            return 7

        def touch_functions(self, display):
            assert display == 7
            return lambda x, y: calls.append((x, y)), lambda: calls.append("up")

        def bgr(self):
            owners.add(threading.get_ident())
            return np.zeros((2, 3, 3), np.uint8)

        def current_size(self):
            return 3, 2

    @contextmanager
    def connect(cmd):
        assert cmd["vmIndex"] == 3
        owners.add(threading.get_ident())
        try:
            yield Fake()
        finally:
            calls.append("close")

    monkeypatch.setattr(native, "connect", connect)
    monkeypatch.setattr(native, "Capture", lambda session, display: session if display == 7 else None)
    result = cv_session.frames.start_stream(CMD)
    try:
        assert result["displayId"] == 7
        first = cv_session.frames.stream.get_latest_snapshot()[1]
        touch = dict(width=3, height=2, streamId=first["streamId"],
                     events=[dict(action=a, x=i, y=1, atMs=i) for i, a in enumerate([0, 2, 1])])
        with pytest.raises(ValueError):
            cv_session.frames.stream.send_touch(dict(touch, streamId="old"))
        cv_session.frames.stream.send_touch(touch)
        assert cv_session.frames.stream.get_latest_snapshot()[1]["frameId"] > first["frameId"]
    finally:
        cv_session.frames.stop_stream()
    assert len(owners) == 1
    assert calls == [(0, 1), (1, 1), "up", "close"]
    assert native.snapshot(CMD)["pngB64"].startswith("iVBOR")
    assert calls[-2:] == ["close", "close"]


def test_capture_failure_only_retries_same_instance(monkeypatch):
    attempts = []
    closed = []

    class Reader:
        def resolve_display(self, package, index):
            return 9

        def bgr(self):
            if len(attempts) == 1 and getattr(self, "published", False):
                raise OSError("lost capture")
            self.published = True
            return np.zeros((2, 3, 3), np.uint8)

    @contextmanager
    def connect(cmd):
        attempts.append((cmd["installPath"], cmd["vmIndex"]))
        try:
            yield Reader()
        finally:
            closed.append(True)

    monkeypatch.setattr(native, "connect", connect)
    monkeypatch.setattr(native, "Capture", lambda session, display: session)
    stream = native.MumuStream(dict(CMD, control=False))
    try:
        assert stream.start() == (3, 2)
        _, meta = stream.wait_for_new_snapshot(1, timeout=2)
        assert meta["frameId"] >= 2
    finally:
        stream.stop()
    assert attempts == [("MuMu", 3), ("MuMu", 3)]
    assert len(closed) == 2


def test_uncertain_gesture_releases_finger_without_replay():
    events = [dict(action=a, x=i, y=0, atMs=0) for i, a in enumerate([0, 2, 1])]
    sent = []

    def down(x, y):
        sent.append(x)
        if x == 1:
            raise OSError("touch failed")

    with pytest.raises(OSError):
        native.MumuStream(CMD)._gesture(events, down, lambda: sent.append("up"))
    assert sent == [0, 1, "up"]


def test_blocked_renderer_cannot_supply_stale_pixels_or_input():
    stream = native.MumuStream(CMD)
    stream._publish_frame(np.zeros((2, 3, 3), np.uint8))
    stream._last_publication -= 6
    assert stream.get_latest_snapshot() == (None, None)
    assert stream.get_latest_bgr() is None
    assert stream.wait_for_frame(timeout=0) is None
    assert stream._stop.is_set()

def test_start_acknowledgement_follows_publication(monkeypatch):
    stream = native.MumuStream(dict(CMD, control=False, packageName=None))
    first = np.zeros((2, 3, 3), np.uint8)

    class Reader:
        def bgr(self):
            return first

    monkeypatch.setattr(native, "Capture", lambda *_: Reader())
    stream._ready.add_done_callback(lambda _: stream._requests.put(None))
    published = []

    def observe(frame):
        published.append(stream._ready.done())

    monkeypatch.setattr(stream, "_publish_frame", observe)
    stream._produce(object())
    assert published == [False]
    assert stream._ready.result() == (3, 2)


def test_native_gesture_uses_absolute_deadlines(monkeypatch):
    stream = native.MumuStream(CMD)
    elapsed = 0.0
    contacts = []

    def wait(seconds):
        nonlocal elapsed
        elapsed += seconds
        return False

    def down(x, y):
        nonlocal elapsed
        contacts.append(elapsed)
        elapsed += 0.015

    from types import SimpleNamespace
    monkeypatch.setattr(native, "time", SimpleNamespace(monotonic=lambda: elapsed))
    monkeypatch.setattr(stream._stop, "wait", wait)
    events = [dict(action=a, x=1, y=1, atMs=t) for a, t in [(0, 0), (2, 40), (1, 120)]]
    stream._gesture(events, down, lambda: contacts.append(elapsed))
    assert contacts == pytest.approx([0, 0.04, 0.12])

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
            return np.full((2, 3, 3), 80, np.uint8)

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
            return np.full((2, 3, 3), 80, np.uint8)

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


class _Game:
    def __init__(self):
        self.pixel = 0
        self.display = 7
        self.touches = []
        self.reads = 0

    def resolve_display(self, package, index):
        assert (package, index) == ("game", 0)
        return self.display

    def touch_functions(self, display):
        assert display == 7
        return lambda x, y: self.touches.append((x, y)), lambda: self.touches.append("up")

    def current_size(self):
        return 3, 2

    def bgr(self):
        self.reads += 1
        return np.full((2, 3, 3), self.pixel, np.uint8)


@pytest.fixture
def game(monkeypatch):
    from contextlib import nullcontext

    sdk = _Game()
    monkeypatch.setattr(native, "connect", lambda cmd: nullcontext(sdk))
    monkeypatch.setattr(native, "Capture", lambda session, display: session)
    return sdk


@pytest.fixture
def window(monkeypatch):
    class Window:
        pixel = 120
        visible = True
        opens = 0

        def __init__(self, target, size):
            assert target == {"pid": 42, "main": 1, "render": 2}
            assert size == (3, 2)
            self.sdk_size = size
            Window.opens += 1

        def validate(self):
            if not self.visible:
                raise ValueError("窗口不可见")

        def bgr(self):
            self.validate()
            return np.full((2, 3, 3), self.pixel, np.uint8)

    monkeypatch.setattr(native, "WindowCapture", Window)
    return Window


WINDOW_CMD = dict(CMD, windowFallback=True, window={"pid": 42, "main": 1, "render": 2})


def test_only_continuous_black_game_frames_trigger_window(monkeypatch, game, window, capsys):
    from types import SimpleNamespace

    clock = SimpleNamespace(now=0)
    monkeypatch.setattr(native, "time", SimpleNamespace(monotonic=lambda: clock.now))
    reader = native.NativeFrames(game, 7, WINDOW_CMD)
    for clock.now, game.pixel in [(0, 0), (1.4, 1), (1.5, 80), (2, 0), (3.4, 1)]:
        assert reader.bgr()[0, 0, 0] == game.pixel
    assert window.opens == 0
    assert not capsys.readouterr().err
    clock.now = 3.5
    assert reader.bgr()[0, 0, 0] == 120
    assert reader.bgr()[0, 0, 0] == 120
    assert window.opens == 1
    assert game.reads == 6
    warning = capsys.readouterr().err
    assert warning.count("[mumu-window-warning]") == 1 and "MuMu #3" in warning
    assert all(text in warning for text in ("主窗口", "切换标签", "最小化"))


def test_snapshot_rechecks_black_sdk_and_skips_desktop(monkeypatch, game, window):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    desktop = native.snapshot(dict(WINDOW_CMD, control=False, packageName=None))
    assert desktop["displayId"] == 0
    assert game.reads == 1 and not window.opens
    snapshot = native.snapshot(WINDOW_CMD)
    assert game.reads == 3 and window.opens == 1
    assert (snapshot["displayId"], snapshot["width"], snapshot["height"]) == (7, 3, 2)
    assert snapshot["pngB64"] != desktop["pngB64"]


@pytest.mark.parametrize("at_start", [True, False])
def test_window_fallback_preserves_stream_and_sdk_input(monkeypatch, game, window, at_start):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    game.pixel = 0 if at_start else 80
    stream = native.MumuStream(WINDOW_CMD)
    try:
        assert stream.start() == (3, 2)
        first, meta = stream.get_latest_snapshot()
        assert first[0, 0, 0] == (120 if at_start else 80)
        game.pixel = 0
        for _ in range(3):
            frame, meta = stream.wait_for_new_snapshot(meta["frameId"], timeout=2)
            if frame[0, 0, 0] == 120:
                break
        assert window.opens == 1 and frame[0, 0, 0] == 120
        assert stream.display_id == 7
        window.pixel = 150
        touch = dict(width=3, height=2, streamId=meta["streamId"],
                     events=[dict(action=a, x=2, y=1, atMs=0) for a in (0, 1)])
        stream.send_touch(touch)
        assert game.touches == [(2, 1), "up"]
        after, after_meta = stream.get_latest_snapshot()
        assert after[0, 0, 0] == 150
        assert after_meta["streamId"] == meta["streamId"]
        assert after_meta["frameId"] > meta["frameId"]
        window.visible = False
        with pytest.raises(RuntimeError, match="主窗口"):
            stream.send_touch(touch)
        assert game.touches == [(2, 1), "up"]
        assert stream.get_latest_snapshot() == (None, None)
    finally:
        stream.stop()


def test_missing_window_only_matters_after_persistent_black(monkeypatch, game, capsys):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    game.pixel = 80
    assert native.snapshot(CMD)["ok"]
    assert not capsys.readouterr().err
    game.pixel = 0
    with pytest.raises(ValueError, match="窗口句柄.*游戏标签"):
        native.snapshot(dict(CMD, windowFallback=True))
    assert capsys.readouterr().err.count("[mumu-window-warning]") == 1


@pytest.mark.parametrize("probe_fails", [False, True])
def test_delayed_first_window_paint_reuses_the_candidate(monkeypatch, game, window, capsys, probe_fails):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)

    def read():
        if probe_fails and window.opens:
            raise RuntimeError("SDK capture failed during window probe")
        return _Game.bgr(game)

    monkeypatch.setattr(game, "bgr", read)
    paints = iter([0, 120])
    monkeypatch.setattr(window, "bgr", lambda self: np.full((2, 3, 3), next(paints), np.uint8))
    assert native.snapshot(WINDOW_CMD)["ok"]
    assert window.opens == 1
    warning = capsys.readouterr().err
    assert warning.count("[mumu-window-warning]") == 1 and "已切换" in warning


def test_first_window_probe_can_return_to_recovered_sdk(monkeypatch, game, window, capsys):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)

    def black_window(self):
        game.pixel = 90
        return np.zeros((2, 3, 3), np.uint8)

    monkeypatch.setattr(window, "bgr", black_window)
    stream = native.MumuStream(WINDOW_CMD)
    try:
        assert stream.start() == (3, 2)
        assert stream.get_latest_bgr()[0, 0, 0] == 90
        assert stream.display_id == 7 and window.opens == 1
        assert not capsys.readouterr().err
    finally:
        stream.stop()


def test_cancel_during_first_window_paint_stops_probing(monkeypatch, game, window, capsys):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    stop = threading.Event()
    reader = native.NativeFrames(game, 7, WINDOW_CMD, stop)

    def black_then_stop(self):
        stop.set()
        return np.zeros((2, 3, 3), np.uint8)

    monkeypatch.setattr(window, "bgr", black_then_stop)
    reader.bgr()
    with pytest.raises(RuntimeError, match="cancelled"):
        reader.bgr()
    assert reader.window is None and not capsys.readouterr().err


def test_black_window_never_acknowledges_start(monkeypatch, game, window):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    window.pixel = 0
    stream = native.MumuStream(WINDOW_CMD)
    with pytest.raises(ValueError, match="仍为黑屏"):
        stream.start()
    assert not stream.is_alive() and stream.get_latest_bgr() is None


def test_display_change_during_probe_cannot_switch_window(monkeypatch, game, window):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    reader = native.NativeFrames(game, 7, WINDOW_CMD)
    reader.bgr()
    game.display = 9
    with pytest.raises(ValueError, match="display changed"):
        reader.bgr()
    assert not window.opens


@pytest.mark.parametrize("flag", [None, False])
def test_default_and_explicit_off_leave_black_sdk_frames_alone(game, window, capsys, flag):
    cmd = dict(WINDOW_CMD)
    if flag is None:
        del cmd["windowFallback"]
    else:
        cmd["windowFallback"] = flag
    assert native.snapshot(cmd)["ok"]
    assert native.snapshot(dict(cmd, listPreview=True))["ok"]
    assert game.reads == 2
    stream = native.MumuStream(cmd)
    try:
        assert stream.start() == (3, 2)
        assert not stream.get_latest_bgr().any()
    finally:
        stream.stop()
    assert window.opens == 0 and not capsys.readouterr().err


def test_window_black_recovers_sdk_on_same_stream(monkeypatch, game, window, capsys):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    stream = native.MumuStream(WINDOW_CMD)
    try:
        assert stream.start() == (3, 2)
        _, meta = stream.get_latest_snapshot()
        game.pixel = 90
        window.pixel = 0
        for _ in range(4):
            frame, current = stream.wait_for_new_snapshot(meta["frameId"], timeout=2)
            assert current["streamId"] == meta["streamId"]
            if frame[0, 0, 0] == 90:
                break
            meta = current
        assert frame[0, 0, 0] == 90
        assert stream.display_id == 7
        stream.send_touch(dict(width=3, height=2, streamId=meta["streamId"],
                               events=[dict(action=a, x=1, y=0, atMs=0) for a in (0, 1)]))
        assert game.touches == [(1, 0), "up"] and window.opens == 1
        assert capsys.readouterr().err.count("已恢复 SDK") == 1
    finally:
        stream.stop()


@pytest.mark.parametrize("recovery", ["sdk", "window", "neither"])
def test_failed_sdk_probe_keeps_reconnect_unavailable_until_valid_frame(
    monkeypatch, game, window, recovery,
):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    retry = _Game()
    sessions = iter((game, retry))
    checking = threading.Event()
    resume = threading.Event()

    @contextmanager
    def connect(cmd):
        yield next(sessions)

    def fail_probe():
        raise RuntimeError("SDK capture failed")

    def retry_read():
        # Pause after the first black sample, before the next image can recover.
        if retry.reads == 1:
            checking.set()
            assert resume.wait(timeout=3)
        return _Game.bgr(retry)

    monkeypatch.setattr(native, "connect", connect)
    monkeypatch.setattr(retry, "bgr", retry_read)
    stream = native.MumuStream(WINDOW_CMD)
    try:
        assert stream.start() == (3, 2)
        _, meta = stream.get_latest_snapshot()
        touch = dict(width=3, height=2, streamId=meta["streamId"],
                     events=[dict(action=a, x=1, y=0, atMs=0) for a in (0, 1)])
        monkeypatch.setattr(game, "bgr", fail_probe)
        window.pixel = 0
        assert checking.wait(timeout=3)
        assert stream.is_alive()
        pending, pending_meta = stream.get_latest_snapshot()
        assert pending is None and pending_meta is None
        with pytest.raises(RuntimeError):
            stream.send_touch(touch)
        assert not game.touches and not retry.touches

        if recovery == "sdk":
            retry.pixel = 90
        elif recovery == "window":
            window.pixel = 120
        resume.set()
        if recovery == "neither":
            stream._worker.join(timeout=3)
            assert not stream.is_alive() and stream.get_latest_bgr() is None
            with pytest.raises(RuntimeError, match="仍为黑屏"):
                stream.send_touch(touch)
            assert not retry.touches
            return

        frame, current = stream.wait_for_new_snapshot(meta["frameId"], timeout=3)
        assert frame[0, 0, 0] == (90 if recovery == "sdk" else 120)
        assert current["streamId"] == meta["streamId"] and stream.display_id == 7
        stream.send_touch(touch)
        assert retry.touches == [(1, 0), "up"]
    finally:
        resume.set()
        stream.stop()


def test_brief_black_window_or_paint_delay_keeps_the_window(monkeypatch, game, window):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    reader = native.NativeFrames(game, 7, WINDOW_CMD)
    assert reader.bgr(wait_for_image=True)[0, 0, 0] == 120
    initial = game.reads
    window.pixel = 0
    reader.bgr()
    window.pixel = 100
    assert reader.bgr()[0, 0, 0] == 100
    assert game.reads == initial
    window.pixel = 0
    reader.bgr()
    paints = iter([0, 110])
    monkeypatch.setattr(window, "bgr", lambda self: np.full((2, 3, 3), next(paints), np.uint8))
    assert reader.bgr()[0, 0, 0] == 110
    assert window.opens == 1 and game.reads == initial + 1


@pytest.mark.parametrize("recovery", ["sdk", "window", "neither"])
def test_failed_paint_after_touch_never_replays_gesture(monkeypatch, game, window, recovery):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    failures = 0

    def paint(self):
        nonlocal failures
        if not game.touches:
            return np.full((2, 3, 3), 120, np.uint8)
        if failures and recovery == "window":
            return np.full((2, 3, 3), 150, np.uint8)
        failures += 1
        if recovery == "sdk":
            game.pixel = 90
        raise native.WindowPaintError("窗口截图失败")

    monkeypatch.setattr(window, "bgr", paint)
    stream = native.MumuStream(WINDOW_CMD)
    try:
        stream.start()
        _, first = stream.get_latest_snapshot()
        touch = dict(width=3, height=2, streamId=first["streamId"],
                     events=[dict(action=a, x=1, y=0, atMs=0) for a in (0, 1)])
        if recovery == "neither":
            with pytest.raises(RuntimeError, match="窗口截图失败"):
                stream.send_touch(touch)
            assert failures == 3 and stream.get_latest_snapshot() == (None, None)
            with pytest.raises(RuntimeError):
                stream.send_touch(touch)
        else:
            stream.send_touch(touch)
            frame, current = stream.get_latest_snapshot()
            assert frame[0, 0, 0] == (90 if recovery == "sdk" else 150)
            assert current["frameId"] > first["frameId"] and current["streamId"] == first["streamId"]
            assert failures == 1
        assert game.touches == [(1, 0), "up"]
    finally:
        stream.stop()


def test_both_sources_stay_black_invalidates_frames_and_input(monkeypatch, game, window, capsys):
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    stream = native.MumuStream(WINDOW_CMD)
    try:
        stream.start()
        _, meta = stream.get_latest_snapshot()
        reads = game.reads
        window.pixel = 0
        stream._worker.join(timeout=2)
        assert not stream.is_alive() and stream.get_latest_snapshot() == (None, None)
        with pytest.raises(RuntimeError, match="均持续黑屏"):
            stream.send_touch(dict(width=3, height=2, streamId=meta["streamId"],
                                   events=[dict(action=a, x=1, y=0, atMs=0) for a in (0, 1)]))
        assert not game.touches and game.reads == reads + 3
        assert capsys.readouterr().err.count("均持续黑屏") == 1
    finally:
        stream.stop()


def test_list_thumbnails_are_one_shot_and_quiet_even_for_other_instances(game, window, capsys):
    for i in [3, 4]:
        assert native.snapshot(dict(WINDOW_CMD, listPreview=True, vmIndex=i, control=False))["ok"]
    assert game.reads == 2 and window.opens == 2
    window.visible = False
    with pytest.raises(ValueError, match="不可见"):
        native.snapshot(dict(WINDOW_CMD, listPreview=True))
    assert game.reads == 3 and not capsys.readouterr().err

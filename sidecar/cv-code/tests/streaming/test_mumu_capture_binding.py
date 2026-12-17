import json
from types import SimpleNamespace

import numpy as np
import pytest

from mash_cv.streaming import mumu_capture
from mash_cv.host import mumu, mumu_native


BOOT = "de538d22-5f14-4c87-88ea-ff18b8d756a5"
TARGET = {
    "root": "MuMu",
    "manager": "MuMuManager.exe",
    "vmIndex": 0,
    "bootId": BOOT,
    "package": "com.reqable.android",
}


def test_default_capture_skips_mumu_without_binding(monkeypatch, cv_session):
    def unexpected_config():
        pytest.fail("unmatched ADB device entered MuMu capture")

    monkeypatch.setattr(mumu_capture, "load_config", unexpected_config)
    assert cv_session.frames._try_mumu_stream({"displayId": 2}) is None


def test_stream_response_uses_the_bound_secondary_display(monkeypatch, cv_session):
    def stream(**options):
        assert options["target"] == TARGET
        assert options["display_id"] == 2
        return SimpleNamespace(start=lambda: (1920, 1080), display_id=2, source="mumu-ipc", stop=lambda: None)

    monkeypatch.setattr(mumu_capture, "load_config", lambda: {"source": "auto"})
    monkeypatch.setattr(mumu_capture, "MuMuStream", stream)
    response = cv_session.frames.start_stream({
        "mumuCapture": TARGET, "displayId": 2, "jarPath": __file__,
    })
    assert response["source"] == "mumu-ipc"
    assert response["displayId"] == 2


def test_failed_mumu_capture_preserves_display_on_scrcpy_fallback(monkeypatch, tmp_path, cv_session):
    from mash_cv.streaming import stream

    class FailedMuMu:
        def __init__(self, **options):
            assert options["display_id"] == 2

        def start(self):
            raise RuntimeError("no verified MuMu window")

    class Scrcpy:
        def __init__(self, **options):
            assert options["display_id"] == 2
            assert options["serial"] == "selected"

        def start(self):
            pass

        def wait_for_first_frame(self, timeout):
            return 1920, 1080

        def is_running(self):
            return True

        def stop(self):
            pass

    jar = tmp_path / "scrcpy.jar"
    jar.touch()
    monkeypatch.setattr(mumu_capture, "load_config", lambda: {"source": "auto"})
    monkeypatch.setattr(mumu_capture, "MuMuStream", FailedMuMu)
    monkeypatch.setattr(stream, "ScrcpyStream", Scrcpy)
    response = cv_session.frames.start_stream({
        "displayId": 2, "serial": "selected", "mumuCapture": TARGET, "jarPath": str(jar)
    })
    assert response == {"ok": True, "width": 1920, "height": 1080, "displayId": 2}


def test_ipc_rejects_another_display_without_probing_other_instances(monkeypatch):
    opened = []
    closed = []
    api = SimpleNamespace(
        path="sdk",
        connect=lambda root, index: opened.append((root, index)) or 7,
        get_display_id=lambda *_: 0,
        disconnect=closed.append,
    )
    monkeypatch.setattr(mumu, "verify_device", lambda *_: None)
    monkeypatch.setattr(mumu_capture, "RendererIPC", lambda _: api)
    stream = mumu_capture.MuMuStream(TARGET, 2)
    with pytest.raises(RuntimeError, match="requested 2, got 0"):
        stream._connect_ipc()
    assert opened == [("MuMu", 0)]
    assert closed == [7]


def test_revalidation_rejects_a_mismatched_adb_device(monkeypatch):
    monkeypatch.setattr(
        mumu, "_query",
        lambda program, *_: BOOT if program == "MuMuManager.exe" else
        "c7973e6e-a96d-4114-bef4-635a74395be7",
    )
    with pytest.raises(RuntimeError, match="已不匹配"):
        mumu.verify_device(TARGET, "adb", "selected")


def test_window_candidates_are_scoped_to_the_verified_process(monkeypatch):
    titles = {1: "Reqable - MuMu", 2: "Reqable - MuMu", 3: "Other - MuMu"}
    owners = {1: 42, 2: 99, 3: 42, 11: 42}
    api = object.__new__(mumu_native.WinApi)
    api._enum_proc = lambda callback: callback
    api.user32 = SimpleNamespace(
        EnumWindows=lambda visit, data: [visit(hwnd, data) for hwnd in titles],
        EnumChildWindows=lambda root, visit, data: visit(11, data),
        IsWindowVisible=lambda _: True,
    )
    api.window_text = titles.__getitem__
    api.class_name = lambda _: "nemuwin"
    api.client_size = lambda _: (1028, 578)
    monkeypatch.setattr(mumu, "window_owner", owners.__getitem__)
    assert api.find_surface(42, "Reqable - MuMu") == (11, 1, "Reqable - MuMu")
    titles[3] = "Reqable - MuMu"
    with pytest.raises(mumu.AmbiguousMuMuWindow, match="多个同名窗口"):
        api.find_surface(42, "Reqable - MuMu")


def test_window_identity_rejects_another_display_or_visible_same_name(monkeypatch):
    monkeypatch.setattr(mumu, "verify_device", lambda *_: None)
    reqable = "Display #2:\n topResumedActivity=ActivityRecord{1 u0 com.reqable.android/.Main}\n"
    clone = "Display #3:\n topResumedActivity=ActivityRecord{2 u0 another.package/.Main}\n"
    info = {"index": "0", "is_android_started": True, "name": "MuMu安卓设备", "pid": 42}
    apps = {"com.reqable.android": {"app_name": "Reqable"}, "another.package": {"app_name": "Reqable"}}
    replies = iter(map(json.dumps, (info, apps)))
    monkeypatch.setattr(mumu, "_query", lambda *args: reqable if args[0] == "adb" else next(replies))
    assert mumu.window_identity(TARGET, "adb", "device", 2) == (42, "Reqable - MuMu安卓设备")
    replies = iter(map(json.dumps, (info, apps)))
    with pytest.raises(RuntimeError, match="显示屏 0"):
        mumu.window_identity(TARGET, "adb", "device", 0)
    replies = iter(map(json.dumps, (info, apps)))
    monkeypatch.setattr(
        mumu, "_query", lambda *args: reqable + clone if args[0] == "adb" else next(replies)
    )
    with pytest.raises(mumu.AmbiguousMuMuWindow):
        mumu.window_identity(TARGET, "adb", "device", 2)


def test_native_session_does_not_enter_adb_capture(monkeypatch, cv_session):
    def unexpected_config():
        pytest.fail("native MuMu must not probe the ADB capture path")

    monkeypatch.setattr(mumu_capture, "load_config", unexpected_config)
    response = cv_session.frames.start_stream({"source": "mumu", "mumuCapture": TARGET})
    assert not response["ok"]
    assert "MuMu" in response["error"]


def test_window_fallback_publishes_stream_identity(monkeypatch, cv_session):
    opened = []
    pixels = np.full((2, 4, 3), 77, dtype=np.uint8)

    def probe(self, mode):
        opened.append(mode)
        self.width, self.height = 4, 2
        return np.zeros_like(pixels) if mode == "ipc" else pixels

    monkeypatch.setattr(mumu_capture, "load_config", lambda: {"source": "auto"})
    monkeypatch.setattr(mumu_capture.MuMuStream, "_open", probe)
    monkeypatch.setattr(mumu_capture.MuMuStream, "_grab", lambda self: pixels)
    response = cv_session.frames.start_stream({
        "mumuCapture": TARGET, "displayId": 2, "jarPath": __file__,
    })
    assert opened == ["ipc", "window"]
    assert response["source"] == "mumu-window"
    assert response["displayId"] == 2
    stream = cv_session.frames.stream
    image, meta = stream.get_latest_snapshot()
    assert np.array_equal(image, pixels)
    assert meta["source"] == "mumu-window"
    assert meta["streamId"]
    assert cv_session.frames.stop_stream()["ok"]
    assert stream.get_latest_bgr() is None


def test_minimized_window_retires_old_frame_if_ipc_unavailable(monkeypatch):
    stream = mumu_capture.MuMuStream(TARGET, 2)
    stream._mode = "window"
    stream._publish(np.ones((2, 4, 3), dtype=np.uint8))
    monkeypatch.setattr(stream, "_minimized", lambda: True)

    def unavailable():
        assert stream.get_latest_snapshot() == (None, None)
        stream._stop_event.set()
        return False

    monkeypatch.setattr(stream, "_window_to_ipc", unavailable)
    stream._capture_frames()
    assert stream.get_latest_bgr() is None

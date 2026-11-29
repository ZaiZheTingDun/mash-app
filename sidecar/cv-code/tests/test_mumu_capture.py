from types import SimpleNamespace

import numpy as np
import pytest

from mash_cv import cv, mumu_capture, stream
from mash_cv.host import mumu as host_mumu


@pytest.fixture
def request_for_mumu(tmp_path, monkeypatch):
    monkeypatch.setattr(cv, "stream", None)
    monkeypatch.delenv("MASH_CV_CAPTURE", raising=False)
    jar = tmp_path / "scrcpy.jar"
    jar.touch()
    return {
        "serial": "emulator-5554", "displayId": 2, "jarPath": str(jar),
        "mumuCapture": {
            "serial": "emulator-5554", "displayId": 2, "instance": 3,
            "root": "selected-mumu", "sdk": "selected-mumu/sdk/external_renderer_ipc.dll",
        },
    }


@pytest.mark.parametrize("override", (
    {"mumuCapture": None},
    {"serial": "other-device"},
    {"displayId": 0},
    {"control": True},
))
def test_ineligible_renderer_request_uses_the_requested_scrcpy_transport(
    request_for_mumu, override, monkeypatch
):
    cmd = request_for_mumu | override

    def unexpected_renderer(*_):
        pytest.fail("renderer should not start for this transport")

    class Scrcpy:
        def __init__(self, serial, display_id, **_):
            assert (serial, display_id) == (cmd["serial"], cmd["displayId"])

        def start(self):
            return 16, 9

        def wait_for_frame(self, timeout):
            return np.ones((9, 16, 3), dtype=np.uint8)

        def control_info(self):
            return None

    monkeypatch.setattr(mumu_capture, "MuMuStream", unexpected_renderer)
    monkeypatch.setattr(stream, "ScrcpyStream", Scrcpy)
    result = cv._start_stream(cmd)
    assert result["ok"]
    assert result["displayId"] == cmd["displayId"]
    assert isinstance(cv.stream, Scrcpy)


@pytest.mark.parametrize("source", ("scrcpy", "window"))
def test_capture_source_override_preserves_scrcpy(request_for_mumu, monkeypatch, source):
    monkeypatch.setenv("MASH_CV_CAPTURE", source)
    assert mumu_capture.capture_target(request_for_mumu) is None


def test_renderer_starts_only_the_bound_instance_and_reports_its_display(request_for_mumu, monkeypatch):
    class RendererStream:
        def __init__(self, target, _max_size, _max_fps):
            assert target == request_for_mumu["mumuCapture"]

        def start(self):
            return 16, 9

    monkeypatch.setattr(mumu_capture, "MuMuStream", RendererStream)
    result = cv._start_stream(request_for_mumu)
    assert result == {"ok": True, "width": 16, "height": 9, "displayId": 2, "source": "mumu-ipc"}


@pytest.mark.parametrize(("returncode", "stdout", "valid"), (
    (0, "verified", True),
    (0, "unexpected output", False),
    (1, "", False),
))
def test_only_a_signed_sdk_from_an_expected_publisher_can_be_loaded(
    tmp_path, monkeypatch, returncode, stdout, valid
):
    root = tmp_path / "MuMu"
    root.mkdir()
    sdk = root / "external_renderer_ipc.dll"
    sdk.touch()
    monkeypatch.setattr(host_mumu.sys, "platform", "win32")
    monkeypatch.setenv("SystemRoot", str(tmp_path))
    monkeypatch.setattr(host_mumu, "hidden_process_options", dict)

    def signature_tool(_args, **options):
        assert options["env"]["MASH_RENDERER_SIGNATURE_PATH"] == str(sdk.resolve())
        return SimpleNamespace(returncode=returncode, stdout=stdout)

    monkeypatch.setattr(host_mumu.subprocess, "run", signature_tool)
    if valid:
        assert host_mumu._verified_library(root, sdk) == sdk.resolve()
    else:
        with pytest.raises(RuntimeError, match="publisher"):
            host_mumu._verified_library(root, sdk)


@pytest.mark.parametrize("failure", ("first-frame", "missing-export"))
def test_unavailable_renderer_falls_back_to_scrcpy_on_the_same_display(
    request_for_mumu, monkeypatch, failure
):
    class UnavailableRenderer:
        def __init__(self, *_):
            pass

        def start(self):
            raise RuntimeError("no first frame")

    class Scrcpy:
        def __init__(self, serial, display_id, **_):
            assert (serial, display_id) == ("emulator-5554", 2)

        def start(self):
            return 16, 9

        def wait_for_frame(self, timeout):
            return np.ones((9, 16, 3), dtype=np.uint8)

    if failure == "first-frame":
        monkeypatch.setattr(mumu_capture, "MuMuStream", UnavailableRenderer)
    else:
        def unexpected_connect(*_):
            pytest.fail("renderer must verify all exports before connecting")

        api = SimpleNamespace(nemu_connect=unexpected_connect, nemu_disconnect=lambda _: None)
        monkeypatch.setattr(host_mumu, "_verified_library", lambda _root, sdk: sdk)
        monkeypatch.setattr(host_mumu, "_isolate_native_stdout", lambda: None)
        monkeypatch.setattr(host_mumu.ctypes, "CDLL", lambda *_args, **_kwargs: api)
    monkeypatch.setattr(stream, "ScrcpyStream", Scrcpy)
    assert cv._start_stream(request_for_mumu) == {
        "ok": True, "width": 16, "height": 9, "displayId": 2,
    }


def test_sdk_outside_selected_installation_is_rejected(tmp_path, monkeypatch):
    root = tmp_path / "Selected MuMu"
    root.mkdir()
    sdk = tmp_path / "external_renderer_ipc.dll"
    sdk.touch()
    monkeypatch.setattr(host_mumu.sys, "platform", "win32")

    with pytest.raises(RuntimeError, match="outside the selected installation"):
        host_mumu._verified_library(root, sdk)


@pytest.mark.parametrize("unavailable", (None, bytes(16)))
def test_mumu_discards_frames_during_capture_loss_and_waits_for_new_frames(
    request_for_mumu, monkeypatch, unavailable
):
    from threading import Event

    lost = Event()
    lose_frame = Event()
    recovery = Event()

    class Renderer:
        width, height = 2, 2

        def __init__(self, *_):
            self.reads = 0

        def read(self):
            self.reads += 1
            if self.reads == 1:
                return bytes([40] * 16)
            if self.reads == 2:
                assert lose_frame.wait(2)
                return unavailable
            lost.set()
            assert recovery.wait(2)
            return bytes([80] * 16)

        def close(self):
            pass

    monkeypatch.setattr(mumu_capture, "Renderer", Renderer)
    capture = mumu_capture.MuMuStream(request_for_mumu["mumuCapture"], 0, 60)
    capture.start()
    try:
        first, info = capture.get_latest_snapshot()
        assert first.mean() == 40
        lose_frame.set()
        assert lost.wait(2)
        assert capture.get_latest_snapshot() == (None, None)
        assert capture.get_latest_png() is None
        assert capture.wait_for_new_snapshot(info["frameId"], 0.01) == (None, None)

        recovery.set()
        fresh, new_info = capture.wait_for_new_snapshot(info["frameId"], 2)
        assert fresh.mean() == 80
        assert new_info["frameId"] > info["frameId"]
    finally:
        lose_frame.set()
        recovery.set()
        capture.stop()


def test_mumu_does_not_return_an_expired_frame_while_renderer_is_blocked(
    request_for_mumu, monkeypatch
):
    capture = mumu_capture.MuMuStream(request_for_mumu["mumuCapture"], 0, 60)
    fake_clock = SimpleNamespace(monotonic=lambda: 10.0, time=lambda: 1000.0)
    monkeypatch.setattr(mumu_capture, "time", fake_clock)
    capture._publish(np.ones((2, 2, 3), dtype=np.uint8))
    assert capture.get_latest_snapshot()[0] is not None
    fake_clock.monotonic = lambda: 12.0
    assert capture.get_latest_snapshot() == (None, None)


def test_native_sdk_accepts_implicit_frame_size_and_recovers_from_a_missed_read(monkeypatch):
    reads = 0
    disconnected = []

    def connect(root, instance):
        assert (root, instance) == ("chosen-root", 3)
        return 1

    def disconnect(handle):
        disconnected.append(handle)

    def capture(handle, display, size, width, height, buffer):
        nonlocal reads
        assert (handle, display) == (1, 2)
        if size == 0:
            width._obj.value = height._obj.value = 2
            return 0
        assert size == 16
        assert (width._obj.value, height._obj.value) == (2, 2)
        reads += 1
        if reads == 1:
            return 1
        width._obj.value = height._obj.value = 0
        buffer.raw = bytes([40] * 16)
        return 0

    api = SimpleNamespace(nemu_connect=connect, nemu_disconnect=disconnect, nemu_capture_display=capture)
    monkeypatch.setattr(host_mumu, "_verified_library", lambda _root, sdk: sdk)
    monkeypatch.setattr(host_mumu, "_isolate_native_stdout", lambda: None)
    monkeypatch.setattr(host_mumu.ctypes, "CDLL", lambda *_args, **_kw: api)
    renderer = host_mumu.Renderer("chosen-root", "sdk.dll", 3, 2)
    try:
        assert renderer.read() is None
        assert renderer.read().raw == bytes([40] * 16)
    finally:
        renderer.close()

    assert disconnected == [1]

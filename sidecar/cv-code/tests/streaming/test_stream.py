import base64
import errno
import io
import json
import socket
import struct
import subprocess
import sys
import time
from types import SimpleNamespace

import av
import cv2
import numpy as np
import pytest

from mash_cv.protocol import repl
from mash_cv.streaming import startup as stream_startup
from mash_cv.streaming import stream as stream_module
from mash_cv.streaming.stream import ScrcpyStream, _adb_base, _is_tcp_serial


def test_adb_base_uses_explicit_adb_path_and_serial():
    assert _adb_base("/opt/platform-tools/adb", "127.0.0.1:5555") == [
        "/opt/platform-tools/adb",
        "-s",
        "127.0.0.1:5555",
    ]


def test_parallel_streams_use_distinct_adb_assigned_ports_and_remove_only_their_own(monkeypatch):
    first = ScrcpyStream("unused", serial="first")
    second = ScrcpyStream("unused", serial="second")
    commands = []
    ports = {"first": "47101\n", "second": "47102\n"}

    def run(args, **kwargs):
        commands.append(args[1:])
        return SimpleNamespace(stdout=ports[args[2]])

    monkeypatch.setattr(stream_module, "_run_adb", run)
    for candidate in (first, second):
        monkeypatch.setattr(candidate, "_push_jar", lambda: None)
        monkeypatch.setattr(candidate, "_spawn_server", lambda: None)
        monkeypatch.setattr(candidate, "_connect_and_handshake_dummy", lambda: None)
        monkeypatch.setattr(candidate, "_read_device_meta", lambda: None)
        monkeypatch.setattr(candidate, "_decode_loop", lambda: None)
        candidate.start()
    first.stop()
    assert second.port == 47102
    second.stop()
    assert commands == [
        ["-s", "first", "forward", "tcp:0", f"localabstract:{first.socket_name}"],
        ["-s", "second", "forward", "tcp:0", f"localabstract:{second.socket_name}"],
        ["-s", "first", "forward", "--remove", "tcp:47101"],
        ["-s", "second", "forward", "--remove", "tcp:47102"],
    ]


def test_stop_stream_detaches_cached_frames_when_forward_removal_times_out(cv_session, monkeypatch, capsys):
    candidate = ScrcpyStream("unused", serial="device")
    candidate.port = 47101
    candidate._publish_frame(np.zeros((2, 2, 3), dtype=np.uint8))
    monkeypatch.setattr(cv_session.frames, "stream", candidate)

    def time_out(args, *, timeout):
        assert args[-3:] == ["forward", "--remove", "tcp:47101"]
        raise subprocess.TimeoutExpired(args, timeout)

    monkeypatch.setattr(stream_module, "_run_adb", time_out)
    assert cv_session.frames.get_frame({"waitSeconds": 0})["ok"]
    assert cv_session.frames.stop_stream() == {"ok": True, "running": False}
    assert cv_session.frames.get_frame({"waitSeconds": 0}) == {"ok": False, "error": "stream not started"}
    assert candidate.port is None
    assert "could not remove ADB forward tcp:47101" in capsys.readouterr().err


def test_is_tcp_serial_only_matches_host_port_serials():
    assert _is_tcp_serial("127.0.0.1:5555")
    assert not _is_tcp_serial("emulator-5554")
    assert not _is_tcp_serial(None)


def test_scrcpy_server_command_limits_stream_to_configured_fps():
    stream = ScrcpyStream(
        jar_path="/tmp/scrcpy-server.jar",
        adb_path="/opt/platform-tools/adb",
        serial="127.0.0.1:5555",
        max_size=1920,
        bit_rate=12_000_000,
        max_fps=15,
        display_id=2,
    )

    command = stream._server_command()

    assert "max_size=1920" in command
    assert "video_bit_rate=12000000" in command
    assert "max_fps=15" in command
    assert "display_id=2" in command


def test_scrcpy_defaults_to_main_display_for_existing_callers():
    stream = ScrcpyStream(jar_path="/tmp/scrcpy-server.jar")
    assert "display_id=0" in stream._server_command()


def test_frame_conversion_recovers_mislabeled_android_sdr_metadata(capsys):
    stream = ScrcpyStream(jar_path="/tmp/scrcpy-server.jar")
    pixels = np.full((24, 32, 3), (32, 128, 224), dtype=np.uint8)
    frame = av.VideoFrame.from_ndarray(pixels, format="bgr24").reformat(format="yuv420p")
    frame.colorspace, frame.color_primaries, frame.color_trc = 6, 6, 6
    frame.color_range = 1
    expected = frame.to_ndarray(format="bgr24")
    frame.colorspace, frame.color_primaries, frame.color_trc = 8, 2, 10

    # Reproduce the metadata emitted by the Meizu encoder, without a device.
    with pytest.raises(av.error.OSError) as error:
        frame.to_ndarray(format="bgr24")
    assert error.value.errno == errno.ENOTSUP

    for _ in range(2):
        assert np.array_equal(stream._frame_to_bgr(frame), expected)
        assert (frame.colorspace, frame.color_primaries, frame.color_trc) == (8, 2, 10)
        assert frame.color_range == 1
    assert capsys.readouterr().err.count("using BT.601 for mislabeled SDR frames") == 1


@pytest.mark.parametrize("colorspace,primaries,trc", [(1, 1, 1), (6, 6, 6), (2, 2, 2)])
def test_frame_conversion_preserves_supported_color_metadata(colorspace, primaries, trc, capsys):
    stream = ScrcpyStream(jar_path="/tmp/scrcpy-server.jar")
    pixels = np.full((24, 32, 3), (32, 128, 224), dtype=np.uint8)
    frame = av.VideoFrame.from_ndarray(pixels, format="bgr24").reformat(format="yuv420p")
    frame.colorspace, frame.color_primaries, frame.color_trc = colorspace, primaries, trc

    assert np.array_equal(stream._frame_to_bgr(frame), frame.to_ndarray(format="bgr24"))
    assert (frame.colorspace, frame.color_primaries, frame.color_trc) == (colorspace, primaries, trc)
    assert not capsys.readouterr().err


@pytest.mark.parametrize(
    "error_number,pixel_format,metadata,color_range",
    [
        (errno.EINVAL, "yuv420p", (8, 2, 10), 1),
        (errno.ENOTSUP, "yuv420p", (1, 1, 1), 1),
        (errno.ENOTSUP, "yuv420p10le", (8, 2, 10), 1),
        (errno.ENOTSUP, "yuv420p", (8, 2, 10), 2),
        (errno.ENOTSUP, "yuv420p", (8, 2, 10), 1),
    ],
)
def test_frame_conversion_does_not_mask_other_failures(error_number, pixel_format, metadata, color_range):
    failure = av.error.OSError(error_number, "conversion failed")

    class FailingFrame:
        format = SimpleNamespace(name=pixel_format)

        def __init__(self):
            self.colorspace, self.color_primaries, self.color_trc = metadata
            self.color_range = color_range

        def to_ndarray(self, **kwargs):
            raise failure

    frame = FailingFrame()
    with pytest.raises(av.error.OSError) as error:
        ScrcpyStream(jar_path="/tmp/scrcpy-server.jar")._frame_to_bgr(frame)
    assert error.value is failure
    assert (frame.colorspace, frame.color_primaries, frame.color_trc) == metadata


def test_get_latest_png_preserves_frame_pixels(cv_session, monkeypatch):
    stream = ScrcpyStream(
        jar_path="/tmp/scrcpy-server.jar",
        adb_path="/opt/platform-tools/adb",
        serial="emulator-5554",
    )
    frame = np.array(
        [
            [[0, 32, 255], [255, 64, 0]],
            [[12, 128, 240], [200, 16, 80]],
        ],
        dtype=np.uint8,
    )
    monkeypatch.setattr(stream, "get_latest_bgr", lambda: frame.copy())

    monkeypatch.setattr(cv_session.frames, "stream", stream)
    encoded = base64.b64decode(cv_session.frames.get_frame({"format": "png", "waitSeconds": 0})["pngB64"])
    decoded = cv2.imdecode(np.frombuffer(encoded, dtype=np.uint8), cv2.IMREAD_COLOR)

    assert np.array_equal(decoded, frame)


def test_get_frame_supports_png_and_keeps_jpeg_as_default(cv_session, monkeypatch):
    stream = ScrcpyStream("unused")
    stream.width, stream.height = 1920, 1080
    monkeypatch.setattr(cv_session.frames, "stream", stream)
    for height, options, field in [
        (896, {"format": "png"}, "pngB64"),
        (904, {"quality": 91}, "jpegB64"),
    ]:
        stream._publish_frame(np.zeros((height, 1600, 3), dtype=np.uint8))
        result = cv_session.frames.get_frame(options)
        data = np.frombuffer(base64.b64decode(result[field]), dtype=np.uint8)
        assert cv2.imdecode(data, cv2.IMREAD_COLOR).shape[:2] == (height, 1600)
        assert (result["width"], result["height"]) == (1600, height)
        assert set(result) == {"ok", "width", "height", field}


def test_first_decoded_size_survives_new_frames_before_startup_returns():
    stream = ScrcpyStream("unused")
    stream._startup_deadline = time.monotonic() + 10
    stream.width, stream.height = 1920, 1080
    stream._publish_frame(np.zeros((720, 1280, 3), dtype=np.uint8))
    stream._publish_frame(np.zeros((896, 1600, 3), dtype=np.uint8))
    assert stream.wait_for_first_frame(1) == (1280, 720)
    assert stream.get_latest_bgr().shape[:2] == (896, 1600)


def test_start_stream_forwards_max_fps(cv_session, monkeypatch, tmp_path):
    captured = {}

    class FakeScrcpyStream:
        def __init__(self, **kwargs):
            captured.update(kwargs)

        def start(self):
            return 1920, 1080

        def wait_for_first_frame(self, timeout):
            return 1280, 720

        def is_running(self):
            return True

        def stop(self):
            pass

    jar_path = tmp_path / "scrcpy-server.jar"
    jar_path.write_bytes(b"")
    monkeypatch.setattr(stream_module, "ScrcpyStream", FakeScrcpyStream)
    monkeypatch.setattr(cv_session.frames, "stream", None)

    result = cv_session.frames.start_stream(
        {
            "jarPath": str(jar_path),
            "adbPath": "/opt/platform-tools/adb",
            "maxSize": 1920,
            "bitRate": 12_000_000,
            "maxFps": 15,
            "displayId": 2,
        }
    )

    assert result == {"ok": True, "width": 1280, "height": 720, "displayId": 2}
    assert captured["max_fps"] == 15
    assert captured["display_id"] == 2


def test_stream_connects_control_after_video_dummy_before_metadata(monkeypatch):
    order = []

    class FakeSocket:
        def setsockopt(self, *args):
            pass

        def shutdown(self, *args):
            pass

        def close(self):
            order.append("close")

    video = FakeSocket()
    control = FakeSocket()
    stream = ScrcpyStream("unused", control=True)
    monkeypatch.setattr(stream_module, "_ensure_tcp_connected", lambda *args: None)
    monkeypatch.setattr(stream_module, "_run_adb", lambda *args, **kwargs: None)
    monkeypatch.setattr(stream, "_push_jar", lambda: None)
    monkeypatch.setattr(stream, "_adb_forward_add", lambda: 12345)
    monkeypatch.setattr(stream, "_spawn_server", lambda: None)

    def video_connect():
        order.append("video-dummy")
        return video

    def control_connect(*args, **kwargs):
        order.append("control")
        return control

    def metadata():
        assert stream._control is not None
        order.append("metadata")
        stream.width, stream.height = 1920, 1080

    monkeypatch.setattr(stream, "_connect_and_handshake_dummy", video_connect)
    monkeypatch.setattr(stream_module.socket, "create_connection", control_connect)
    monkeypatch.setattr(stream, "_read_device_meta", metadata)
    monkeypatch.setattr(stream, "_decode_loop", lambda: None)
    try:
        assert stream.start() == (1920, 1080)
        assert order == ["video-dummy", "control", "metadata"]
        assert stream.control_info()["version"] == 1
        assert "control=true" in stream._server_command()
        assert "power_on=false" in stream._server_command()
    finally:
        stream.stop()
    assert stream.control_info() is None
    assert order.count("close") == 2


def test_control_startup_failure_retries_video_only(cv_session, monkeypatch, tmp_path):
    attempts = []
    stopped = []

    class FakeScrcpyStream(ScrcpyStream):
        def __init__(self, **options):
            super().__init__(**options)
            self.options = options

        def start(self):
            attempts.append(self.options)
            if self.options["control"]:
                self.startup_stage = "control_handshake"
                raise OSError("control unavailable")
            return 1920, 1080

        def stop(self):
            stopped.append(self.options["control"])

        def wait_for_first_frame(self, timeout):
            return 1920, 1080

        def is_running(self):
            return True

        def control_info(self):
            return None

    jar = tmp_path / "server.jar"
    jar.touch()
    monkeypatch.setattr(stream_module, "ScrcpyStream", FakeScrcpyStream)
    monkeypatch.setattr(stream_startup, "_log_device_diagnostics", lambda *args: None)
    monkeypatch.setattr(cv_session.frames, "stream", None)
    result = cv_session.frames.start_stream(
        {"jarPath": str(jar), "serial": "device", "displayId": 2, "control": True}
    )
    assert result == {"ok": True, "width": 1920, "height": 1080, "displayId": 2, "control": None}
    assert [attempt["control"] for attempt in attempts] == [True, False]
    assert all(attempt["display_id"] == 2 and attempt["serial"] == "device" for attempt in attempts)
    assert stopped == [True]


@pytest.mark.parametrize("retry", [False, True])
def test_repl_waits_for_retry_decision_before_starting_again(
    cv_session, monkeypatch, tmp_path, capsys, retry
):
    attempts = []
    stopped = []

    class FirstHandshakeFails(ScrcpyStream):
        def start(self):
            attempts.append(self.control_enabled)
            if len(attempts) == 1:
                self.startup_stage = "video_handshake"
                raise OSError("first connection closed")
            return 1920, 1080

        def stop(self):
            stopped.append(self.control_enabled)

        def wait_for_first_frame(self, timeout):
            return 1920, 1080

        def is_running(self):
            return True

    jar = tmp_path / "server.jar"
    jar.touch()
    commands = [
        {
            "id": 1,
            "cmd": "start_stream",
            "jarPath": str(jar),
            "serial": "device",
            "control": True,
            "confirmRetry": True,
        },
        {"id": 1, "retry": retry},
        {"id": 2, "cmd": "ping"},
    ]
    monkeypatch.setattr(sys, "stdin", io.StringIO("\n".join(map(json.dumps, commands))))
    monkeypatch.setattr(stream_module, "ScrcpyStream", FirstHandshakeFails)
    monkeypatch.setattr(stream_startup.time, "sleep", lambda _: None)
    monkeypatch.setattr(stream_startup, "_log_device_diagnostics", lambda *args: None)
    monkeypatch.setattr(cv_session.frames, "stream", None)

    repl._main_repl(cv_session)

    pending, result, ping = map(json.loads, capsys.readouterr().out.splitlines())
    assert pending == {"id": 1, "retryReady": True}
    assert result["id"] == 1 and result["ok"] is retry
    assert result.get("cancelled", False) is not retry
    assert attempts == ([True, False] if retry else [True])
    assert stopped == [True]
    assert (cv_session.frames.stream is not None) is retry
    assert ping["id"] == 2 and ping["ok"]


@pytest.mark.parametrize("failure", ["push", "crash", "permission"])
def test_startup_retry_preserves_device_and_reports_actual_failure(
    cv_session, monkeypatch, tmp_path, capsys, failure
):
    attempts = []
    stopped = []
    diagnostics = []

    class FailingStream(ScrcpyStream):
        def start(self):
            attempts.append((self.serial, self.display_id, self.control_enabled))
            if failure == "push" and len(attempts) == 1:
                self.startup_stage = "adb_push"
                raise RuntimeError("protocol fault: failed to read stat response")
            if failure == "permission":
                self.startup_stage = "adb_push"
                raise RuntimeError("remote Permission denied")
            self.startup_stage = "first_frame"
            return 1920, 1080

        def wait_for_first_frame(self, timeout):
            if failure == "crash":
                self._server_proc = SimpleNamespace(poll=lambda: 139)
                self._server_log.append("Segmentation fault")
                self._decode_exit = "reading video packet header: scrcpy socket closed"
                return None
            return 1920, 1080

        def is_running(self):
            return failure == "push"

        def stop(self):
            stopped.append(self.startup_stage)

    jar = tmp_path / "server.jar"
    jar.touch()
    monkeypatch.setattr(stream_module, "ScrcpyStream", FailingStream)
    monkeypatch.setattr(stream_startup.time, "sleep", lambda _: None)
    monkeypatch.setattr(cv_session.frames, "stream", None)
    monkeypatch.setattr(stream_startup, "_probe", lambda _: {"error": "diagnostic wait timed out"})

    def collect_diagnostics(options, emulator, mash_version, collect_crash):
        diagnostics.append((options["serial"], emulator, mash_version, collect_crash))
        raise OSError("diagnostic unavailable")

    monkeypatch.setattr(stream_startup, "_log_device_diagnostics", collect_diagnostics)
    result = cv_session.frames.start_stream(
        {
            "jarPath": str(jar),
            "serial": "emulator-5554",
            "displayId": 2,
            "control": True,
            "emulatorName": "MuMu",
            "mashVersion": "0.0.1",
        }
    )
    logs = capsys.readouterr().err
    assert attempts == [("emulator-5554", 2, True)] * (1 if failure == "permission" else 2)
    assert diagnostics == [("emulator-5554", "MuMu", "0.0.1", failure == "crash")]
    assert "diagnostic unavailable" in logs
    if failure == "push":
        assert result["ok"] and cv_session.frames.stream is not None
        assert stopped == ["adb_push"]
        assert "failed to read stat response" in logs and "recovered" in logs
        assert "diagnostic wait timed out" in logs
    elif failure == "crash":
        assert not result["ok"] and cv_session.frames.stream is None
        assert "Segmentation fault" in result["error"] and "已自动重试 1 次" in result["error"]
        assert "15" not in result["error"]
        assert '"serverExitCode": 139' in logs and "scrcpy socket closed" in logs
        assert stopped == ["first_frame", "first_frame"]
    else:
        assert not result["ok"] and "remote Permission denied" in result["error"]
        assert stopped == ["adb_push"]


@pytest.mark.parametrize(
    ("first_failure", "exit_during_probe"),
    [
        ("video_handshake", "decoder"),
        ("video_handshake", "server"),
        ("adb_push", "server"),
        ("video_handshake", None),
    ],
)
def test_retry_checks_stream_liveness_after_diagnostics(
    cv_session,
    monkeypatch,
    tmp_path,
    capsys,
    first_failure,
    exit_during_probe,
):
    attempts = []
    stopped = []
    diagnostics = []
    crash_probes = []
    decoder_alive = True
    server_exit = None

    class StreamExitsDuringProbes(ScrcpyStream):
        def start(self):
            attempts.append(self)
            if len(attempts) == 1:
                self.startup_stage = first_failure
                raise ConnectionError("first connection closed")
            self.startup_stage = "first_frame"
            self._decode_thread = SimpleNamespace(is_alive=lambda: decoder_alive)
            self._server_proc = SimpleNamespace(poll=lambda: server_exit)
            self._publish_frame(np.zeros((2, 2, 3), dtype=np.uint8))
            return 1920, 1080

        def wait_for_first_frame(self, timeout):
            assert self.get_latest_bgr() is not None
            return 2, 2

        def stop(self):
            stopped.append(self)

    def collect_diagnostics(options, emulator, mash_version, collect_crash):
        nonlocal decoder_alive, server_exit
        assert attempts[-1].get_latest_bgr() is not None
        diagnostics.append(collect_crash)
        if exit_during_probe == "decoder":
            decoder_alive = False
        elif exit_during_probe == "server":
            server_exit = 1

    def probe(args):
        if "logcat" in args:
            crash_probes.append(args[:3])
        return {}

    jar = tmp_path / "server.jar"
    jar.touch()
    monkeypatch.setattr(stream_module, "ScrcpyStream", StreamExitsDuringProbes)
    monkeypatch.setattr(stream_startup.time, "sleep", lambda _: None)
    monkeypatch.setattr(stream_startup, "_probe", probe)
    monkeypatch.setattr(stream_startup, "_log_device_diagnostics", collect_diagnostics)
    monkeypatch.setattr(cv_session.frames, "stream", None)

    result = cv_session.frames.start_stream({"jarPath": str(jar), "serial": "device"})
    assert len(attempts) == 2
    assert diagnostics == [first_failure != "adb_push"]
    assert crash_probes == ([["adb", "-s", "device"]] if first_failure == "adb_push" else [])
    logs = capsys.readouterr().err
    if exit_during_probe is None:
        assert result["ok"] is True
        assert cv_session.frames.get_frame({"waitSeconds": 0})["ok"] is True
        assert stopped == attempts[:1]
        assert "[scrcpy-startup] recovered" in logs
    else:
        assert result["ok"] is False
        assert "中断" in result["error"] or "已结束" in result["error"]
        assert "已自动重试 1 次" in result["error"]
        assert cv_session.frames.get_frame({"waitSeconds": 0}) == {"ok": False, "error": "stream not started"}
        assert stopped == attempts
        assert '"attempt": 2' in logs and "attemptFailed" in logs
        assert "[scrcpy-startup] recovered" not in logs


def test_failure_diagnostics_include_android_version_emulator_and_matching_crash(monkeypatch, capsys):
    calls = []

    def adb(args, *, check, timeout):
        assert not check and timeout == 2
        calls.append(args)
        if args[-1] == "version":
            output = "Android Debug Bridge version 1.0.41"
        elif args[-1] == "server-status":
            output = "Server version: 36.0.2"
        elif args[-1] == "get-state":
            output = "device"
        elif "shell" in args:
            assert "wm size -d 2" in args[-1]
            output = (
                "ro.build.version.release=16\nro.build.version.sdk=36\n"
                "ro.product.manufacturer=BlueStacks\nPhysical size: 1080x1920"
            )
        else:
            assert "logcat" in args and "crash" in args
            entries = [
                ("100  100 F AndroidRuntime", "FATAL EXCEPTION: unrelated"),
                ("200  200 F AndroidRuntime", "FATAL EXCEPTION: main"),
                ("100  100 F AndroidRuntime", "Process: unrelated.app, PID: 100"),
                (
                    "100  100 F AndroidRuntime",
                    "java.lang.IllegalStateException: SurfaceFlinger did not reply",
                ),
                ("100  100 F AndroidRuntime", "at com.genymobile.scrcpy.Server.main(Unrelated.java:9)"),
                ("200  200 F AndroidRuntime", "Process: app_process, PID: 200"),
                ("200  200 F AndroidRuntime", "at com.genymobile.scrcpy.Server.main(Server.java:1)"),
                ("300  300 F DEBUG", "*** *** *** unrelated"),
                ("300  300 F DEBUG", "Cmdline: surfaceflinger.unrelated"),
                ("300  300 F DEBUG", "#00 pc 00001234 /system/lib64/libsurfaceflinger.so"),
                ("300  300 F DEBUG", "*** *** *** scrcpy"),
                ("300  300 F DEBUG", "Cmdline: /system/bin/app_process64 / com.genymobile.scrcpy.Server 2.7"),
                ("300  300 F DEBUG", "signal 11 (SIGSEGV)"),
                ("400  400 F DEBUG", "*** *** *** media service"),
                ("400  400 F DEBUG", "Cmdline: /vendor/bin/hw/android.hardware.media.c2@1.2-service"),
                ("400  400 F DEBUG", "media service tombstone"),
            ]
            output = "\n".join(f"12-05 11:10:09.000 {reporter}: {message}" for reporter, message in entries)
        return subprocess.CompletedProcess(args, 0, output, "")

    monkeypatch.setattr(stream_module, "_run_adb", adb)
    options = {
        "adb_path": "bundled-adb",
        "serial": "device",
        "display_id": 2,
        "max_size": 1920,
        "bit_rate": 12_000_000,
        "max_fps": 15,
    }
    stream_startup._log_device_diagnostics(options, None, "0.0.1", True)
    logs = capsys.readouterr().err
    assert all(args[:3] == ["bundled-adb", "-s", "device"] for args in calls[2:])
    assert '"androidVersion": "16"' in logs and '"androidSdk": "36"' in logs
    assert '"emulator": "BlueStacks"' in logs and "Physical size: 1080x1920" in logs
    assert "SIGSEGV" in logs and "Server.java:1" in logs
    assert "media service tombstone" in logs
    assert "unrelated" not in logs and "Unrelated.java" not in logs
    assert "SurfaceFlinger did not reply" not in logs and "libsurfaceflinger.so" not in logs


@pytest.mark.parametrize("segments", [(25, 25), (15, 15, 15)])
def test_fragmented_startup_metadata_cannot_exceed_attempt_deadline(monkeypatch, segments):
    now = 0.0
    payload = b"Android".ljust(64, b"\0") + struct.pack(">4sII", b"h264", 1920, 1080)
    chunks = (
        [payload[:64], payload[64:]]
        if len(segments) == 2
        else [
            payload[:32],
            payload[32:64],
            payload[64:],
        ]
    )

    class SlowSocket:
        def settimeout(self, timeout):
            self.timeout = timeout

        def recv(self, size):
            nonlocal now
            delay, chunk = next(receives)
            now += min(delay, self.timeout)
            if delay > self.timeout:
                raise socket.timeout("no metadata before deadline")
            assert len(chunk) <= size
            return chunk

    receives = iter(zip(segments, chunks))
    monkeypatch.setattr(stream_module.time, "monotonic", lambda: now)
    candidate = ScrcpyStream("unused")
    candidate._sock = SlowSocket()
    candidate._startup_deadline = stream_module.STARTUP_ATTEMPT_SECONDS

    with pytest.raises(TimeoutError):
        candidate._read_device_meta()
    assert now == stream_module.STARTUP_ATTEMPT_SECONDS


def test_first_frame_wait_ends_when_server_exits_even_if_decoder_is_still_running(monkeypatch):
    candidate = ScrcpyStream("unused.jar")
    candidate._startup_deadline = time.monotonic() + 20.0
    candidate._server_proc = SimpleNamespace(poll=lambda: 139)
    candidate._decode_thread = SimpleNamespace(is_alive=lambda: True)
    monkeypatch.setattr(time, "sleep", lambda _: pytest.fail("waited for an exited server"))

    assert not candidate.wait_for_first_frame(15.0)
    assert candidate.startup_evidence()["serverExitCode"] == 139


@pytest.mark.parametrize("sdk,enabled", [("28", False), ("29", True), ("unknown", False)])
def test_secondary_display_control_requires_android_10(monkeypatch, sdk, enabled):
    stream = ScrcpyStream("unused", display_id=2, control=True)
    monkeypatch.setattr(stream_module, "_ensure_tcp_connected", lambda *args: None)

    def getprop(args, *, timeout):
        assert args[-3:] == ["shell", "getprop", "ro.build.version.sdk"]
        assert timeout == 2.0
        return SimpleNamespace(stdout=sdk)

    monkeypatch.setattr(stream, "_run_adb", getprop)

    def stop_after_capability_check():
        raise RuntimeError("end of offline capability test")

    monkeypatch.setattr(stream, "_push_jar", stop_after_capability_check)
    with pytest.raises(RuntimeError, match="end of offline"):
        stream.start()
    assert stream.control_enabled is enabled

"""Start scrcpy, recover once on the same transport, and report startup evidence."""

import json
import re
import subprocess
import sys
import time
from collections.abc import Callable

from mash_cv import stream


_ANDROID_PROPERTIES = {
    "ro.build.version.release": "androidVersion",
    "ro.build.version.sdk": "androidSdk",
    "ro.build.version.security_patch": "securityPatch",
    "ro.build.fingerprint": "buildFingerprint",
    "ro.product.manufacturer": "manufacturer",
    "ro.product.brand": "brand",
    "ro.product.model": "model",
    "ro.product.device": "device",
    "ro.product.name": "product",
    "ro.product.cpu.abilist": "abis",
    "ro.hardware": "hardware",
    "ro.boot.hardware": "bootHardware",
    "ro.kernel.qemu": "qemu",
    "ro.boot.qemu": "bootQemu",
    "sys.boot_completed": "bootCompleted",
}

_STAGE_MESSAGES = {
    "adb_connection": "连接 ADB 失败",
    "adb_push": "ADB 上传 scrcpy 服务失败",
    "adb_forward": "ADB 建立 scrcpy 端口转发失败",
    "server_launch": "启动设备端 scrcpy 失败",
    "video_handshake": "scrcpy 视频握手失败",
    "control_handshake": "scrcpy 触控连接失败",
    "video_metadata": "读取 scrcpy 视频信息失败",
}
_ADB_STAGES = ("adb_connection", "adb_push", "adb_forward")

_CRASH_SERVICE = re.compile(
    r"com\.genymobile\.scrcpy\.Server|media\.codec|mediaserver|android\.hardware\.media\."
    r"|surfaceflinger|\[scrcpy\]", re.IGNORECASE,
)


_CRASH_LINE = re.compile(
    r"^\s*\d\d-\d\d \d\d:\d\d:\d\d\.\d+\s+(\d+)\s+(\d+)\s+[A-Z]\s+([^:]+):\s*(.*)$",
)


def _matching_crash_lines(output: str) -> list[str]:
    # Logcat can interleave reporters. Track each reporter's current record and
    # omit fragments that started before the bounded crash buffer.
    reports = []
    active = {}
    for line in output.splitlines():
        match = _CRASH_LINE.match(line)
        if match is None:
            continue
        pid, tid, tag, message = match.groups()
        tag = tag.strip()
        reporter = (pid, tid, tag)
        if (tag == "AndroidRuntime" and message.startswith("FATAL EXCEPTION:")) or (
            tag == "DEBUG" and message.startswith("*** *** ***")
        ):
            active[reporter] = []
            reports.append(active[reporter])
        if reporter in active:
            active[reporter].append(line)
    return [
        line for report in reports if any(_CRASH_SERVICE.search(line) for line in report)
        for line in report
    ]


def _log(event: str, details: dict) -> None:
    print(f"[scrcpy-startup] {event} {json.dumps(details, ensure_ascii=False)}", file=sys.stderr, flush=True)


def _probe(args: list[str]) -> dict:
    try:
        result = stream._run_adb(args, check=False, timeout=2.0)
    except subprocess.TimeoutExpired as exc:
        return {
            "error": "诊断命令超时",
            "output": (exc.output or b"").decode("utf-8", errors="replace").strip(),
            "stderr": (exc.stderr or b"").decode("utf-8", errors="replace").strip()[-2048:],
        }
    except OSError as exc:
        return {"error": str(exc)}
    report = {"exitCode": result.returncode, "output": result.stdout.strip()}
    if result.stderr.strip():
        report["stderr"] = result.stderr.strip()[-2048:]
    return report


def _emulator_name(hint: str | None, serial: str, android: dict) -> str | None:
    if hint:
        return hint
    identity = " ".join(android.get(key, "") for key in (
        "manufacturer", "brand", "model", "device", "product", "hardware", "bootHardware",
    )).lower()
    for marker, name in (("mumu", "MuMu"), ("bluestacks", "BlueStacks"), ("ldplayer", "LDPlayer"),
                         ("nox", "NoxPlayer"), ("genymotion", "Genymotion"), ("memu", "MEmu")):
        if re.search(rf"\b{marker}\b", identity):
            return name
    if serial.startswith("emulator-") or android.get("qemu") == "1" or android.get("bootQemu") == "1":
        return "模拟器（厂商未识别）"
    return None


def _log_device_diagnostics(
    options: dict, emulator_hint: str | None, mash_version: str | None, collect_crash: bool,
) -> None:
    adb_path = options["adb_path"]
    serial = options["serial"]
    _log("runtime", {
        "adbVersion": _probe([adb_path, "version"]),
        "adbServer": _probe([adb_path, "server-status"]),
        "mashVersion": mash_version,
        "scrcpyVersion": stream.SCRCPY_VERSION,
        "pythonVersion": sys.version.split()[0],
        "opencvVersion": stream.cv2.__version__,
        "pyavVersion": stream.av.__version__,
        "ffmpegLibraries": stream.av.library_versions,
        "serial": serial,
        "codec": "h264",
        "displayId": options["display_id"],
        "maxSize": options["max_size"],
        "bitRate": options["bit_rate"],
        "maxFps": options["max_fps"],
    })
    if not serial:
        _log("device", {"error": "无法确认 ADB 目标设备", "emulator": emulator_hint})
        return

    adb = stream._adb_base(adb_path, serial)
    state = _probe(adb + ["get-state"])
    # Keep this allowlist narrow. A complete getprop dump can contain identifiers.
    properties = " ".join(_ANDROID_PROPERTIES)
    display = f" -d {options['display_id']}" if options["display_id"] else ""
    command = (
        f"for p in {properties}; do printf '%s=%s\\n' \"$p\" \"$(getprop \"$p\")\"; done; "
        f"wm size{display}; wm density{display}"
    )
    if not emulator_hint:
        command += "; if dumpsys display | grep -qi 'mumuscreen'; then echo emulator=MuMu; fi"
    device = _probe(adb + ["shell", command])
    display_info = []
    android = {}
    for line in device.pop("output", "").splitlines():
        prop, _, value = line.partition("=")
        if prop in _ANDROID_PROPERTIES:
            if value.strip():
                android[_ANDROID_PROPERTIES[prop]] = value.strip()[:512]
        elif line == "emulator=MuMu":
            emulator_hint = "MuMu"
        elif line.strip():
            display_info.append(line[:512])
    _log("device", {"state": state, "android": android, "display": display_info,
                    "emulator": _emulator_name(emulator_hint, serial, android), "probe": device})

    if collect_crash:
        crash = _probe(adb + ["logcat", "-b", "crash", "-d", "-t", "160", "-v", "threadtime"])
        relevant = _matching_crash_lines(crash.pop("output", ""))
        _log("androidCrash", {**crash, "matchingLines": len(relevant)})
        for line in "\n".join(relevant)[-16000:].splitlines():
            print(f"[scrcpy-android-crash] {line}", file=sys.stderr, flush=True)


def _failure_summary(evidence: dict, elapsed: float, warmup: float) -> str:
    stage = evidence["stage"]
    server_crashed = any("segmentation fault" in line.lower() for line in evidence["serverLog"])
    if server_crashed or evidence["serverExitCode"] == 139:
        return "设备端 scrcpy 崩溃（Segmentation fault）"
    if evidence["serverExitCode"] is not None:
        return f"scrcpy 视频会话已结束（ADB shell 退出码 {evidence['serverExitCode']}）"
    if stage != "first_frame":
        return _STAGE_MESSAGES[stage]
    if not evidence["decoderAlive"]:
        return "scrcpy 视频流在首帧解出前中断"
    return f"scrcpy 首帧未就绪（本次启动用时 {elapsed:.1f} 秒，首帧等待上限 {warmup:g} 秒）"


def _report_diagnostics(
    options: dict, emulator_hint: str | None, mash_version: str | None, failed_stages: list[str],
) -> None:
    try:
        collect_crash = any(stage not in _ADB_STAGES for stage in failed_stages)
        _log_device_diagnostics(options, emulator_hint, mash_version, collect_crash)
    except Exception as exc:  # noqa: BLE001
        _log("diagnosticsFailed", {"error": str(exc)})


def _can_retry(stage: str, error: Exception | None) -> bool:
    detail = str(error).lower()
    if any(marker in detail for marker in (
        "permission denied", "operation not permitted", "read-only file system",
        "no space left", "unauthorized",
    )) or isinstance(error, FileNotFoundError):
        return False
    if stage in _ADB_STAGES:
        return isinstance(error, (ConnectionError, TimeoutError, subprocess.TimeoutExpired)) or any(
            marker in detail for marker in (
                "protocol fault", "device offline", "device not found", "failed to get feature set",
                "connect failed", "closed", "connection reset", "broken pipe",
            )
        ) or bool(
            re.search(r"device ['\"].+?['\"] not found", detail)
        )
    return True


def start_with_retry(
    options: dict, control: bool, warmup: float, emulator_hint: str | None, mash_version: str | None,
    retry_allowed: Callable[[], bool] | None = None,
) -> tuple[stream.ScrcpyStream | None, dict]:
    """Keep the selected device and display fixed through both attempts."""
    requested_control = control
    failed_stages = []
    for attempt in (1, 2):
        candidate = stream.ScrcpyStream(**options, control=control)
        started = time.monotonic()
        error = None
        success = False
        frame_wait_started = None
        try:
            width, height = candidate.start()
            frame_wait_started = time.monotonic()
            success = candidate.wait_for_first_frame(warmup)
        except Exception as exc:  # noqa: BLE001
            error = exc
        if success:
            if failed_stages:
                _log("recovered", {"attempt": attempt, "control": control, "width": width, "height": height})
                _report_diagnostics(options, emulator_hint, mash_version, failed_stages)
            result = {"ok": True, "width": width, "height": height, "displayId": options["display_id"]}
            if requested_control:
                result["control"] = candidate.control_info()
            return candidate, result

        finished = time.monotonic()
        elapsed = finished - started
        evidence = candidate.startup_evidence()
        stage = evidence["stage"]
        summary = _failure_summary(evidence, elapsed, warmup)
        if frame_wait_started is not None:
            evidence["firstFrameWaitMs"] = round((finished - frame_wait_started) * 1000)
        _log("attemptFailed", {"attempt": attempt, "elapsedMs": round(elapsed * 1000),
                               "serial": options["serial"], "displayId": options["display_id"],
                               "summary": summary, "error": str(error) if error else None, **evidence})
        failed_stages.append(stage)
        try:
            candidate.stop()
        except Exception as exc:  # noqa: BLE001
            _log("cleanupFailed", {"attempt": attempt, "error": str(exc)})

        if attempt == 2 or not _can_retry(stage, error) or not options["serial"]:
            break
        if stage in ("control_handshake", "video_handshake", "video_metadata", "server_launch"):
            control = False
        time.sleep(0.3)
        if stage in _ADB_STAGES:
            adb = stream._adb_base(options["adb_path"], options["serial"])
            _log("retryDevice", _probe(adb + ["wait-for-device"]))
        if retry_allowed is not None and not retry_allowed():
            return None, {"ok": False, "cancelled": True, "error": "scrcpy startup cancelled"}
        _log("retry", {"attempt": attempt + 1, "control": control, "serial": options["serial"]})

    _report_diagnostics(options, emulator_hint, mash_version, failed_stages)
    detail = str(error) if error else evidence["decoderExit"] or evidence["decoderError"]
    if detail:
        summary += f"（{detail}）"
    if len(failed_stages) > 1:
        summary += "。已自动重试 1 次"
    return None, {"ok": False, "error": summary, "diagnosticsLogged": True}

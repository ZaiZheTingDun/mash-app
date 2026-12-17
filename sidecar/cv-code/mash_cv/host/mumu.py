"""Verify the Android transport and identify MuMu's Windows capture surface."""

import ctypes
import json
import re
import subprocess
import uuid

from .process import clean_external_env, external_process_scope, hidden_process_options


class AmbiguousMuMuWindow(RuntimeError):
    pass


class UnmatchedMuMuDevice(RuntimeError):
    pass


def _query(program: str, *args: str) -> str:
    with external_process_scope():
        return subprocess.run(
            [program, *args], check=True, capture_output=True, text=True,
            encoding="utf-8", errors="replace", timeout=4,
            env=clean_external_env(), **hidden_process_options(),
        ).stdout


def _boot_id(output: str) -> str | None:
    for line in output.splitlines():
        try:
            return str(uuid.UUID(line.strip()))
        except ValueError:
            pass
    return None


def verify_device(target: dict, adb_path: str, serial: str) -> None:
    if not adb_path or not serial:
        raise UnmatchedMuMuDevice("MuMu capture requires the selected ADB transport")
    boot_file = "/proc/sys/kernel/random/boot_id"
    try:
        adb_boot = _boot_id(_query(adb_path, "-s", serial, "shell", "cat", boot_file))
        instance_boot = _boot_id(_query(
            target["manager"], "adb", "--vmindex", str(target["vmIndex"]),
            "--cmd", f"shell cat {boot_file}",
        ))
    except (OSError, subprocess.SubprocessError) as exc:
        raise UnmatchedMuMuDevice(
            f"无法确认所选 ADB 设备与 MuMu 实例的对应关系 ({exc})"
        ) from exc
    if adb_boot is None or adb_boot != target["bootId"] or instance_boot != adb_boot:
        raise UnmatchedMuMuDevice("所选 ADB 设备与 MuMu 实例已不匹配，请重新启动取帧")


def visible_packages(activities: str) -> dict[int, set[str]]:
    packages: dict[int, set[str]] = {}
    current_display = None
    for line in activities.splitlines():
        display = re.match(r"Display #(\d+)\b", line)
        if display:
            current_display = int(display[1])
        elif current_display is not None and "topResumedActivity=" in line:
            activity = re.search(r"\bu\d+ ([^\s/]+)/", line)
            if activity:
                packages.setdefault(current_display, set()).add(activity[1])
    return packages


def window_identity(target: dict, adb_path: str, serial: str, display_id: int) -> tuple[int, str]:
    verify_device(target, adb_path, serial)
    manager = target["manager"]
    index = str(target["vmIndex"])
    info = json.loads(_query(manager, "info", "--vmindex", index))
    if not info.get("is_android_started") or str(info.get("index")) != index:
        raise RuntimeError("MuMu 实例已更改")
    apps = json.loads(_query(manager, "control", "--vmindex", index, "app", "info", "--installed"))
    name = apps.get(target["package"], {}).get("app_name")
    instance_name = info.get("name")
    pid = info.get("pid")
    if not name or not instance_name or not isinstance(pid, int) or pid <= 0:
        raise RuntimeError("无法确定目标应用的 MuMu 窗口名称")
    activities = _query(adb_path, "-s", serial, "shell", "dumpsys", "activity", "activities")
    visible = visible_packages(activities)
    if target["package"] not in visible.get(display_id, ()):
        raise RuntimeError(f"无法确认目标应用位于显示屏 {display_id}")
    if any(target["package"] in packages for screen, packages in visible.items()
           if screen != display_id):
        raise AmbiguousMuMuWindow(
            f"「{name}」在多块 MuMu 显示屏上运行，请只保留目标窗口后重试"
        )
    other_packages = set().union(*visible.values()) - {target["package"]}
    if any((apps.get(package, {}).get("app_name") or "").casefold() == name.casefold()
           for package in other_packages):
        raise AmbiguousMuMuWindow(
            f"当前 MuMu 实例中有多个应用名为「{name}」，请只保留目标窗口后重试"
        )
    return pid, f"{name} - {instance_name}"


def window_owner(hwnd: int) -> int:
    get_pid = ctypes.windll.user32.GetWindowThreadProcessId
    get_pid.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_ulong)]
    get_pid.restype = ctypes.c_ulong
    pid = ctypes.c_ulong()
    get_pid(hwnd, ctypes.byref(pid))
    return pid.value


def is_child(parent: int, child: int) -> bool:
    check = ctypes.windll.user32.IsChild
    check.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    check.restype = ctypes.c_int
    return bool(check(parent, child))

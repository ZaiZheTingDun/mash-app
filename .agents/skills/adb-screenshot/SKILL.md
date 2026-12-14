---
name: adb-screenshot
description: 通过 ADB 获取已连接的 Android 设备或模拟器的当前画面，保存为 PNG。用户要求截取、保存或查看设备实时画面时使用。
---

# 通过 ADB 截图

1. 运行 `adb devices -l`。如果 PATH 中找不到 `adb`，检查已配置的 Android SDK 下的 `platform-tools/adb`。用户指定了序列号且设备状态为 `device` 时，使用该设备。用户未指定目标且只有一台设备就绪时，直接选用。若有多台设备就绪且目标不明确，询问要使用的序列号。若目标离线、未授权或不在列表中，如实说明。
2. 使用 `adb -s` 指定所选设备。运行示例前，将 `serial` 设为该设备的序列号。若 ADB 位于 PATH 之外，使用已找到的实际路径。

   ```sh
   shot_dir=$(mktemp -d "${TMPDIR:-/tmp}/adb-screenshot.XXXXXX") || exit 1
   shot="$shot_dir/screenshot.png"
   if adb -s "$serial" exec-out screencap -p > "$shot" && [ -s "$shot" ]; then
     printf '%s\n' "$shot"
   else
     rm -f "$shot"
     rmdir "$shot_dir"
     printf '%s\n' 'ADB screenshot failed or returned no data.' >&2
     exit 1
   fi
   ```

3. 用图片查看器或本地 PNG 解码器确认文件能正常打开。截图失败或无法解码时，报告错误，不要将该文件作为截图展示。用户指定了保存位置时，将验证通过的 PNG 保存到那里。在 Codex 桌面端用 Markdown 图片语法和绝对路径展示截图。若用户只要求保存，提供路径即可。

# Design

## Context

macOS 原生菜单和 Windows 标题栏都发送 `save-adb-screenshot-requested`。前端调用无参数的 `save_device_screenshot`，由 Rust 在 `src-tauri/src/device/manager/screenshot.rs` 采集 PNG，释放设备租约和 I/O 预留后打开保存对话框。当前固定名称只用于 `set_file_name`。

## Goals / Non-Goals

**Goals**

让每张截图的默认名和采集时的账号、时间对应，且命名逻辑可脱离设备和原生对话框测试。

**Non-Goals**

不改变设备连接、截图编码、用户确认后的写入路径或同名文件处理方式。不增加跨账号计数器或文件名设置。

## Decisions

1. **在采集开始时取值。** 设备连接成功后，在调用 `screenshot_png` 前从发起命令的 `ProfileApp` 复制当前 `Server` 值，立即释放状态锁，并记录电脑本地时间。这样既避免前端传入过期的服区，也避免将用户确认保存的时刻误作截图时间。
2. **按电脑本地时间格式化到秒。** 将 `Cargo.lock` 中已有的 `chrono` 声明为 Rust 直接依赖。用 `chrono::Local::now()` 获取当地日期时间，向命名纯函数传入 `Server` 和本地 `NaiveDateTime`，便于固定测试时间。用 `Server::dir_token()`、连字符、`%Y%m%d%H%M%S` 和 `.png` 拼出 `cn-20261231230305.png`。配置导出使用 UTC 并在日期和时间间加连字符，保持其格式不变。
3. **仅预填对话框。** 将生成的名称传给共享命令中的 `set_file_name`。继续由 `save_png` 和 `with_png_extension` 处理用户确认的路径，避免在写入阶段重建名称而覆盖手动修改。无需调整平台菜单、IPC 或设备驱动。

## Risks / Trade-offs

- 同一服区在同一秒内多次截图或本地时钟回拨时可能重名 → 保留原生保存对话框的同名处理及改名能力，不自动追加序号。
- 纯函数测试无法覆盖原生对话框的实际预填效果 → 在可用的 Windows 和 macOS 环境用模拟器核对菜单入口、默认名和改名结果。

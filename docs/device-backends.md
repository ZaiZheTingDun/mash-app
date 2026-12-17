# 设备连接后端

## 连接与选择

在右下角打开游戏连接弹窗。**通用**沿用已有的 ADB 设备选择、地址和触控设置。Windows 上还可以选择 **MuMu**。如果只发现一个安装目录，Mash 会直接使用它。否则可以点击「发现安装目录」或「浏览…」。首次选择时只有一个实例运行，Mash 会自动选中它。多个实例同时运行时请点「选择设备」。

MuMu 的状态栏反映实例运行状态。开始任务前需在所选实例中打开 FGO。预览和保存截图可以读取模拟器桌面。启动任务时重新查找运行中的游戏，再由 SDK 解析对应显示屏。如果实例停止或被删除，Mash 保留原选择，等待用户重新连接或手动更换。

每个账号的 `device_connection.json` 保存连接方式、MuMu 安装目录、实例编号和配置版本。通用连接继续使用 `adb_settings.json` 和 `emulator_settings.json`。首次升级缺少新文件时沿用通用连接。已保存的连接无法读取时返回错误。切换连接方式不会清空另一种方式的设备选择。

### 通用连接下的 MuMu 视频流

Windows 上使用通用连接时，Mash 会通过启动标识（`boot_id`）核对 ADB 设备与 MuMu 实例。能唯一确认实例、游戏包名和显示屏时，[默认配置](../sidecar/cv-code/mash_cv/capture_config.json)优先尝试渲染器 IPC。首帧不可用或运行中持续黑屏时，尝试读取该实例中与应用名匹配的独立窗口。出现同名应用、多个窗口或多个渲染区域时，操作日志会提示用户只保留目标窗口。启动时无法确认取帧目标或两种方式都不可用时，仍在原设备和显示屏上启动 scrcpy。

这两种取帧方式只提供视频，操作使用 ADB Input。选择 **MuMu** 原生连接时，画面与触控都使用 SDK，独立于通用连接的窗口采集和 scrcpy 回退。

## 代码边界

- [连接管理器](../src-tauri/src/device/manager.rs)管理账号配置、切换互斥和变更通知。[DeviceBackend](../src-tauri/src/device/manager/backend.rs) 提供设备发现、状态轮询、选择、目标解析和可选能力。前端按 Rust 返回的能力显示操作。
- [DeviceTarget 和 DeviceSession](../src-tauri/src/device/mod.rs) 将持久选择与当次运行分开。战斗、从者强化、礼装强化和友情池共用启动过程。无限池通过同一接口获取预览和点击会话。强化任务、幕间物语、调试、手动截图与诊断均从当前会话取得所需信息。
- [原生后端](../src-tauri/src/device/mumu.rs)只使用 [MuMuManager 的只读查询](../src-tauri/src/platform/mumu.rs)获取实例和应用信息。允许的查询为 `info -v all` 和 `control -v <index> app info` 的应用列表与指定包查询。原生模式不调用 Manager 的 shell 或 ADB 子命令，不使用任何 ADB 程序，也不检查 scrcpy 资源。
- [Python 采集线程](../sidecar/cv-code/mash_cv/streaming/mumu.py)持有 SDK 句柄。预览和保存使用 `mumu_snapshot`，任务和调试预览使用 `start_mumu_stream`。两个命令独立于 Android 启动协议，旧版 sidecar 无法识别命令时直接报告错误。两种视频源共用[最新帧缓存](../sidecar/cv-code/mash_cv/streaming/protocol.py)和[手势轨迹](../src-tauri/src/touch/gesture.rs)。
- 触摸绑定本次视频流 ID 和尺寸。原生采集与手势串行执行，抬手后刷新画面。采集错误可在原实例内有限重连。显示屏或尺寸变化时停止旧会话，需重新连接。执行结果不确定的手势不会自动重放。
- [跨窗口设备锁](../src-tauri/src/device_operation/shared.rs)按规范化安装目录和实例编号区分 MuMu 设备。若实例信息包含有效的本地端口，还会同时占用对应的回环地址锁。这只使用 Manager 返回的元数据，不连接端口。端口缺失或通用连接使用其他别名时，无法保证跨连接方式互斥。
- 抓包由可选的 [CaptureBackend](../src-tauri/src/device/capture.rs) 提供，当前仅通用连接支持。抓包启动及后台轮询共用同一个连接会话，最后一个监听任务退出后才允许切换后端。MuMu 模式在所有前端入口提示「抓包功能很快会上线」，Rust 在创建抓包任务和启动后台监听前检查能力。读取本地编队导入来源不依赖在线设备。MuMu 模式暂不支持重置系统分辨率。

## 实机验收

1. 在测试环境中让系统、应用附带和 MuMu 附带的 ADB 程序都不可执行，并移除测试副本中的 scrcpy JAR。使用进程监控核对冷启动、轮询、刷新、预览、截图、自动化与关闭窗口的子进程。
2. 分别检查单开、多开、后台、非零显示屏、游戏重启和分辨率变化。核对截图颜色与方向，确认点击、滑动和停留落在目标画面。
3. 验证两个账号争用同一实例时只允许一个执行，任务结束后其他账号可以重试。检查原生连接失败时没有切换到其他实例或通用连接。
4. 实测各任务入口和长时间战斗，再切回通用检查原有功能。自动化测试使用模拟 SDK 和脚本化 sidecar，无法替代以上实机验收。

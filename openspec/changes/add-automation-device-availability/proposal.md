# Proposal

## Why

五类任务已经能在安全点暂停，也能区分设备中断和手动暂停，但目前只有测试把设备观测交给控制层。5A 要让一次运行能从自己实际占用的设备接收可用性变化，使后续 iPhone 镜像接入时无需在各执行器里分别判断设备类型。

## What Changes

- 已连接的设备提供自动化可用性。ADB 和 MuMu 恒为可用，不增加探测、轮询或连接步骤。只有能确定中断的设备才上报变化，本期用模拟设备验证动态路径。
- 共享视频会话和奖池独立触控会话在设备预留成功后按相同规则订阅。每次顶层运行最多一份订阅，友情点召唤联动礼装强化继续使用父任务的订阅。
- 按顺序传递首个观测和后续变化。确认不可用时自动请求暂停，恢复后等待显式继续。短暂中断也要保留，未知结果不改变已知状态，现有连接、识别和触控错误仍按原路径处理。
- 战斗完成编队检查或固定助战的专用处置后，推进下一次设备操作前仍须响应未解除的设备暂停。继续沿用原业务的重读与决策规则。
- 在启动失败、停止、关闭账号或任务结束时释放订阅。迟到的报告不能影响旧任务的结果、下一次运行或其他账号。

## Capabilities

### New Capabilities

- `automation-device-availability` 定义自动化可用性的来源、观测顺序、与顶层运行的绑定、失效和资源释放。

### Modified Capabilities

- `battle-execution-control` 补充专用处置完成后、下一次读图或输入之前仍存在设备等待的行为。

## Impact

涉及 Rust 的[设备会话](../../../src-tauri/src/device/mod.rs)、[共享启动](../../../src-tauri/src/commands/automation/startup.rs)、[奖池启动](../../../src-tauri/src/commands/automation/lottery_draw.rs)、[战斗决策](../../../src-tauri/src/runner/team_verification.rs)、对应测试和[状态机文档](../../../docs/state-machines/README.md)。复用[通用执行控制](../../specs/automation-execution-control/spec.md)、[控制协议](../../specs/automation-control-protocol/spec.md)和[桌面交互](../../specs/automation-task-status/spec.md)，不增加 IPC、前端入口、设备权限或依赖。

5A 不接入真实 iPhone 镜像，不实现自动重连、失败操作重放、通用页面检查、悬浮控制条或快捷键。Windows x64、macOS Apple Silicon 及现有各服的设备和任务开放范围保持不变。

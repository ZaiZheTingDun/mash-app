# Proposal

## Why

战斗、奖池抽取、从者强化、概念礼装强化和友情点召唤都已使用同一次运行的 `AutomationRun` 和 `AutomationControl`。目前只有战斗对外提供暂停命令，旧状态既不能统一表达暂停何时生效，也无法让重新进入页面的调用方区分手动暂停、设备等待和战斗决策。

## What Changes

- 按调用窗口所属账号提供统一的 Rust 查询、暂停和继续接口。写请求绑定任务类型和本次运行 ID，避免延迟请求误操作下一次运行。
- 通过独立的 Tauri 查询、命令成功响应和变更事件提供同一种完整快照。区分启动、运行、请求暂停、已暂停、战斗等待决策、停止和收尾，分别保留手动请求和设备状态。
- 以顶层任务为控制对象。友情点召唤联动礼装强化时沿用召唤的运行身份，编队检查和固定助战继续使用战斗专用决策协议。
- 保持各模式的进度、终态、停止命令、战斗旧暂停命令和本轮结束后停止行为。同步定义 TypeScript 协议类型，覆盖账号隔离、启动失败、延迟事件和连续运行等回归场景。

## Capabilities

### New Capabilities

- `automation-control-protocol` 规定账号内当前运行的寻址、控制请求、状态快照、事件顺序和旧协议兼容性。

### Modified Capabilities

无。沿用[任务状态](../../../specs/automation-task-status/spec.md)和各执行器的业务契约，复用[通用执行控制](../2026-12-30-add-automation-execution-control/design.md)的暂停、停止和计时语义。

## Impact

4A 涉及 Rust [账号运行时](../../../../src-tauri/src/profiles/runtime.rs)、[自动化命令](../../../../src-tauri/src/commands/automation.rs)、[控制状态](../../../../src-tauri/src/automation_control/)、战斗和其他四类任务的句柄及生命周期通知、Tauri 命令注册、[TypeScript 类型](../../../../src/types/)、测试与[状态机文档](../../../../docs/state-machines/README.md)。

前端订阅、按钮和交互留给 4B。真实设备可用性监测、恢复时的通用页面检查、新的 MCP 工具及统一替换停止命令均不在本阶段范围内。保留各平台、区服和设备既有支持范围。

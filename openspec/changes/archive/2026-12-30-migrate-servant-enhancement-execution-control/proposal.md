# Proposal

## Why

[战斗](../2026-12-30-migrate-battle-execution-control/design.md)和[奖池抽取](../2026-12-30-migrate-lottery-execution-control/design.md)已接入[单次运行控制](../2026-12-30-add-automation-execution-control/design.md)。日服从者强化仍单独检查停止标记，选材和动画等待无法及时响应停止，部分分支报告完成或失败后还会继续识别甚至点击。

## What Changes

- 每次从者强化启动都由一个 `AutomationRun` 持有设备操作租约。启动、强化和灵基再临共用本次 `AutomationControl`，停止命令和账号关闭都能独立结束等待。
- 在识别请求和完整手势之间支持内部暂停。继续时保留筛选、选材计数、待确认操作和重试进度，不重放已执行的操作，不跳过素材安全检查。
- 业务等待、强化与再临动画超时、跳过动画的点击间隔均按有效运行时间计算。保持已有手势时长、识别规则和动画超时后的处理方式。
- 停止、完成或失败后退出执行循环，清理会话并释放设备，再一次性发布结果。保持原有状态查询、事件和调试占用判断。

## Capabilities

### New Capabilities

- `servant-enhancement-execution-control` 规定同一次从者强化在启动、选材、确认、再临、动画等待和结束期间如何响应控制请求，以及哪些操作允许在继续后执行。

### Modified Capabilities

无。沿用[账号切服](../../../specs/profile-server-selection/spec.md)和[设备占用](../../../specs/adb-device-connection/spec.md)的现有规则。

## Impact

3B 涉及 Rust [从者强化命令](../../../../src-tauri/src/commands/automation/enhancement.rs)、[执行器](../../../../src-tauri/src/enhancement_runner/runtime.rs)、[会话启动](../../../../src-tauri/src/commands/automation/startup.rs)的取消接入、相关测试和[状态机文档](../../../../docs/state-machines/enhancement-automation.md)。

本阶段仅在 Rust 内部验证暂停与继续。保留日服范围、账号隔离及现有 Tauri 和 sidecar 协议。前端入口、设备可用性监测、恢复时的通用页面检查、识别资源和其他执行器均不在本次范围内。

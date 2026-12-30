# Proposal

## Why

[4B 复审](https://github.com/ZaiZheTingDun/mash-app/pull/329)发现，幕间物语启动遭拒后可能认领 MCP 的战斗，而成功启动时，迟到的命令响应又可能清除新任务的失败日志，让已结束的战斗继续计时。作为 4A 和 4B 之间的前置阶段，本变更让窗口可以从 Rust 确认每场战斗的身份、来源和结果，不再根据点击或消息到达顺序猜测归属。

## What Changes

- 普通战斗、强化任务、幕间物语和 MCP 共用 Rust 已创建的战斗 `runId`。登记后统一发布 `battle-run-started`，明确来源、任务模式、轮次上限和开始时间。
- **BREAKING** 桌面三个战斗启动命令成功时返回 `runId` 字符串，统一启动事件取代仅供桌面使用的 `mcp-battle-started`。随应用同步迁移内部调用方和模拟环境，MCP 对外工具协议保持不变。
- 为 `automation-status`、`battle-run-progress` 和 `get_automation_status` 补充同一场战斗的身份、可排序的业务快照及时间信息。窗口能区分从未运行、仍在执行和已停止的战斗。
- 每个账号窗口由 `useBattleRun` 统一处理启动确认、任务页归属、日志、进度与终态。请求反馈随窗口保留，只在发起页显示。查询完成与业务版本独立判断，旧查询不清除新查询的错误。
- 区分新运行的展示初始化与历史补读。启动身份在重试时保留，恢复历史终态不改动面板和操作日志。同场日志在有限范围内按版本排序后再合并进度。
- 保留主干的执行策略、设备互斥、暂停与停止入口以及单轮统计口径。后续 4B 直接使用已确认的业务身份匹配控制快照。

## Capabilities

### New Capabilities

- `battle-run-lifecycle` 规定四个战斗入口从登记到结束的业务身份、事件、补读、计时及失败语义。

### Modified Capabilities

- `automation-task-status` 扩展[账号窗口任务状态](../../../specs/automation-task-status/spec.md)，明确战斗页面在竞争启动、跨页返回和消息乱序时显示及操作哪一次运行。

## Impact

- Rust 涉及[桌面启动与查询](../../../../src-tauri/src/commands/automation.rs)、[战斗句柄](../../../../src-tauri/src/runner/config.rs)、[执行器事件](../../../../src-tauri/src/runner/runtime.rs)与账号运行时。复用现有 UUID，不改变 [4A 通用控制协议](../2026-12-30-unify-automation-control-protocol/specs/automation-control-protocol/spec.md)、设备租约或其他执行器。
- 前端涉及[窗口任务订阅](../../../../src/features/status/useWindowTasks.ts)、[应用入口](../../../../src/App.tsx)、战斗和任务页、运行状态面板、IPC 类型、浏览器预览及 Storybook。无需迁移持久化数据或新增依赖。
- 本变更独立基于已包含 4A 的主干。待其落地后，4B 再更新自己的 OpenSpec 与实现，移除基于本地启动意图判断战斗归属的逻辑。本阶段不引入 4B 的新控件。

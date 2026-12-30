# Proposal

## Why

[从者强化迁移](../2026-12-30-migrate-servant-enhancement-execution-control/design.md)后，国服概念礼装强化和友情点召唤仍各自轮询停止标记，选材、变还和召唤等待无法直接响应设备操作取消。友情点清理背包还会调用礼装强化，暂停或停止需要贯穿这段调用，避免恢复时重复提交或由子流程提前结束任务。

## What Changes

- 每个受理的独立任务由一个 [AutomationRun](../../../../src-tauri/src/automation_control/run.rs) 持有租约。启动、执行和清理共享本次 `AutomationControl`，停止命令和账号关闭都能唤醒等待。
- 两种礼装策略在识别请求和完整手势之间支持内部暂停。继续时保留选卡、锁定和待结算进度，已提交的动作不因暂停重做。
- 友情点百连、单独清理、满仓清理和回池共用同一控制和有效运行时间。暂停不消耗超时、轮询间隔或重试预算，继续时保留原池参考、批次计数和清理记录。
- 联动礼装强化只上报友情点进度并交还会话和结果。顶层任务负责清理资源、释放设备、发布唯一终态，保留原有事件和查询格式。

## Capabilities

### New Capabilities

- `craft-essence-enhancement-execution-control` 规定礼装独立运行的生命周期，以及两种调用方式下的选材、上锁、提交和强化结算边界。
- `friend-point-summon-execution-control` 规定召唤和库存清理的控制、计时、批次结算、联动任务归属和回池条件。

### Modified Capabilities

无。沿用[任务状态](../../../specs/automation-task-status/spec.md)、[礼装网格](../../../specs/craft-essence-enhancement-grid/spec.md)和[切服](../../../specs/profile-server-selection/spec.md)的现有要求。

## Impact

3C 涉及 Rust [礼装命令](../../../../src-tauri/src/commands/automation/craft_essence.rs)和[执行器](../../../../src-tauri/src/craft_essence_enhancement_runner/)、[召唤命令](../../../../src-tauri/src/commands/automation/friend_point.rs)和[执行器](../../../../src-tauri/src/friend_point_summon_runner/)、共享启动测试及[状态机文档](../../../../docs/state-machines/README.md)。

本阶段仅在 Rust 内部接入暂停和继续。保留国服范围、账号隔离、策略与出售授权。前端、Tauri 和 sidecar 协议、识别资源、设备可用性监测、恢复时的通用页面检查及其他执行器均不在本次范围内。

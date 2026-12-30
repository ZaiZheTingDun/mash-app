# Proposal

## Why

[第一阶段](../2026-12-30-add-automation-execution-control/design.md)提供了单次运行控制，[战斗](../2026-12-30-migrate-battle-execution-control/design.md)已完成迁移。奖池抽取仍直接用设备取消句柄等待下一次点击，能停止，但不能在暂停后保留这一次随机间隔的剩余时间。

## What Changes

- 每次抽取由一个 `AutomationRun` 持有设备操作租约。账号内的奖池句柄和点击循环共用本次 `AutomationControl`，页面停止与关闭账号都能独立唤醒执行器。
- 首次及后续短按前允许暂停。已放行的短按完整执行，成功后仍只采样一次 400–600 毫秒间隔。暂停期间不消耗余量，继续后沿用原位置和会话，不补点、不检查页面。
- 保持现有启动、停止和失败处理。等待在途操作结束，释放本次设备占用后再发布终态。旧控制句柄不影响新任务或其他账号。
- 3A 只接入 Rust 执行控制。暂停与继续由内部控制句柄验证，页面仍提供开始和停止。统一前端控制与设备可用性监测留待后续阶段。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

- `lottery-draw` 补充单次抽取的暂停、继续、等待余量及两种停止来源的收尾规则。沿用已有选点、抖动、错误恢复和[状态栏占用](../../../specs/automation-task-status/spec.md)约定。

## Impact

涉及 Rust [奖池命令](../../../../src-tauri/src/commands/automation/lottery_draw.rs)、[点击循环](../../../../src-tauri/src/commands/automation/lottery_draw/runner.rs)、相关测试和[状态机文档](../../../../docs/state-machines/lottery-draw.md)。沿用既有 ADB 与 MuMu 触控会话。保持 Tauri 命令、事件、状态字段、账号设置及 sidecar 协议兼容。其他执行器、设备后端和前端不在本次修改范围内。

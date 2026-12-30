# Proposal

## Why

[4A](../unify-automation-control-protocol/proposal.md) 已提供账号内统一控制快照，桌面端仍只在普通战斗页按旧业务状态切换暂停。用户无法区分「已请求暂停」和「已经停下」，离开任务页后也缺少一致的继续入口。

## What Changes

- 每个账号窗口共享一份控制快照。任务页和「运行状态」面板按同一运行身份提供暂停和继续。暂停请求不可撤回，实际暂停后才能继续。状态栏提示当前任务的等待状态。
- 在启动准备、完整动作、设备不可用、等待用户决策、停止和收尾期间明确显示当前能执行的操作。保持战斗专用决策和各模式原有停止路径。
- 处理重新进入页面、事件与命令乱序、连续启动同类任务、订阅或读取失败。旧请求不能操作新任务，控制状态不会清空业务进度、重记日志或修改战斗耗时。
- 复用已有页面和控件。覆盖五种运行类型，友情点召唤联动礼装时始终控制召唤任务。沿用[现有服区和开放范围](../../../docs/server-support-matrix.md#强化与工具)，不新增日服从者强化导航。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

- `automation-task-status` 扩展[账号窗口任务状态](../../specs/automation-task-status/spec.md)，增加跨页暂停与继续、运行身份校验、阶段提示、错误恢复及业务状态兼容要求。

## Impact

涉及 [WindowTasks](../../../src/features/status/useWindowTasks.ts)、[运行状态](../../../src/features/status/StatusBar.tsx)、各任务操作区、[暂停按钮](../../../src/components/common/PauseTaskButton.tsx)、预览模拟、交互测试和 Storybook。复用 [4A 的 TypeScript 协议](../../../src/types/automationControl.ts)，保留 Rust 命令、事件和执行器。设备可用性监测、恢复时的通用游戏页面检查和新增停止命令不在 4B 范围内。

# Proposal

## Why

[4A](../2026-12-30-unify-automation-control-protocol/proposal.md) 已提供五类任务的控制快照，[#331](https://github.com/ZaiZheTingDun/mash-app/pull/331) 已为四个战斗入口提供可恢复的业务身份。[原 4B](https://github.com/ZaiZheTingDun/mash-app/pull/329) 根据本地启动意图判断战斗归属，竞争启动时幕间物语可能误操作 MCP 战斗，迟到的启动响应还可能清掉失败日志并重启计时。

## What Changes

- 在 [#331 的窗口业务状态](../2026-12-30-establish-battle-run-lifecycle/specs/automation-task-status/spec.md) 上接入 4A 控制。战斗业务和控制按各自的版本更新，同一账号内通过 `runId` 关联。启动归属、模式、日志、统计和终态继续由战斗业务决定。
- 战斗任务页按已确认的活动来源和匹配的控制身份提供暂停与继续。只有控制身份时，用户仍能从「运行状态」面板跨页操作，任务页等待归属确认。控制空闲不会结束业务计时。
- 每个账号窗口共享一份控制快照和提交反馈。前端请求暂停后不可撤回，实际暂停且设备允许时才提供继续。状态栏提示当前等待原因。
- 在启动准备、完整动作、设备不可用、等待用户决策、停止和收尾期间明确显示当前能执行的操作。保持战斗专用决策和各模式原有停止路径。
- 处理重新进入页面、事件与命令乱序、连续启动同类任务、订阅或读取失败。旧请求不能操作新任务，控制状态不会清空业务进度、重记日志或修改战斗耗时。
- 复用已有页面和控件。覆盖五种运行类型，友情点召唤联动礼装时始终控制召唤任务。沿用[现有服区和开放范围](../../../../docs/server-support-matrix.md#强化与工具)，不新增日服从者强化导航。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

- `automation-task-status` 扩展[账号窗口任务状态](../../../specs/automation-task-status/spec.md)，增加跨页操作、两路状态到达顺序、页内归属、暂停阶段、错误恢复和历史结果保护的要求。沿用[战斗生命周期](../2026-12-30-establish-battle-run-lifecycle/specs/battle-run-lifecycle/spec.md)与[统一控制协议](../2026-12-30-unify-automation-control-protocol/specs/automation-control-protocol/spec.md)。

## Impact

以合入 #331 的主干为基线，复用 #329 的通用控件、非战斗接入和相应用例。调整 [WindowTasks](../../../../src/features/status/useWindowTasks.ts)、[任务页](../../../../src/features/battle/BattlePage.tsx)、[运行状态面板](../../../../src/features/status/BattleRunStatusPanel.tsx)、状态栏、浏览器预览和 Storybook。桌面暂停与继续改用 4A 的定向命令，沿用 #331 的启动返回值、事件和补读。

本次只整合前端。保持 Rust、MCP、执行器、设备互斥及原停止接口不变，不引入设备监测、通用恢复检查或新导航入口。

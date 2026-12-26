# Design

## Context

`App.tsx` 在当前账号窗口启动战斗时记录 `startedAtMs`，清空 `lastCompletedAtMs` 并将完成轮数归零。`useWindowTasks` 仅在进度事件的 `completedRuns` 增加时更新 `lastCompletedAtMs`。单独的道具消耗事件保留上次完成时间。

`src/types/battleRunStatus.ts` 中的 `battleRunRemainingMs` 已用这些数据计算平均耗时，再根据目标轮数和当前轮已过时间估算剩余时长。

## Goals / Non-Goals

**Goals**

让「单轮时间」和「预计完成时间」共用同一份计算逻辑，保留原有估算精度。无限重复、暂停和已结束的运行也能显示已有均值。

**Non-Goals**

沿用 Rust 发布的完成轮数和当前窗口的计时逻辑。无需变更 IPC、持久化或状态机，也无需新增计时起点、定时器或 React 状态。

## Decisions

### 提取已有的均值计算

在 `battleRunStatus.ts` 中从 `battleRunRemainingMs` 提取纯函数，使用现有开始时间、最近完成时间和完成轮数计算 `Math.max(0, lastCompletedAtMs - startedAtMs) / completedRuns`。零轮时返回 `null`。保留毫秒精度，目标轮数和运行阶段的判断留在剩余时间估算中。

`battleRunRemainingMs` 继续沿用 `lastCompletedAtMs ?? nowMs` 处理缺失时间，保留达标、暂停、提前停止、扣除当前轮已过时间和剩余时间下限的原有规则。面板展示单轮时间时直接使用最近完成时间，缺少该时间或尚未完成首轮时显示「—」。这样不会把正在进行的一轮计入均值。

### 按当前账号的运行记录渲染

`BattleRunStatusPanel` 在「运行时间」之后、预计完成时间的条件分支之外显示「单轮时间」。有均值时使用 `formatBattleRunDuration` 向下取整到秒。无本次运行记录时沿用今日统计或空状态。Windows x64、macOS Apple Silicon 及各服区使用同一展示逻辑。

## Risks / Trade-offs

- 现有时间戳反映窗口收到进度的时刻，可能包含事件传递延迟。两项展示沿用同一时间来源，计数前的暂停和等待也计入均值。
- 提前取整会改变预计完成时间。用两轮共 181 秒的用例验证单轮显示 90 秒，估算仍使用 90.5 秒。
- 状态栏截图仅覆盖底栏。通过 Story 打开面板，检查明暗主题和窄窗口下新增行及底部统计是否可读。

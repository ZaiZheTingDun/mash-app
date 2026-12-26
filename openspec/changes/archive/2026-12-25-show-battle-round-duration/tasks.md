# Tasks

## 1. 复用已完成轮次的平均耗时

- [x] 1.1 从 `src/types/battleRunStatus.ts` 的 `battleRunRemainingMs` 提取平均耗时函数，供剩余时间估算和面板共用。在 `src/types/__tests__/battleRunStatus.test.ts` 验证首轮前为空、负时间差按零处理、两轮共 181 秒得到 90500 毫秒，均值与目标轮数和阶段无关。
- [x] 1.2 用同一测试文件验证预计完成时间仍使用未取整的均值，目标 5 轮、181 秒完成 2 轮后再过 10 秒应剩 261500 毫秒。覆盖缺少最近完成时间时的原有回退、无目标、暂停、提前停止和达标行为。

## 2. 运行状态面板

- [x] 2.1 在 `BattleRunStatusPanel.tsx` 的「运行时间」下方展示「单轮时间」，复用 `formatBattleRunDuration`。在 `StatusBar.test.tsx` 验证首轮前占位、整秒展示、有限与无限重复、暂停和终态重开、仅今日统计和空面板。
- [x] 2.2 通过窗口进度事件和可控时间验证下一轮计入前均值保持不变，包括定时刷新和仅消耗道具。检查新任务重置、不同账号互不影响，并运行 `pnpm build` 验证前端。
- [x] 2.3 更新 `stories/StatusBar.stories.tsx`，通过运行状态入口打开面板并断言单轮时间。运行 `pnpm build-storybook` 和 `pnpm exec playwright test --config .storybook/playwright.config.ts --grep 'status-bar'`，在浅色、深色及窄窗口检查展开的面板，确认最后一行可滚动查看。

# Tasks

## 1. 账号窗口读取与变更订阅

- [x] 1.1 在 [WindowTasks](../../../src/features/status/useWindowTasks.ts) 接入窗口级 `useAutomationControl`，沿用 [4A 类型](../../../src/types/automationControl.ts)。用 Vitest 验证先订阅再查询、初始版本 0、先到的事件、相同版本去重和高版本空闲。
- [x] 1.2 实现重读与重新订阅，覆盖首次读取、回到任务页、打开面板及启动或停止后刷新。用可控 Promise 验证监听失败仍能查询、重试后不重复监听、旧失败不覆盖新值和卸载后才返回的取消订阅函数得到释放。
- [x] 1.3 使用 [测试窗口](../../../src/test/renderTaskWindow.tsx) 验证两个窗口并行、同一窗口页面切换、关闭重开及同类任务连续启动。确认版本只在同一运行时比较，控制刷新不清空业务快照、不写日志、不改变原设备占用判断。在[状态机总览](../../../docs/state-machines/README.md#统一控制协议)注明前端读取和恢复方式。

## 2. 通用操作与反馈

- [x] 2.1 实现按[阶段表](design.md#2-从快照生成一份操作说明)生成文案和操作的共享逻辑。表驱动测试覆盖七个阶段、设备的三种状态、手动原因叠加、设备先于安全点恢复和报告与控制乱序。
- [x] 2.2 封装 `set_automation_run_paused`，捕获点击时的类型、运行 ID 和目标值，合并命令成功快照。验证两个入口重复点击只发送一次，命令响应和事件任意顺序都保留最高版本，旧请求结束不影响下一次操作。
- [x] 2.3 处理六种结构化错误和传输异常。验证中文反馈、重新读取、旧目标失效、写请求不重放，以及读取失败时仍能停止已知业务任务。
- [x] 2.4 扩展 [PauseTaskButton](../../../src/components/common/PauseTaskButton.tsx) 及其 [Story](../../../stories/StopAfterRoundButton.stories.tsx)。用角色和无障碍名称验证暂停、继续及提交中状态，确认正在暂停时不可撤回或提前继续，原停止按钮仍可操作。
- [x] 2.5 补齐 [开发预览](../../../src/devMock.ts)、[浏览器事件分发](../../../src/tauri.ts)与 [Storybook 模拟](../../../.storybook/tauri.ts)。验证查询、命令响应及事件能驱动真实组件，从启动切到暂停、继续和空闲，切换 Story 不残留上一场运行。

## 3. 战斗和跨页运行状态

- [x] 3.1 将[普通战斗](../../../src/features/battle/BattlePage.tsx)从旧暂停命令迁移到统一操作。更新战斗页测试，验证预检前无目标、已受理的启动可暂停、实际暂停后才能继续、旧业务状态迟到、手动请求反馈只记录一次、立即停止及本轮后停止互不干扰。
- [x] 3.2 在[强化任务与幕间](../../../src/features/rank-up-quest/RankUpQuestPage.tsx)按原启动来源接入操作。分别测试两种命令和原有模式、候选、圣晶石确认及停止行为，确认不会操作其他战斗或从者强化。
- [x] 3.3 在[状态栏](../../../src/features/status/StatusBar.tsx)和[运行状态面板](../../../src/features/status/BattleRunStatusPanel.tsx)展示当前任务名、阶段、原因和操作。更新 [StatusBar Story](../../../stories/StatusBar.stories.tsx) 及窗口测试，验证 MCP 战斗、无本地统计、非战斗运行与历史战斗并存、空闲及重试。校验单轮平均时间、预计完成提示与今日统计。
- [x] 3.4 复用编队检查与固定助战报告，补充两种事件顺序和旧报告测试。确认保留原报告身份校验、重试、跳过适用范围、停止及国服固定助战提示，决策解除后仍按设备条件等待。同步[战斗流程说明](../../../docs/state-machines/battle-automation.md#手动暂停)。

## 4. 其他任务操作区与联动

- [x] 4.1 接入[奖池抽取](../../../src/features/lottery-draw/LotteryDrawPage.tsx)。测试无需截图即可启动、选点入口保留、没有进度时确认暂停、跨页继续、停止中不能重复停止和释放后恢复原切服行为。
- [x] 4.2 接入[概念礼装强化](../../../src/features/craft-essence-enhancement/CraftEssenceEnhancementPage.tsx)。覆盖国服两种策略、暂停期间页面重入、画面和策略保留，验证原有停止及失败重试入口。
- [x] 4.3 接入[友情点召唤](../../../src/features/friend-point-summon/FriendPointSummonPage.tsx)并更新[对应 Story](../../../stories/FriendPointSummonPage.stories.tsx)。测试单独清理、自动清理、联动礼装和回池共用召唤 ID，保留原停止文案、已知批次和次数，未知值不补零。
- [x] 4.4 在现有[从者强化组件](../../../src/features/enhancement/EnhancementPage.tsx)复用窗口控制。用组件测试验证 `servantEnhancement`、目标变体、进度、原停止命令和日志不重复，核对首页导航及服区开放范围不变。
- [x] 4.5 为尚未由现有 Story 覆盖的任务操作组合补齐 Story 或父级示例，并在对应[任务文档](../../../docs/state-machines/)注明可用控制位置。用窗口集成测试验证经设置、抓包和主页往返后同一场运行仍可操作，原启动参数和设备互斥规则保持不变。

## 5. 联合验证

- [x] 5.1 运行 `pnpm build`，确认 ESLint、类型检查、Vitest 和前端构建通过。核对 [4B 场景](specs/automation-task-status/spec.md) 与已有任务状态回归用例，确认生产页面不再调用旧暂停命令。
- [x] 5.2 运行 `pnpm build-storybook` 及相关 Playwright 用例，或直接运行 `pnpm test:visual`。检查真实页脚与面板在明暗主题、默认与放大字号、600px 和 850px 断点前后，确认操作、焦点、错误重试和状态信息可见且不重叠。核对[截图覆盖范围](../../../.storybook/visual.spec.ts)，记录未实测的平台差异。
- [x] 5.3 运行 `openspec validate integrate-automation-control-ui --strict`，核对变更范围与 4A 协议一致，未引入新的 Rust IPC、设备监测、恢复检查或导航入口。

## 视觉验证记录

在 macOS Apple Silicon 上构建 Storybook，4B 相关的 42 项 Playwright 检查通过。新增交互检查覆盖 599、601、849、851 px 下的浅色默认字号和深色 150% 字号，检查任务区、焦点、重试及面板操作。战斗和从者强化正在暂停时，键盘仍能聚焦并触发停止。状态栏的运行次数和安装进度沿用原截图对比。新控制场景使用交互与布局断言，未新增截图基准。

扩大检查范围时，「更新安装完成」弹窗的两张原有截图分别相差 1 和 3 个像素。使用未改动的 `bca151dc` 复验，两张实际截图与 4B 输出逐字节相同，保留原基准图。Windows 菜单与 macOS 菜单事件通过组件测试模拟，未在 Windows 或原生 WebView 中实测。设备等待使用 4A 模拟快照验证。

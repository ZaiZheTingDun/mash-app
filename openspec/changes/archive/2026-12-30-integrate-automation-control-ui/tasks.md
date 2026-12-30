# Tasks

基线为已合入 #331 的 `ab7a553e`。下列勾选仅表示本次整合进度。原 [#329](https://github.com/ZaiZheTingDun/mash-app/pull/329)（`fb311663`）的实现、测试和文档可按职责复用，原分支的完成记录不代表已在新基线上通过。

## 1. 重新接入窗口控制

- [x] 1.1 对照 `git diff --name-status bca151dc..fb311663` 逐项核对原 4B 改动。保留主干 [WindowTasks](../../../../src/features/status/useWindowTasks.ts) 的单个战斗业务订阅和四个非战斗通道，接入一份控制订阅。在窗口测试中断言切页不重复监听，控制事件不写业务记录。
- [x] 1.2 移入通用控制读取、更新与重试逻辑。用可控 Promise 覆盖先订阅再读、初始版本 0、查询与事件乱序、相同版本、跨空闲递增及订阅失败仍能读。分别验证控制和战斗业务错误、独立重试、旧业务查询返回更高版本不清除新读取错误。
- [x] 1.3 复用[测试窗口](../../../../src/test/renderTaskWindow.tsx)覆盖两个账号相同版本、页面往返、关闭重开和销毁后才返回的事件、命令及取消订阅函数。验证跨账号无提示或操作串用，窗口重建不会沿用上一运行时版本。同步[控制协议说明](../../../../docs/state-machines/README.md#统一控制协议)。

## 2. 通用操作与身份匹配

- [x] 2.1 复用 #329 阶段判断、[暂停按钮](../../../../src/components/common/PauseTaskButton.tsx)、样式和 [Story](../../../../stories/StopAfterRoundButton.stories.tsx)。表驱动验证七个阶段、三种设备状态、手动与设备原因叠加、决策优先、设备提前恢复。确认 `pausing` 没有撤回、继续或反向请求，原停止可操作。
- [x] 2.2 按[归属表](design.md#4-任务页确认归属面板跨页控制)区分页内与面板。用四种来源、两种任务模式、仅一路有身份、两路 ID 不同、同一场已结束等组合验证。断言 `battleRevision` 与 `revision` 任意大小均只在各自通道内排序。
- [x] 2.3 暂停、继续统一提交 `kind + runId + paused`，点击前复核最新可用操作及页内归属。覆盖两处入口重复点击、事件早于响应、同类连续启动和旧按钮回调，断言不改投、不解锁新请求、不重复反馈。
- [x] 2.4 覆盖[六种结构化错误](../../../../src/types/automationControl.ts)和传输异常。验证中文提示、自动补读一次、手动重试、不重发写请求，以及失效 ID 的迟到高版本不会恢复按钮。控制故障不阻塞业务停止或扩大切服限制。

## 3. 战斗页面、面板与生命周期

- [x] 3.1 保留 [useBattleRun](../../../../src/features/status/useBattleRun.ts) 和 [App](../../../../src/App.tsx) 的启动、错误、面板及日志职责。验证三个启动命令返回原 ID，MCP 无桌面回包也能恢复。移除旧 4B 的战斗归属推断、启动回调重置和独立 MCP 启动订阅。运行已有业务 Hook、操作日志及 App 回归。
- [x] 3.2 在[普通战斗](../../../../src/features/battle/BattlePage.tsx)替换旧暂停命令，在[强化任务与幕间](../../../../src/features/rank-up-quest/RankUpQuestPage.tsx)按来源接入。验证普通战斗与 MCP、单个与顺序模式、候选、圣晶石确认、原停止及按 ID 保留的本轮后停止。上一场的停止反馈不得标记下一场。
- [x] 3.3 在[状态栏](../../../../src/features/status/StatusBar.tsx)和[面板](../../../../src/features/status/BattleRunStatusPanel.tsx)分开显示当前控制和战斗记录。验证控制先到可跨页暂停、业务先到仍能停止、同场匹配后恢复页内操作。暂停反馈仅归本场且最多一次，旧业务暂停不翻转已继续的控件。核对单轮与今日统计、预计完成提示。
- [x] 3.4 扩展 [App 窗口测试](../../../../src/__tests__/App.test.tsx)的 MCP 竞争拒绝、圣晶石确认期间竞争和强化任务经抓包返回后启动幕间遭拒。分别投递控制先到、控制后到及补读才发现的运行。断言幕间页不会向 MCP 发暂停、继续或停止，原面板仍可控制，跨页拒绝与原日志保留。
- [x] 3.5 扩展强化任务结束后幕间获准、连接失败早于成功回包的用例，交换控制空闲与失败终态的顺序。覆盖线程创建失败、收尾和迟到的旧身份。断言日志各一条、计时冻结、无残留操作、可重试。补测历史终态不清工具日志、启动偏好不重放。
- [x] 3.6 对接编队检查与国服固定助战。覆盖报告先到、控制先到、旧报告迟到及处理后仍有设备等待。验证 `runId + checkId` 对应的专用操作、停止、重查和跳过适用范围。同步[战斗流程说明](../../../../docs/state-machines/battle-automation.md#手动暂停)，保留 #331 运行身份与终态规则。

## 4. 预览与其他四类任务

- [x] 4.1 在[开发预览](../../../../src/devMock.ts)和 [Storybook](../../../../.storybook/tauri.ts) 接入 [#331 战斗预览](../../../../src/battleRunDevMock.ts) 生成的同一 ID，保留 #330 的搜索参数与目录。测试三个命令的返回值、来源、模式、完整事件、两路查询、暂停和终态。跨模式重复启动遭拒后原身份、进度及最近队伍不变。
- [x] 4.2 合并[浏览器事件转发](../../../../src/tauri.ts)与 Story 模拟。覆盖战斗、控制、非战斗、设备和报告事件，验证 Story 切换时两路状态均重置。更新 [StatusBar Story](../../../../stories/StatusBar.stories.tsx)，保留无记录、失败和停止展示。
- [x] 4.3 恢复[奖池抽取](../../../../src/features/lottery-draw/LotteryDrawPage.tsx)的选点、默认启动、无进度暂停、跨页继续与在途停止。验证停止中不提前解除占用，控制订阅失败时非战斗终态补读一次，正常进度不逐次查询。
- [x] 4.4 恢复[概念礼装强化](../../../../src/features/craft-essence-enhancement/CraftEssenceEnhancementPage.tsx)与[友情点召唤](../../../../src/features/friend-point-summon/FriendPointSummonPage.tsx)的通用控制和 [Story](../../../../stories/FriendPointSummonPage.stories.tsx)。验证国服两种策略、单独清理、自动清理、联动礼装与回池，保持召唤身份、画面、已知批次、未知计数及原停止文案。
- [x] 4.5 恢复[从者强化组件](../../../../src/features/enhancement/EnhancementPage.tsx)的控制，验证日服目标变体、独立任务类型、进度、原停止与日志去重。保留 #330 搜索测试，不新增主页入口。补齐四类任务的操作区 Story 和[状态机文档](../../../../docs/state-machines/)，验证设置、抓包和主页往返不重复启动。

## 5. 联合验证

- [x] 5.1 运行 `pnpm build`，核对 #331 与原 #329 的回归用例均保留。检查生产前端无旧暂停命令和旧 MCP 启动监听，现有 Rust、IPC 定义、权限和设备准入未改变。
- [x] 5.2 运行 `pnpm build-storybook` 与相关 Playwright 用例。复测状态栏、固定助战、搜索和各任务操作区，覆盖 599、601、849、851 px，浅色默认字号与深色 150% 字号，检查停止、键盘焦点、操作和错误重试。区分已有截图差异与新回归，记录 Windows、macOS、国服及日服的模拟与实测范围。
- [x] 5.3 对照[本次规格](specs/automation-task-status/spec.md)、[#331 窗口规格](../2026-12-30-establish-battle-run-lifecycle/specs/automation-task-status/spec.md)和 [4A 协议](../2026-12-30-unify-automation-control-protocol/specs/automation-control-protocol/spec.md)复审，运行 `openspec validate integrate-automation-control-ui --strict` 与 `git diff --check`。

## 本次整合验证记录（#331 合入后）

- 基于 `ab7a553e` 运行 `pnpm build`，ESLint、类型检查、98 个测试文件中的 1,302 项测试及 Vite 构建通过。生产前端已移除旧暂停命令和独立 MCP 启动监听，Rust、IPC 类型定义及权限未改动。
- 复审后新增 15 项回归测试。覆盖奖池结束时控制读取失败后 MCP 接续、补读期间的编队检查与固定助战、已替换战斗的首次控制迟到，以及非战斗任务停止、结束和同类重启时的事件与查询交错。原先复现三个问题的组件用例也已重新验证通过。
- `pnpm build-storybook` 通过。Playwright 针对任务操作区、状态栏、固定助战和从者搜索的 60 项检查中 58 项通过。交互检查覆盖 599、601、849、851 px 下的浅色默认字号与深色 150% 字号，包括键盘停止、跨页控制和错误重试。
- 另 2 项为「更新安装完成」弹窗的既有截图差异，1100 px 浅色和 600 px 深色分别相差 1 和 3 个像素。两张实际截图与 #331 对照运行的输出逐字节一致，保留原基准图。
- Windows 和 macOS 的菜单事件通过组件测试模拟。国服固定助战和友情点召唤策略、日服从者强化及设备等待均使用模拟数据验证，未在 Windows、原生 WebView 或实体设备上实测。
- `openspec validate integrate-automation-control-ui --strict` 和 `git diff --check` 通过。

## 原 #329 的视觉验证记录（仅供对照）

在 macOS Apple Silicon 上构建 Storybook，4B 相关的 42 项 Playwright 检查通过。新增交互检查覆盖 599、601、849、851 px 下的浅色默认字号和深色 150% 字号，检查任务区、焦点、重试及面板操作。战斗和从者强化正在暂停时，键盘仍能聚焦并触发停止。状态栏的运行次数和安装进度沿用原截图对比。新控制场景使用交互与布局断言，未新增截图基准。

扩大检查范围时，「更新安装完成」弹窗的两张原有截图分别相差 1 和 3 个像素。使用未改动的 `bca151dc` 复验，两张实际截图与 4B 输出逐字节相同，保留原基准图。Windows 菜单与 macOS 菜单事件通过组件测试模拟，未在 Windows 或原生 WebView 中实测。设备等待使用 4A 模拟快照验证。

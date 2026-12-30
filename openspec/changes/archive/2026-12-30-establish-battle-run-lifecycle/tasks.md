# Tasks

## 1. 战斗身份与登记边界

- [x] 1.1 在[战斗句柄](../../../../src-tauri/src/runner/config.rs)和 [TypeScript 类型](../../../../src/types/battleRunStatus.ts)定义[业务快照](design.md)与来源，复用现有 UUID。用 serde 和类型测试覆盖四个来源、两种任务模式、可空上限、无记录及已停止记录。
- [x] 1.2 调整[战斗启动路径](../../../../src-tauri/src/commands/automation.rs)，登记后、创建工作线程前统一发布启动事件，三个桌面命令成功返回同一个 ID。用[启动测试](../../../../src-tauri/src/commands/automation/project_start_tests.rs)验证命令、业务快照、控制注册的 ID 一致，预检拒绝不替换原记录。
- [x] 1.3 覆盖线程创建失败、设备准备失败、启动中取消和首次进入运行。断言每次已登记的失败均保留终态并释放资源，[最近队伍](../../../../src-tauri/src/commands/automation/recent_battle_tests.rs)只在首次进入运行中时记录。
- [x] 1.4 检查 [MCP 工具](../../../../src-tauri/src/mcp/tools.rs)的独立输出。用授权与未授权、有限与无限轮次、桌面接续 MCP 的测试验证原查询、停止校验和返回字段未改变。

## 2. Rust 事件、时间和补读

- [x] 2.1 在账号运行时内统一分配战斗业务版本并实现 `get_automation_status` 的一致读取。更新[账号测试](../../../../src-tauri/src/profiles/runtime.rs)，覆盖版本 0、跨场递增、旧句柄迟发、重复查询、双账号隔离和运行时重建。
- [x] 2.2 统一[启动期](../../../../src-tauri/src/commands/automation.rs)和[执行期](../../../../src-tauri/src/runner/runtime.rs)状态发布。测试启动、暂停、决策、恢复、停止、完成及错误的快照与查询一致，日志级别、画面和动作元数据保留，发送失败后可补读。验证 4A 控制释放后仍可查询原战斗终态。
- [x] 2.3 覆盖[进度发布](../../../../src-tauri/src/runner/progress.rs)、[轮次增加](../../../../src-tauri/src/runner/results.rs)和[停止前补记](../../../../src-tauri/src/runner/engine.rs)。用可控时间验证道具与轮次累计、首轮前空时间、暂停计入单轮平均、终态时间固定及历史写入失败时的展示。
- [x] 2.4 更新[战斗状态机文档](../../../../docs/state-machines/battle-automation.md)，核对登记、线程启动、首次运行、终态及控制释放的顺序，明确两种 `idle` 和业务版本与 4A 控制版本的区别。

## 3. 窗口订阅和任务归属

- [x] 3.1 在 [窗口任务](../../../../src/features/status/useWindowTasks.ts) 内接入一次 `useBattleRun`。以乱序用例验证首条消息可以是进度或终态，重复快照无副作用，旧运行的迟到启动、查询、日志与终态均不覆盖新运行。
- [x] 3.2 迁移 [App](../../../../src/App.tsx) 的战斗统计、面板和操作日志初始化，移除 MCP 单独监听。验证三种面板偏好、同场日志晚到与重复投递、命令和事件同时报错、普通日志合并、补读和关闭后不重复弹出。
- [x] 3.3 接入[普通战斗](../../../../src/features/battle/BattlePage.tsx)、[强化任务与幕间物语](../../../../src/features/rank-up-quest/RankUpQuestPage.tsx)和[运行状态面板](../../../../src/features/status/BattleRunStatusPanel.tsx)。用页面操作验证只认领已确认来源、预约停止反馈按 ID 隔离，启动参数、圣晶石确认、原暂停和停止功能保持可用。
- [x] 3.4 在 [App 测试](../../../../src/__tests__/App.test.tsx) 重放 MCP 已登记、首条进度在幕间启动请求与拒绝响应之间到达的时序。断言幕间页无误认领或错误停止入口，面板能操作原战斗。另测运行中和静默暂停的强化任务跨页启动遭拒。
- [x] 3.5 用相同页面入口重放强化任务释放、幕间获准、连接日志及错误早于启动成功响应的时序。只投递主干的战斗业务消息，断言保留日志、停止计时、面板无残留停止入口、普通战斗可再次开始。再覆盖正常接续、回包先到和通知漏收。
- [x] 3.6 用窗口测试验证订阅失败仍能读取、已确认运行在补读失败时可停止、重试恢复、页面卸载后返回、不同账号及旧窗口回调隔离。回归非战斗通道的操作、日志和切服行为。

## 4. 预览与整体校验

- [x] 4.1 同步[浏览器预览](../../../../src/devMock.ts)、[事件转发](../../../../src/tauri.ts)和 [Storybook 模拟](../../../../.storybook/tauri.ts)。用模拟 IPC 测试确认启动响应、通知和查询身份一致，重复启动遭拒时不会改写原运行及最近队伍。
- [x] 4.2 更新受影响的 [StatusBar Story](../../../../stories/StatusBar.stories.tsx) 和交互用例。运行 `pnpm build-storybook` 与相关 Playwright 用例，核对无记录、活动、失败和停止后的操作及统计。
- [x] 4.3 运行 `pnpm build`、`cargo test --manifest-path src-tauri/Cargo.toml` 和 `cd sidecar/cv-runtime && poetry run pytest`。核对 Windows x64 应用菜单及 macOS Apple Silicon 工具菜单的抓包返回路径、国服与日服入口，记录模拟和实测范围。
- [x] 4.4 运行 `openspec validate establish-battle-run-lifecycle --strict` 和 `git diff --check`。对照两份规格检查场景覆盖，确认桌面不再依赖旧 MCP 启动通知，未修改 4A 控制协议、非战斗执行器或引入 4B 新控件。

## 5. 窗口请求与补读回归

- [x] 5.1 在账号窗口保存启动等待和失败反馈，验证跨页返回、来源隔离、新运行清理旧错误和圣晶石确认期间的竞争拒绝。
- [x] 5.2 分离业务版本与查询完成判断，测试不同返回顺序下旧查询带回更高版本仍保留最新错误，重试成功可恢复。
- [x] 5.3 分离快照恢复与启动展示，跨补读和重试保留成功身份，覆盖历史终态、面板提前查询、漏收通知和迟到响应。
- [x] 5.4 先按版本补入有界原始日志再合并进度，回归乱序分段、调试及工具日志、去重与容量。
- [x] 5.5 运行前端检查、严格验证 OpenSpec，复审六处修复、跨页及账号隔离、启动与停止相关时序。

## 验证记录

### 窗口请求与补读修复后

- `pnpm build` 通过，94 个测试文件中 1,178 项通过。新增 17 个用例，覆盖跨页拒绝、旧查询与新错误交错、竞争启动、历史终态、重试、同场日志乱序及容量。复审补充了拒绝与补读先后顺序，以及圣晶石确认期间漏收 MCP 登记的回归。
- Rust 战斗命令、业务发布、累计进度和账号运行时定向测试 92 项通过。本轮未改 Rust、IPC 或 Python。
- `pnpm build-storybook` 通过。状态栏和固定助战暂停的 14 项 Playwright 检查中，12 项通过。「更新安装完成」弹窗的浅色和深色截图分别与基准相差 1 和 3 个像素。使用修复前的前端副本重建复测，两张实际截图与修复后逐字节相同，未更新基准。
- `openspec validate establish-battle-run-lifecycle --strict` 和 `git diff --check` 通过。命令及事件时序由组件测试模拟，未在原生 WebView 或实体设备联调。

### 首轮实现

- `pnpm build` 通过，包含 ESLint、TypeScript、94 个测试文件中的 1,161 个用例及 Vite 构建。窗口回归覆盖竞争遭拒、错误早于启动回包、补读早于启动通知、旧查询与新错误交错，以及预约停止反馈迟到。
- Rust 全量测试 1,860 项通过、13 项忽略。Python 回归 1,688 项通过、6 项跳过。改动的 Rust 文件格式检查通过，仓库其他文件仍有原有格式差异。
- Storybook 构建及 12 项状态栏 Playwright 检查通过，含浅色桌面、深色窄窗口和 150% 字号。未变更截图基准。
- Windows 应用菜单、macOS 原生菜单、国服及日服切页和 Tauri 消息时序使用组件测试模拟。未在实体设备或原生 WebView 中联调。4B 的通用控制与业务事件交错留在后续接入阶段验证。

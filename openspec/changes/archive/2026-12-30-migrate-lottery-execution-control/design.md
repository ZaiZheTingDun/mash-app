# Design

## Context

[提案](proposal.md)说明迁移动机，[增量规范](specs/lottery-draw/spec.md)定义点击与收尾行为。3A 基于已合并的 [#316](https://github.com/ZaiZheTingDun/mash-app/pull/316) 和 [#320](https://github.com/ZaiZheTingDun/mash-app/pull/320)，沿用[通用控制规则](../2026-12-30-add-automation-execution-control/specs/automation-execution-control/spec.md)。

[奖池命令](../../../../src-tauri/src/commands/automation/lottery_draw.rs)有独立的启动线程。当前账号句柄保存状态和一份 `OperationCancellation`，工作线程持有租约。[点击循环](../../../../src-tauri/src/commands/automation/lottery_draw/runner.rs)用相同的取消来源检查停止并等待。设备取消已能中断这段等待，但设备等待按实际时间计时，不能保存暂停前的间隔余量。

[奖池页面](../../../../src/features/lottery-draw/LotteryDrawPage.tsx)和[状态栏](../../../../src/features/status/useWindowTasks.ts)依靠当前账号的状态查询和事件判断设备占用。事件没有运行标识，发布顺序必须与任务切换一致。

## Goals / Non-Goals

**目标**

让奖池使用现有的单次运行控制，保持其独立启动、无识别点击循环和终态发布顺序。只在奖池需要等待的位置接入通用能力，避免引入战斗帧源、状态机或统计维护。

**非目标**

3A 不提供用户暂停入口，不改 `set_automation_paused` 的战斗语义，不新增 Tauri 命令、事件、状态值或 MCP 工具。没有真实设备暂停来源，内部暂停仅由 Rust 测试驱动。维持原页面假设，不做页面恢复、断线重连、错误重试或抽取结果判断。不迁移强化、召唤等其他执行器。

## Decisions

### 1. 工作线程持有运行，账号句柄保存控制和状态

| 位置 | 持有内容与职责 |
| --- | --- |
| `start_lottery_draw` | 沿用账号级奖池锁、位置读取和目标快照。由本次预留的租约创建唯一的 [AutomationRun](../../../../src-tauri/src/automation_control/run.rs)，发布控制句柄和 `Starting` 后将运行移交工作线程 |
| `LotteryDrawHandle` | 保留 `LotteryDrawStatus`，把原取消字段替换为 `Option<AutomationControl>`。空闲和终态没有活动控制。负责本账号状态查询、停止和事件顺序 |
| `execute` | 独占运行直到触控会话收尾。通过 `run.control()` 获取同一份控制状态，设备预留时才从 `run.lease()` 取得短期取消句柄供 `device.reserve` 借用 |
| `runner::run`、`repeat_taps` | 借用 `&AutomationControl` 控制点击与间隔。无需知道租约、账号、窗口或状态事件 |

[OperationCancellation](../../../../src-tauri/src/device_operation/cancellation.rs) 负责绑定设备，与本次控制共享停止信号。若账号句柄或点击闭包在租约释放后仍持有它，设备绑定也会保留。控制句柄只引用信号、暂停状态和时钟，保留它不会延长设备占用。无需额外停止标记、信号转发或任务注册表。

### 2. 保留独立启动和原有事件顺序

1. 按原顺序读取本账号位置，读取失败仍回退到默认位置。预留账号操作或取得设备目标同步失败时直接返回错误，释放已取得的资源，不覆盖上次状态，不发布 `Starting`。
2. 发布 `Starting` 后如创建线程失败，释放未被接管的运行，清空控制，发布 `Error` 并向启动命令返回同一原因。
3. 工作线程在准备前检查共享停止信号。沿用连接、绑定、创建 `TapSession` 的顺序。已开始的设备调用按原时序返回，取消先于绑定提交时沿用设备层的拒绝规则。准备成功后在原奖池锁内复查取消，再决定能否发布 `Running`。准备期间的暂停留到首击前处理。
4. 复用奖池锁串行处理该账号的状态更新与事件发布。设备连接、短按、暂停和间隔等待都在锁外执行，避免阻塞状态查询和停止。下一次启动不能越过上一次的终态发布。

沿用 `get_lottery_draw_status` 和 `lottery-draw-status` 的 `idle / starting / running / stopping / stopped / error`。内部暂停时对外仍为 `running`，保持设备占用。将通用控制阶段直接映射成新状态会要求页面和状态栏一起适配，留到统一前端控制阶段。

### 3. 每次短按前检查，间隔本身也能暂停

| 时机 | 处理 |
| --- | --- |
| 首击和每次后续短按前 | 调用 [checkpoint()](../../../../src-tauri/src/automation_control/mod.rs)。首击没有前置延时。即便上一次等待已结束，也检查放行前新到的请求 |
| 短按放行后 | 一次 `TouchBackend::tap` 是完整动作。请求若晚于放行，本击允许完成。暂停请求先保持待定，停止也不撤回在途命令 |
| 短按成功返回 | 为此次间隔采样一次 400–600 毫秒，交给 `control.wait(duration)`。已停止时等待直接返回取消，已请求暂停时可在这里挂起 |
| 等待中暂停、继续 | 使用同一个有效时间截止点。继续后等完余量，下一击仍需通过检查。重复唤醒不重采样、不重算完整间隔 |
| 短按失败 | 直接进入收尾，不再等待暂停、生成下个间隔或补发短按 |

`wait` 已负责冻结运行时钟和唤醒。普通设备等待和 `wait_for_stop` 都只响应停止，单独在循环顶部加暂停检查会让暂停期间的等待继续消耗。奖池没有暂停事件和周期维护需求，直接使用 `checkpoint` 与 `wait` 即可，无需自建时钟、轮询或观察回调。暂停中的停止按取消退出，不将取消转换为设备错误文案。

位置换算仍使用启动时读取的相对坐标和触控尺寸。未选点时沿用 1920 × 1080 下的 (630, 655)，[触控层](../../../../src-tauri/src/touch/mod.rs)每击仅施加一次每轴 ±6 设备像素抖动。暂停后保留同一会话，不重新读取设置或截图。选点弹窗仍可独立截图和保存，新位置供下次启动使用。

### 4. 统一停止信号，保留奖池的终态判定

| 停止来源 | 生效方式及事件 |
| --- | --- |
| 页面停止 | 仅在 `Starting` 或 `Running` 且有活动控制时调用 `request_stop()` 并发布一次 `Stopping`。重复停止、空闲停止和终态后的停止不改变状态 |
| 关闭账号 | [begin_close](../../../../src-tauri/src/device_operation/mod.rs) 先取消租约对应的操作，[关闭流程](../../../../src-tauri/src/profiles/shutdown.rs)再异步调用 `stop_all_for_profile`。首个取消即可让启动检查发现停止，或唤醒暂停和间隔等待。若线程先收尾，可直接发布 `Stopped`，不补发 `Stopping` |

保留现有 `execute` 的终态判定时点。工作线程在奖池锁内检查共享停止信号，已取消时即使在途准备或短按返回错误也确定为 `Stopped`。未取消的错误保留原始原因并确定为 `Error`。判断依据是取消状态，避免依赖设备错误字符串。判定后到达的停止不覆盖结果。

在途调用返回、触控会话及临时设备引用清理完毕后，清空账号控制并释放 `AutomationRun`，再更新和发布终态。此时本次操作不再阻止其他账号绑定原设备。终态回调可验证设备已经释放，不在持锁的回调中重入奖池命令。

### 5. 保留后端差异

Windows x64 和 macOS Apple Silicon 的[通用连接](../../../../src-tauri/src/device/android.rs)沿用 ADB Input 和横屏触控尺寸。Windows 的 [MuMu 原生连接](../../../../src-tauri/src/device/mumu.rs)需保留 `TapSession._stream` 到触控结束，沿用实例及已知本地端口的绑定规则。强制共用战斗视频启动流程会改变通用连接的依赖。两种路径下奖池循环都不消费画面。国服、日服及其他现有可用入口按相同规则点击，继续依赖用户打开正确布局，不新增服区判断。

## Risks / Trade-offs

- **设备占用晚于终态释放** → 用真实账号协调器和模拟设备验证终态通知时可重新预留。若失败，检查是否仍持有完整的设备取消句柄。
- **点击间隔测试误把采样当作已进入等待** → 通过租约信号的测试观察接口确认线程已阻塞，配合可控时钟和通道验证余量，避免用真实睡眠推测调度。
- **内部暂停与用户可见状态不同** → 3A 只在测试中主动请求暂停。后续开放用户控制或真实设备信号时再同步展示暂停原因和继续入口。

## Migration Plan

先固定原有启动、占用、停止与错误行为，再一起切换奖池句柄、工作线程和点击循环，补齐暂停与并发回归测试。同步更新[总览](../../../../docs/state-machines/README.md)及[奖池状态机](../../../../docs/state-machines/lottery-draw.md)。无需数据迁移。回退时整体恢复奖池原控制路径即可，通用控制和战斗迁移保持独立。

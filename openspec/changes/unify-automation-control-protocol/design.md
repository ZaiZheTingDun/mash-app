# Design

## Context

[第一阶段](../add-automation-execution-control/design.md)已把租约、取消信号、暂停和计时分开。五类执行器迁移后，[账号运行时](../../../src-tauri/src/profiles/runtime.rs)各自持有五个模式句柄，[设备协调器](../../../src-tauri/src/device_operation/mod.rs)负责互斥。预检时可能已有租约，战斗结束后也可能保留历史句柄，两者都不能独自证明当前有可控制的任务。

[战斗](../../../src-tauri/src/runner/runtime.rs)的普通暂停和业务决策对旧前端都显示为 `paused`。其他四类任务在通用暂停期间仍可保留原业务状态。[窗口状态读取](../../../src/features/status/useWindowTasks.ts)会用事件替换旧任务数据，部分查询只返回状态。混入新的枚举或只含暂停字段的业务事件可能导致任务提前结束、计数被覆盖或产生重复日志。

## Goals / Non-Goals

**Goals**

让调用方凭一份完整快照确定当前控制对象、可执行的通用操作和等待原因。Rust 从已有生命周期和控制状态推导快照，命令、查询和事件遵循[同一契约](specs/automation-control-protocol/spec.md)。

**Non-Goals**

不创建全局任务管理器、第二套暂停状态或运行时钟。沿用执行器选定的安全点、在途动作、统计维护、停止与终态规则。4A 不新增前端交互、跨进程续跑、专用设备探测、通用恢复检查或 MCP 工具。默认暂停期间游戏页面未被手动切换，原业务重读画面的规则继续有效。

## Decisions

### 1. 增加独立的窗口级控制协议

在 [commands/automation](../../../src-tauri/src/commands/automation/) 下集中定义协议和五类任务适配，在 [lib.rs](../../../src-tauri/src/lib.rs) 注册两个命令。新接口按 `ProfileApp` 所属窗口解析账号，不接收 `profileId`。Rust serde 和 [src/types](../../../src/types/) 使用相同的 camelCase 字段和字面量。

| 接口 | 输入 | 输出 |
| --- | --- | --- |
| `get_automation_control` | 无 | 当前完整快照 |
| `set_automation_run_paused` | `{ kind, runId, paused }`，其中 `paused` 为布尔值 | 成功返回操作后采样的完整快照，业务失败返回 `{ code, message }` |
| `automation-control-changed` | 仅向所属账号窗口发送 | 与查询相同的完整快照，包含空闲变化 |

以友情点召唤清理中已暂停且设备刚恢复为例。

```json
{
  "revision": 18,
  "active": {
    "kind": "friendPointSummon",
    "runId": "c1b0c1db-30ee-4ed1-82fb-921bc3f95331",
    "phase": "paused",
    "manualPause": true,
    "device": "awaitingResume"
  }
}
```

初始快照为 `{ "revision": 0, "active": null }`。所有字段必传，只有 `active` 可为 `null`。版本为同一账号运行时内递增的整数，按 JavaScript 安全整数传输。运行 ID 是不透明的 UUID 字符串，不能用来比较先后。业务进度、错误结果和战斗报告仍从原接口读取。

原 `set_automation_paused({ paused })` 保持战斗专用，沿用空闲时暂停报错、继续无操作及原错误文案。若直接扩展该命令，旧战斗按钮的延迟调用可能控制到随后启动的其他任务。新接口始终使用明确目标，旧入口只复用战斗内部的请求判断。

### 2. 绑定已有句柄，控制权跟随顶层运行

在账号运行时放置轻量的控制快照发布器，保存当前运行键 `(kind, runId)`、最近一次生成的快照和版本。运行键仅用于路由与防止旧运行回写。发布器不保存租约、设备、控制句柄或可独立修改的暂停原因。任务准入仍由原设备协调器决定。按键只访问一个模式，避免依次扫描五个句柄时跨越两次运行。

| 顶层运行 | 身份与业务状态来源 | 控制边界 |
| --- | --- | --- |
| `battle` | [战斗启动](../../../src-tauri/src/commands/automation.rs)已有的 UUID 作为句柄只读身份，与统计和决策报告使用同一个 ID | 桌面各战斗入口、强化任务、幕间和 MCP 同路。区分 `current`、`latest_mcp` 及已结束的历史记录 |
| `lotteryDraw` | [奖池句柄](../../../src-tauri/src/commands/automation/lottery_draw.rs)的状态和本次控制 | 无须等到首次抽取或下一次进度事件才能反映暂停 |
| `servantEnhancement` | [从者强化句柄](../../../src-tauri/src/commands/automation/enhancement.rs)的生命周期和本次控制 | 沿用日服入口和原终态 |
| `craftEssenceEnhancement` | [独立礼装句柄](../../../src-tauri/src/commands/automation/craft_essence.rs)的生命周期和本次控制 | 国服两种策略共用一个类型，策略仍走业务协议 |
| `friendPointSummon` | [召唤句柄](../../../src-tauri/src/commands/automation/friend_point.rs)的生命周期和本次控制 | 国服百连、仅清理、联动礼装和回池共用同一个键，子流程不登记或注销 |

其他四类任务在安装句柄时生成 UUID，将它与原 `Option<AutomationControl>` 中的控制一起存取和移除。战斗直接读取句柄上的身份，无需获取报告锁。所有句柄仍从本次 [AutomationRun](../../../src-tauri/src/automation_control/run.rs) 取得共享控制。不要从取消信号构造新控制。

- 预检通过、安装本次句柄时同步登记身份，先于工作线程对外可见的推进。安装时读取真实取消状态，覆盖预检期间账号已请求关闭的情况。预检拒绝不登记，也不清除其他任务。
- 线程创建失败、启动早退、正常完成和取消都执行按键注销。用与顶层运行同寿命的清理守卫覆盖早退，不能由一次 IPC 调用或保留的历史句柄决定其寿命。
- 战斗让 [BattleFinish](../../../src-tauri/src/commands/automation/battle_notification.rs) 先完成统计和通知，再结束顶层运行。业务终态已发布但控制身份仍在时可见 `finishing`。其他模式按原有顺序在句柄锁内移除控制、释放运行并发布终态，允许直接转为空闲。
- 若新任务已取得租约并安装，迟到的旧注销只比较自己的键，绝不清空新任务。旧任务的异步通知只触发重读，不能重新登记旧键。保留历史结果或等待通知均不延长租约。

### 3. 按固定优先级组合生命周期和控制快照

先校验账号当前键和模式句柄身份。空闲写请求返回 `noActiveRun`，目标已更换返回 `runMismatch`。随后按下表从上到下取首项，始终附带同次 [ControlSnapshot](../../../src-tauri/src/automation_control/mod.rs) 的 `manualPause` 和 `device`。无需前端根据旧业务字符串或多个布尔值自行重建阶段。

| 条件 | `phase` | 新命令行为 |
| --- | --- | --- |
| 已取消 | `stopping` | 返回 `stopping`，停止后不再放行 |
| 业务已结束，顶层尚未退出 | `finishing` | 返回 `finishing`，不改动结果 |
| 战斗 `awaiting_decision()` 为真 | `awaitingDecision` | 返回 `decisionRequired`，沿用原决策入口 |
| 通用时钟已暂停 | `paused` | 可补充手动请求或显式继续 |
| 已有暂停原因，尚未挂起 | `pausing` | 可补充或撤回请求，时钟仍在走 |
| 通用控制为 `Ready`，业务正在启动 | `starting` | 可先登记暂停，启动准备沿用原取消检查 |
| 通用控制为 `Ready`，业务可执行 | `running` | 可请求暂停，重复继续保持原状 |

`paused: true` 调用 `request_pause`。`paused: false` 调用 `request_resume`，设备为 `unavailable` 时返回 `deviceUnavailable` 且不缓存继续意图。设备为 `available` 或 `awaitingResume` 时一次清除手动请求与设备等待。原因可以重叠，未知观测不改值。命令不等待工作线程确认，返回时可能已到达安全点。控制层拒绝已取消请求时也映射为 `stopping`。

战斗在原状态锁内串行处理手动请求和检查等待。业务接管只清除尚未生效的手动请求。两种报告继续按原 `runId + checkId` 处理，解决后重读控制条件。旧 `Paused(Control)` 可能稍晚才更新，通用暂停是否解除以控制快照为准。保留 [MCP](../../../src-tauri/src/mcp/tools.rs) 的来源校验和原专用停止入口。`stop_after_current` 仅登记本轮后停止，由原结算路径决定结束时机。

### 4. 状态变化主动通知，统一重读并分配版本

仅观察命令返回会漏掉安全点确认，仅监听业务日志会漏掉奖池和其他无进度的等待。采用每账号一个可合并的刷新通知，通知只表示需要重读。查询和命令可直接同步取得最新快照，无须等待异步发送。

1. 账号运行时持有容量为一的非阻塞通知通道，复用现有 Tokio 运行时。通用控制只接收可选的弱发送端，传递空通知，不持有窗口、业务类型、账号或回调。接收方等待期间不强持有账号，账号释放后退出。未接入通知的控制仍能独立工作。
2. 手动意图、设备状态、停止和实际冻结时钟发生变化时发出通知。覆盖 `checkpoint`、`wait` 和 `wait_observed` 共用的暂停确认点，途经旧命令和 MCP 的变化同样生效。账号[关闭流程](../../../src-tauri/src/profiles/shutdown.rs)在 `begin_close` 返回后补一次刷新，覆盖直接取消租约的路径。[ControlSignal](../../../src-tauri/src/control_signal.rs) 和 `OperationCancellation` 保持独立。
3. 安装、启动完成、战斗进入或退出决策、终态及注销也触发刷新。维护唤醒、普通检查点和进度日志不主动发送控制事件。通道已有待处理通知时可合并，接收方先取通知再重读，采样期间的新变化保留下一次唤醒。
4. 查询、写请求与通知处理共用一条采样路径。短暂读取路由键后释放发布器锁，取得对应模式句柄和必要的业务状态锁，再进入发布器临界区复核键，读取实时控制快照、比较完整内容并分配版本。写请求在同一身份校验和业务串行边界内执行，成功后重新采样。键变化时查询重读，写请求不得换目标重试。
5. 只有内容发生变化才增加版本，注销时也遵守该规则。同步调用若先生成了新版本，同样安排发送。接收方按最近已发送的版本去重，避免查询抢先读到变化后吞掉事件。释放锁后用 `ProfileApp::emit` 发送。发送失败不回滚控制或影响执行，重查仍能取得真实状态。

锁顺序为单个模式句柄、必要的业务状态、发布器、停止信号、控制状态。禁止持有发布器锁再查模式、读报告、释放租约或调用 IPC。底层通知只尝试入队，不能同步回调模式层。沿用战斗锁外观察、统计维护和有效运行时间，保持原停止唤醒路径。

后续 4B 在同一账号窗口内先订阅再查询，对事件、命令响应和查询取最高版本。运行 ID 随任务更换，版本跨空闲连续。切换账号运行时应丢弃上一运行时的版本。控制事件不写业务日志，查询不能覆盖已知业务进度。

## Risks / Trade-offs

- **状态快速切换** → 可能合并尚未观察到的中间状态。协议提供当前值，调用方不应靠累计事件计时。用屏障固定在途动作、确认挂起和停止收尾，分别验证每个持续状态可见。
- **业务终态与设备释放先后不同** → 不从旧状态推断设备空闲，不让控制协议改变设备准入。覆盖旧任务晚注销、同类连续运行及跨模式立即启动。
- **旧协议仍被使用** → 只添加独立通道。保留奖池显式停止的 `stopping → stopped`、其他模式取消与失败的既有裁决、礼装策略、友情点批次和战斗报告。控制状态不新增业务日志。
- **设备变化暂时只能模拟** → 用已有控制输入测试不可用、未知、恢复和手动请求重叠。Windows x64 和 macOS Apple Silicon 共用协议，国服、日服沿用各自任务支持范围。真实监测留给后续 iPhone 镜像接入，其他设备默认可用。

## Migration Plan

先定义协议和账号级发布路径，再逐类接入现有任务，最后注册新命令并同步类型、测试和状态机文档。4A 不切换现有调用方。回退时可移除新增绑定、通知和 IPC 声明，保留前几阶段的执行控制，无需迁移持久化数据。

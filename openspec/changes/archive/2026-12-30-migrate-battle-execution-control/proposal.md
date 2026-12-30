# Proposal

## Why

[第一阶段](../2026-12-30-add-automation-execution-control/design.md)已提供单次运行控制，战斗仍分别使用设备取消信号、战斗停止和暂停标记、线程局部时钟。关闭账号时这些入口可能先后生效，暂停期间的进度保存和固定助战重新取帧也依赖战斗自己的等待循环。

## What Changes

- 桌面与 MCP 发起的战斗统一由 `AutomationRun` 持有租约，启动、执行、串行子流程和收尾共用同一个 `AutomationControl`。设备操作端取消后，战斗无需等待第二个停止请求即可退出等待。
- 保留原有完整动作之间的暂停位置。主循环轮询和首次进入助战页的两秒等待也能响应暂停，继续后等完剩余时长，沿用当前位置的识别规则。保持编队检查、固定助战的专用处置和本轮后停止逻辑。
- 用运行时钟计算业务超时，保留统计、历史、设备通信和手势各自的真实时间。暂停时仍能发布状态和定期保存统计。
- 保留现有状态、事件、任务身份、最近使用队伍、战斗历史与通知行为。覆盖启动时关闭账号、暂停中停止和旧句柄迟到等并发场景。

## Capabilities

### New Capabilities

- `battle-execution-control` 规定同一次战斗在启动、执行、通用暂停、业务等待与收尾期间如何响应控制请求，以及控制结果如何体现在现有战斗状态和记录中。

### Modified Capabilities

无。沿用[战斗轮次与均时](../../../specs/battle-round-progress/spec.md)、[最近使用队伍](../../../specs/recent-battle-formations/spec.md)、[编队检查](../../../specs/prebattle-formation-verification/spec.md)和[固定助战](../../../specs/pinned-battle-support/spec.md)的现有规则。

## Impact

覆盖共用战斗执行器的普通与进阶战斗、戴冠战、强化任务和幕间物语。涉及 Rust 战斗命令、执行器、通用控制等待、启动及视频流重试的取消判断、MCP、调试入口、战斗记录和状态机文档。

从者强化、概念礼装强化、友情点召唤和奖池抽取继续使用原执行器。共享启动接口只适配既有取消来源。保持 Tauri、MCP 和 Python sidecar 的外部协议，不新增前端操作、设备监测、iPhone 镜像接入或通用页面恢复。

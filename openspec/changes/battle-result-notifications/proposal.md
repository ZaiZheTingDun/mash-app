# Proposal

## Why

后台刷取时，用户需要切回 Mash 才能知道任务是否结束、实际刷了几轮，或设备在哪一步失败。此变更落实 [GitHub #211](https://github.com/ZaiZheTingDun/mash-app/issues/211) 的战斗刷取部分。

## What Changes

- Windows 和 macOS 在战斗任务完成或失败时发送桌面通知，支持窗口最小化和后台运行。每次运行最多一条。
- 「本轮后停止」在结算后报告实际完成轮数。「立即停止」静默结束。
- 通知权限和投递结果独立于任务执行及结果记录。
- 首版覆盖普通战斗、强化任务和幕间物语。从者强化、礼装强化、友情点召唤和无限池留待后续。

## Capabilities

### New Capabilities

- `battle-result-notifications` 定义战斗结果通知的时机、内容和投递失败时的行为。

### Modified Capabilities

## Impact

涉及 Rust 战斗启动、运行收尾和 Tauri 桌面通知集成。复用现有轮数、错误和项目数据，沿用现有战斗历史格式。

# Proposal

## Why

调试时需要验证牌面上是否出现特定从者、卡色和纹章的组合。同一从者的同色卡也可能佩戴不同纹章，单靠卡色与归属无法确认目标卡。

## What Changes

- 在现有「指令卡识别」中配置一组从者、卡色、纹章条件，对同一张选卡截图逐条检查并显示命中槽位。
- 仅加载本次条件中指定的纹章模板。沿用官方 v22→v23 补丁的手动导入和 v22 启动门槛。
- 本次提供调试验证。自动出牌接入留待后续变更。

## Capabilities

### New Capabilities

- `command-code-recognition` — 在指令卡调试面板验证指定从者、卡色和纹章的组合。

### Modified Capabilities

## Impact

涉及资源清单、Rust 图鉴及调试 IPC、Python CV、React 调试面板和截图叠层。

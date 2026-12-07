# Proposal

## Why

用户用 Reqable、Charles 等工具取得 FGO 登录响应后，需要能直接把数据带进 Mash。手动导入也能复用 Mash 已导出的响应，方便在无法实时抓包时查看账户物品和使用编队自动补全。

## What Changes

- 在「数据抓包」的历史记录区提供「手动导入」，沿用 Chaldea 的「从剪贴板导入」和「从文件导入」两种操作。
- 国服和日服均支持导入 JSON 和 Base64 文本响应，包括经 URL 编码的 Base64。Mash 已导出的响应正文可通过同一入口导回。gzip 和 raw deflate 的兼容留到后续。
- 在本地识别登录响应并预览账户物品与目标账号配置，必要时请用户确认服区。确认后新增一条抓包历史，可供同服编队自动补全使用。

## Capabilities

### New Capabilities

- `packet-capture-import` — 从剪贴板或文件预览并保存外部登录响应，在当前账号配置中使用导入的抓包记录。

### Modified Capabilities

## Impact

- 涉及数据抓包页面、Tauri 导入命令、国服和日服正文解析，以及账号配置内的抓包历史与服区索引。
- Windows x64 和 macOS Apple Silicon 复用现有桌面文件选择和系统剪贴板。导入在本地处理，可在设备离线时使用。

# Proposal

## Why

工具菜单每次保存设备原始截图都预填 `mash-screenshot.png`。用户连续截图时需要反复改名，整理多个服区的图片时也难以从文件名辨认来源和先后顺序。

## What Changes

- macOS「工具 → 截图…」和 Windows 应用菜单「截图…」统一预填 `<服务器标识>-YYYYMMDDHHmmss.png`。例如，国服在电脑本地时间 2026 年 12 月 31 日 23:03:05 截图时，默认名为 `cn-20261231230305.png`。
- 每次截图使用发起窗口所在账号当次生效的服务器标识（`cn`、`jp`、`tw`）和采集时间。
- 用户仍可改名、选择目录或取消。保留原始 PNG 内容及现有扩展名处理规则。

## Capabilities

### New Capabilities

- `device-screenshot-export` 规定用户从应用菜单手动导出设备原始截图时，保存对话框如何预填文件名并接受用户修改。

### Modified Capabilities

无。

## Impact

涉及 Rust 的 `src-tauri/src/device/manager/screenshot.rs`、单元测试和本地时间依赖声明。沿用现有菜单事件、Tauri 命令和设备后端，无需新增设置或迁移数据。自动战斗和诊断截图的命名保持不变。

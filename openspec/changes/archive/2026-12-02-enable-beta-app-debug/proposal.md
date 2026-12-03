# Proposal

## Why

Beta 用户需要在测试发布包时按需使用应用调试设置。当前设置入口仅在开发构建显示，发布构建的后端也会把调试设置恢复为默认值。

## What Changes

- 在 Beta 和开发版的「设置 → 应用」中显示「应用调试」。正式版隐藏该入口。
- Beta 支持手动调整调试设置、保存设置并在运行时使用已保存的值。新配置沿用关闭诊断的默认值。
- 在「应用调试」页底部显示「此处为开发者选项，请勿更改。」，复用「阈值设置」全局说明的显示方式。

## Capabilities

### New Capabilities

- `app-debug-settings` 定义应用调试设置的可用版本、设置保存行为和页脚警告。

### Modified Capabilities

## Impact

- 涉及设置导航、应用调试页面、Beta 构建识别和 Rust 的调试设置读写。

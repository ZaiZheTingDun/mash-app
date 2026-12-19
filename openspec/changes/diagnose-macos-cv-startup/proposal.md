# Proposal

## Why

当前 Apple Silicon 版 CV 运行时的原生依赖要求 macOS 14 或更高版本。旧系统上进程可能在加载 NumPy 时退出，用户却只看到重新下载建议。系统版本可以在启动进程前直接确认，重复下载同一运行时无法补齐系统接口。

## What Changes

- 每次需要新建 CV 进程时，在统一入口检查 Apple Silicon Mac 的系统版本。检查独立于运行时输出和错误文案。
- **BREAKING** 仅当确认 macOS 低于 14 时，阻止本次 CV 进程启动，向发起操作的账号显示实际版本、最低要求和升级后重试的建议。
- macOS 14 及以上或无法确认版本时继续尝试启动。Windows 跳过检查。实际启动后发生的错误沿用现有处理。
- 允许用户重试。保持 Mash 启动、配置编辑、资源管理、已运行的 CV 进程及其他无需新建 CV 进程的操作不变。

## Capabilities

### New Capabilities

- `cv-runtime-startup`：在创建 CV 进程前统一检查主机兼容性，明确阻止范围、提示和重试行为。

### Modified Capabilities

## Impact

改动集中在 Rust 的 `platform` 和 `screen` 模块，覆盖自动化、调试等共用的 CV 启动路径。复用现有失败反馈和清理流程，无需修改前端 IPC、资源安装状态、CV 运行时包或 Mash 的最低安装版本。

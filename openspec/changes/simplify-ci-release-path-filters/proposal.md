# Proposal

## Why

类似 #208 的 Beta 清理改动目前会启动前端、Rust、CV 完整检查，并在合入 `main` 后触发 Windows 与 macOS 的 Beta 构建。把纯发布后处理放到专用路径，CI 就能按文件路径选择检查，同时保留对实际构建输入的完整覆盖。

## What Changes

- 将 GitHub Beta Release、R2 版本保留等纯发布后处理的实现和可独立调整的工作流步骤放到专用路径。安装包构建、签名校验、运行时、发布前验证和共享入口继续按构建相关路径处理。
- PR 和 `main` 推送共用一套基于变更路径的规则。纯文档跳过重型检查与 Beta 构建。纯发布后处理运行发布脚本和工作流检查。混合变更取各类检查的并集。
- 保留必需状态检查和手动入口。未知路径或无法完整比较时运行全部相关检查，`main` 推送继续走 Beta。
- 保留正式版发布以及现有 Beta 清理的依赖、失败处理和重跑语义。

## Capabilities

### New Capabilities

- `ci-release-triggers` 定义 PR 检查和 `main` Beta 构建的路径规则、保守回退和发布入口行为。

### Modified Capabilities

## Impact

- 涉及 `.github/workflows/`、发布后处理动作和脚本、发布测试以及 `docs/distribution.md`。
- Windows x64 和 macOS Apple Silicon 继续走现有两平台发布验证。切换方案的提交会修改 `app-release.yml`，因此本身仍具备 Beta 构建资格。

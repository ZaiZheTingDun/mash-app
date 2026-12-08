# Spec Delta

## Purpose

定义 Mash 的 PR 检查和 `main` Beta 构建如何根据变更路径运行，并在提交范围无法确认时保留构建与平台验证覆盖。

## ADDED Requirements

### Requirement: 按路径选择 PR 和 main 推送的检查

CI SHALL 根据完整变更的文件路径选择前端、Rust、CV、CV runtime 打包、发布脚本和工作流检查。Beta 自动构建仅在 `main` 推送的范围内决策。PR 的现有结果检查 SHALL 按实际应运行的任务报告状态。

#### Scenario: 纯文档变更

- **WHEN** PR 或 `main` 推送只修改 `docs/`、`openspec/` 或任意目录中的 `.md` 文件
- **THEN** 跳过重型测试、发布脚本检查和 Beta 构建
- **AND** PR 的现有结果检查正常结束

#### Scenario: 纯发布后处理变更

- **WHEN** PR 或 `main` 推送只修改明确隔离的发布后处理文件和文档
- **THEN** 运行发布脚本及工作流检查
- **AND** 跳过前端、Rust、CV、CV runtime 打包检查和 Beta 构建

#### Scenario: 应用或构建相关变更

- **WHEN** PR 或 `main` 推送修改应用源码、安装包内容、签名、打包、运行时、发布前验证或包含构建职责的发布工作流文件
- **THEN** 运行受影响的检查，且 `main` 推送中的变更触发 Beta 构建
- **AND** 前端和 Rust 源码按所属目录分别触发各自的检查

#### Scenario: CV 识别资源和 runtime 构建输入

- **WHEN** PR 或 `main` 推送修改 `src-tauri/resources/servers/` 下的模板或识别配置
- **THEN** 运行 Rust 和 CV 源码测试，且 `main` 推送触发 Beta 构建
- **AND** 只改这些资源时跳过 Windows CV runtime 打包

#### Scenario: CV 构建脚本和 Windows ADB 准备脚本

- **WHEN** PR 或 `main` 推送修改 `scripts/macos/build-cv.sh` 或 `scripts/windows/` 下的 `build-cv.ps1`、`common.ps1`、`prepare-windows-adb.ps1`
- **THEN** 运行发布脚本检查、CV 源码测试和 Windows CV runtime 打包
- **AND** `main` 推送触发 Beta 构建

#### Scenario: 已归类的根目录配置或 Codex 文件

- **WHEN** PR 或 `main` 推送只修改 Node 或 pnpm 配置、`tsconfig.scripts.json`、其他已归类的前端配置或 `.codex/` 下的文件
- **THEN** 按路径规则运行前端检查、发布脚本检查或两者，且 `main` 推送触发 Beta 构建

#### Scenario: 混合变更和多提交推送

- **WHEN** 一个 PR 或 `main` 推送同时包含发布后处理与构建相关变更
- **THEN** 运行两类变更要求的检查，且 `main` 推送继续构建 Beta
- **AND** 同一推送中较早提交的构建变更也参与选择

#### Scenario: 构建文件移动到文档目录

- **WHEN** PR 或 `main` 推送把构建相关文件移动到文档路径
- **THEN** 旧路径仍参与检查和 Beta 决策

### Requirement: 路径判断遇到不确定时保守执行

CI SHALL 在路径未知或无法可靠比较完整提交范围时运行全部相关检查，且 `main` 推送继续构建 Beta。

#### Scenario: 未识别文件与文档一起变更

- **WHEN** PR 或 `main` 推送新增无法归类的文件并更新文档
- **THEN** 运行全部相关检查，且 `main` 推送继续构建 Beta

#### Scenario: 比较所需的提交或文件列表不可用

- **WHEN** 选择路径时遇到缺失提交、比较失败或文件列表不完整
- **THEN** 记录回退原因并运行全部相关检查，且 `main` 推送继续构建 Beta

### Requirement: 保留现有手动入口与发布顺序

路径规则 SHALL 保留手动运行和合并队列的 CI 行为。正式版手动发布及 Beta 发布后清理 SHALL 继续遵循现有成功条件和重跑行为。

#### Scenario: 手动正式版发布

- **WHEN** 维护者从默认分支手动运行正式版发布
- **THEN** 照常执行发布计划、两个平台的验证、发布及元数据同步

#### Scenario: Beta 更新通道已推进但 R2 清理失败

- **WHEN** Beta 更新通道已成功写入并回读验证，且 R2 保留步骤随后失败
- **THEN** GitHub Beta Release 清理仍运行并可单独重跑
- **AND** 清理保留最近三个相应版本和现有 Git 标签，正式版保留规则继续生效

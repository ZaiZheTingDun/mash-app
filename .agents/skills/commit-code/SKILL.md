---
name: commit-code
description: 用户要求提交代码、拆分提交、暂存并提交或准备 Git 提交时使用。
---

# 提交代码

## 工作流程

1. 检查工作区和暂存区，确认本次要提交的文件及代码块。
2. 优先按用户要求拆分或合并提交。未指定时，只拆分相互独立的改动，实现与直接相关的测试、文档一起提交。
3. 按[项目要求](../../../AGENTS.md#测试)验证改动，只暂存本次提交的内容。每次提交前核对暂存差异并运行 `git diff --cached --check`。
4. 仅要求准备时，完成约定的准备工作后停止。实际提交后返回提交哈希和简短说明，注明跳过的检查及原因。

## 保护已有改动

- 保留用户已有的工作区和暂存内容，排除无关改动、敏感信息及临时产物。无法安全分离时先询问。
- 未经授权，不修改源码、重写历史、创建分支、打标签或推送。
- 若提交钩子改动文件，重新检查差异再继续。提交失败时说明原因和当前工作区状态。

## 提交信息

使用 Conventional Commits 格式 `<type>(<scope>): <summary>`。

- `type` 选用 `feat`、`fix`、`refactor`、`perf`、`test`、`docs`、`build` 或 `ci`。
- `scope` 根据实际改动范围选择，优先沿用仓库惯例。
- `summary` 使用简洁的英文现在时，小写开头，末尾不加句号。

```text
feat(battle-runner): add setup persistence
fix(servants): handle missing metadata
```

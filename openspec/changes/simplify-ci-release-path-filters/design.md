# Design

## Context

`frontend.yml`、`rust.yml` 和 `cv.yml` 分别维护路径过滤，三者都把 `app-release.yml` 视为未知路径。`app-release.yml` 的 `plan` 另外比较 `main` 推送，只跳过纯文档。该工作流同时包含候选构建、签名复验、发布及清理。`publish.mjs` 推进更新通道前也会重新验证签名，因此整个发布脚本目录都可能影响安装包发布验证。

## Goals / Non-Goals

**Goals**

- 让 CI 用一份路径规则决定各 job 的执行结果。只要看到路径，就能判断发布后处理是否需要触发 Beta。
- 保持现有发布工作流的权限、运行顺序和重跑入口，继续验证 Windows x64 与 macOS Apple Silicon。

**Non-Goals**

- 应用功能、版本编号、安装包形态、签名密钥、发布目的地和保留数量的变更均超出本计划范围。

## Decisions

### 把清理实现移到专用路径，保留原 job 的依赖

将保留逻辑和独立调用入口放入 `scripts/shared/app-release/post-publish/`，将需要单独演进的清理 workflow 步骤放入 `.github/actions/app-release-post-publish/` 的本地 composite action。调用方保留现有 job、环境、权限和条件。R2 Beta 清理仍在更新通道推进后执行。GitHub 清理仍由独立 job 在确认推进成功后执行，R2 清理失败时也能运行。正式版 R2 保留仍从正式版发布流程调用同一规则并沿用告警行为。

`app-release.yml`、共享发布入口、候选组装和签名复验留在构建相关范围。`publish.mjs` 保留更新清单生成、签名验证及通道推进的入口。纯清理实现使用专用入口，避免后续日常维护需要改混合职责的文件。将整个 `publish` 挪入专用目录会把签名和通道验证也纳入跳过范围。独立可重用 workflow 同样可以提供路径边界，本地 composite action 可以沿用现有 job 的权限、依赖和重跑入口。

### 用一份无内容比对的路径表选择 job

保留现有 PR、`main` 推送、手动与 `merge_group` 入口。共用的 `changes.yml` 先确认完整 Git 比较范围，再用项目已经固定版本的 `dorny/paths-filter` 读取本地 Git 变更。各路径规则直接写在同一个 workflow 的 `filters` 中，并输出各检查与 Beta 的选择结果。PR 以 base 与 head 的合并基点为起点。`main` 推送比较事件的 `before` 与 `after`，包括该次推送的全部净变化。Git diff 将重命名视作删除和新增，使两端都参与选择。已归类的路径从 `unknown` 中排除。命中未知路径、比较失败或结果缺失时，使用共用的 `run_all` 运行全部检查。比较失败时记录原因。

| 路径范围 | 检查选择 | `main` Beta |
| --- | --- | --- |
| `docs/**`、`openspec/**` 和任意目录中的 `.md` 文件 | 现有结果检查 | 跳过 |
| `scripts/shared/app-release/post-publish/`、`scripts/__tests__/app-release-post-publish/`、`.github/actions/app-release-post-publish/` | 发布脚本和工作流 | 跳过 |
| `src/`、`public/`、根目录 `index.html`、Vite、Vitest、ESLint 和一般 TypeScript 配置 | 前端 | 构建 |
| `package.json`、`pnpm-lock.yaml`、`pnpm-workspace.yaml`、`.npmrc`、`tsconfig.scripts.json` | 前端和发布脚本 | 构建 |
| `src-tauri/` 的一般改动 | Rust | 构建 |
| Tauri 安装包配置、`.taurignore`、Windows 安装钩子与 ADB 清理脚本、内置 ADB 资源、runtime 清单和应用图标 | Rust 和发布脚本 | 构建 |
| `src-tauri/resources/servers/` | Rust 和 CV 源码测试 | 构建 |
| `sidecar/cv-code/` | CV 源码测试 | 构建 |
| `sidecar/cv-runtime/` | CV 源码测试和 CV runtime 打包 | 构建 |
| macOS 和 Windows 的 CV 构建脚本、`scripts/windows/common.ps1`、`scripts/windows/prepare-windows-adb.ps1` | 发布脚本、CV 源码测试和 CV runtime 打包 | 构建 |
| `scripts/` 的一般改动、`.codex/` | 发布脚本 | 构建 |
| `frontend.yml`、`rust.yml`、`cv.yml` | 各自定义的检查及工作流检查 | 构建 |
| 其他工作流文件、未归类的路径或无法完整比较 | 全部 | 构建 |

混合改动取各路径组对应检查的并集。CV 源码测试直接读取服务器模板和识别配置，因此这些资源同时触发 Rust 和 CV。前端类型归前端检查。保留现有结果检查名称和语义，由 job 条件跳过重型检查。工作流级路径过滤会让被跳过的必需检查停留在 Pending。专用路径使发布后处理的跳过范围可以直接审查。 [GitHub Actions 工作流语法](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax)

## Risks / Trade-offs

- 专用目录以后混入签名、打包或候选生成逻辑 → 在路径规则和发布文档中标明目录用途，测试构建路径与混合改动仍启用 Beta。
- 清理步骤迁移可能改变失败传播或重跑权限 → 保留原 job 和发布成功条件，通过模拟发布验证 R2 失败、GitHub 单独重跑、保留 Git 标签及正式版保留行为。
- 历史 #208 修改了混合职责的文件 → 原始补丁按路径规则仍属于构建变更。用同等清理改动迁入专用路径后的结果验证新规则。

## Migration Plan

先建立专用发布后处理路径并验证调用关系，再启用共用路径规则。迁移提交会修改构建相关的编排或共享入口，合入 `main` 时仍触发 Beta。回退时一起撤回路径规则和调用调整，恢复原有触发逻辑。

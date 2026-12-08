# Tasks

## 1. 隔离发布后处理

- [x] 1.1 将 GitHub Beta Release 清理、R2 保留规则及独立清理入口迁入专用脚本目录，调整现有调用和测试引用。运行 `pnpm check:scripts` 和 `pnpm test:scripts`，验证 Beta 保留三个版本、Git 标签保留及正式版 R2 保留行为。
- [x] 1.2 将独立清理步骤放入专用本地 composite action，并从原有 job 调用。通过工作流检查和模拟发布验证依赖、权限及失败传播，覆盖更新通道尚未推进、R2 清理失败后 GitHub 清理仍运行，以及 GitHub 清理可单独重跑。

## 2. 共用路径规则并接入 CI

- [x] 2.1 实现共用路径选择规则，以 PR 合并基点和 `main` 推送的完整变更范围为输入。用提交样例验证重命名两端、多提交推送、分叉 PR、未知路径及比较失败的回退。
- [x] 2.2 将规则接入前端、Rust、CV 与 App release，保留结果检查和现有手动、合并队列入口。运行工作流检查，验证纯文档 PR 的结果检查能结束，发布后处理会运行发布脚本和工作流检查，相关构建改动仍进入 Beta 发布计划。
- [x] 2.3 更新 `docs/distribution.md` 的自动 Beta 触发说明，对照路径表核对纯文档、纯发布后处理、构建输入、混合改动和不确定回退的结果。

## 3. 验证整体触发矩阵

- [x] 3.1 使用本地 Git 事件样例分别回放 PR 与 `main` 推送。覆盖迁入专用路径后的 #208 同类改动、纯文档、安装包内容、打包和签名、运行时、混合改动、未知路径及缺失提交。核对实际输出和各 workflow 的 job 条件。
- [x] 3.2 核对正式版手动发布及 Beta 的计划、两平台构建、签名复验、发布和清理依赖。运行发布脚本检查与工作流验证，记录本地测试、平台测试与真实 GitHub Actions 运行的验证范围。

## Verification

- 在 macOS 上使用 Node 22.22.2 通过 `pnpm check:scripts` 和 `pnpm test:scripts`。89 项通过，7 项 Windows 或 PowerShell 用例跳过。通过的用例包含 3 项 Git 比较范围测试。
- 用固定版本的 `dorny/paths-filter` 回放 42 类 PR 与 `main` 推送路径，覆盖前端和 Rust 目录、服务器资源同时触发 Rust 和 CV、ADB 和 CV 构建脚本触发脚本检查及 CV runtime 打包、已归类的根目录配置和 `.codex/`、全局 `.md` 排除及未知路径回退。另验证分叉 PR、多提交推送、重命名和比较失败。核对正式版手动入口、Beta 两个平台的矩阵与签名复验。用模拟 AWS/GitHub CLI 验证清理动作失败及重跑。
- 本地 `actionlint` 通过，忽略 v1.7.12 对 `concurrency.queue` 的已知误报。在 GitHub Actions 上已确认实现提交 `767074c1` 触发三套 PR workflow，前端检查通过。实际签名构建和发布未在此次 PR 验证中执行。

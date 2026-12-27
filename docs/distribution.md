# 发布指南

CV 识别代码随 App 内置；只有 Python 解释器、原生依赖和 OCR 模型组成的 runtime 独立下载。开发环境见[贡献指南](../CONTRIBUTING.md)，资源包发布见[资源更新流程](asset-bundle-update.md)。

## 版本与打包

- App 使用 `versions.toml` 的 `[app].version`，与 Tauri、Cargo 和 `vX.Y.Z` tag 一致。
- runtime 使用 `[mash_cv.runtime].<platform>`，各平台独立版本，对应 `cv-runtime/<platform>/X.Y.Z` tag。
- CV code 没有独立版本、远端 ZIP、下载状态或发布 tag。修改识别代码时发布新 App。

`src-tauri/build.rs` 将 `sidecar/cv-code/mash_cv/` 复制到生成的 `resources/mash-cv-code/mash_cv/`，排除 `models`、Python 缓存和字节码，保留轻量分类器资源。OCR 模型、依赖锁文件、启动器和原生构建器位于 `sidecar/cv-runtime/`。正式版仅从 App 资源目录加载代码；开发模式读取源码。旧版下载的 code 目录不再加载，也不会删除，以免影响仍使用它的旧 App。

`runtime-manifest.json` 仅保存每个平台的 runtime 版本、URL 和 SHA-256，格式见 [CV 资源](../src-tauri/resources/README.md#runtime-manifestjson)。

## GitHub Actions 发布

1. 在默认分支运行 [App release](../.github/workflows/app-release.yml)，填写已审查的 `source_ref` 和递增的 `app_version`。无需填写 CV code 版本或其他 workflow 的 run ID。
2. 流水线先固定源码 SHA、构建工具 SHA 和 runtime 清单，检查版本、tag、更新说明和 runtime 清单的版本、URL、SHA-256。检查不通过时直接失败，原因显示在 Summary；发布计划 artifact 保留 30 天。
3. 两个平台分别校验内置 CV code 与清单指定的 runtime。任一平台校验或构建失败，后续发布 job 不会执行，更新通道保持不变。
4. 发布成功后合并 `codex/app-release-<version>` 版本同步 PR；发生冲突时手动同步发布提交。发布已完成的产物不会因同步失败而撤回。

要为正式版的某条更新署名，在 `CHANGELOG.md` 对应条目末尾用隐藏注释标出本仓库的 PR 编号，例如 `- 国服刷本时支持自动喂梦火。 <!-- pr:273 -->`。同一条涉及多个 PR 时用逗号分隔，如 `<!-- pr:273,279 -->`。子项无需重复标注。

创建 GitHub Release 草稿时，脚本查询已合并 PR 的作者，在该条末尾追加 ` - @用户名`，同一条内去重，跳过 ZaiZheTingDun 和机器人。未标注或查询失败的条目保留原文，发布照常继续。应用内的当前和历史更新说明均不显示标记或署名。重试发布时保留已有草稿的正文。

流水线每次从固定源码构建一个内部 code 验证 ZIP，版本名跟随目标 App；它只用于两个平台的兼容性验证和候选留存，不上传 R2，不创建独立 GitHub Release。Windows x64 和 macOS Apple Silicon 使用同一份 code 候选与各自固定的 runtime，运行源码测试、冻结 runtime 协议/OCR 检查、Rust 安装测试和 App 构建。

构建时将 code 打入 App。只有两个平台都通过后，才验证 updater 签名、条件上传 App 产物、通过 R2 API 回读校验 SHA-256、创建 App tag/GitHub Release，最后更新 `stable`、`windows-stable` 以及直接下载入口。两个通道包含本批次的平台条目。macOS Intel 暂不参与该发布矩阵。

CI 的 runtime 下载、产物回读、通道和直接下载入口校验统一走 R2 API，不把 runner 对公开 CDN 的访问结果作为发布门槛。App 清单与安装包下载地址继续使用公开 CDN；API 校验确认存储内容一致，不证明每个用户的 CDN 访问结果。

正式版发布完成并回读验证更新通道及最新安装包后，流水线在 R2 保留当前版本和最近九个旧版本，按版本号清理 `releases/versions/` 下的更新产物和安装包。版本化安装包只存放在 `releases/versions/v<版本号>/<平台>/` 下，Windows 的 EXE 同时用于安装和更新，macOS 分别提供 DMG 安装包和应用更新包。官网固定下载地址仍使用 `downloads/latest/`。更高版本的待发布产物留给对应发布处理。GitHub Release 仍可下载历史安装包。若清理中断，流水线记录警告，下次正式发布会继续清理。

### Beta 自动发布

合并到 `main` 后，[App release](../.github/workflows/app-release.yml) 会按对应的提交排队构建 Mash Beta。PR 和 `main` 推送共用一套[路径规则](../.github/workflows/changes.yml)。

| 改动范围 | CI 检查 | `main` Beta |
| --- | --- | --- |
| `docs/`、`openspec/` 或任意目录中的 `.md` 文件 | 结果检查 | 跳过 |
| 仅改发布后处理，可同时改文档 | 发布脚本和工作流检查 | 跳过 |
| 应用源码、安装包内容、签名、打包或运行时 | 受影响的检查 | 构建 |
| `frontend.yml`、`rust.yml`、`cv.yml` | 各自定义的检查及工作流检查 | 构建 |
| 其他工作流文件、未归类的根目录配置或其他未知路径、无法完整比较 | 全部 | 构建 |

应用源码按所属目录触发检查。`src/`、`public/`、`.storybook/` 和 `stories/` 对应前端，`src-tauri/` 对应 Rust，`sidecar/cv-code/` 对应 CV 源码测试，`sidecar/cv-runtime/` 还会触发 CV runtime 打包。`scripts/` 的一般改动运行发布脚本检查。一个 PR 或推送包含多类变更时，运行各类要求的检查。保留规则及独立清理脚本位于 `scripts/shared/app-release/post-publish/`，清理动作为 `.github/actions/app-release-post-publish/`，对应的独立测试位于 `scripts/__tests__/app-release-post-publish/`。新增签名、打包或候选生成逻辑应放在现有构建相关路径。

Beta 版本号在该提交的 App 版本后直接加上 `-beta.<GitHub Actions 运行编号>`，例如 `0.33.0-beta.148`。无需准备 Beta 更新说明或合并版本同步 PR。

Windows x64 和 macOS Apple Silicon 都通过现有的测试、CV runtime 兼容性检查和更新包签名校验后，流水线创建 `beta/v<version>` 标签和 GitHub 预发行版。首次从预发行版下载安装，后续由 Beta 检查 `releases/beta/latest.json`。Beta 图标在 Mash 原图上叠加 `BETA` 标记，并使用独立的 App 标识和数据目录。首次启动时需要单独下载资源和 CV runtime。

R2 上的 Beta 产物位于 `<R2_PREFIX>/releases/beta/versions/`。新清单写入并回读验证后，流水线保留当前版本和最近两个完整的旧版本，清理其余 Beta 版本目录及残留文件。若清理失败，可重试发布 job，或由下一次成功发布继续清理。

Beta 更新清单写入并回读验证后，`Clean up GitHub Beta releases` job 按发布时间保留最近三个 GitHub Beta 预发行版，删除更早的 Beta Release 及附件，保留 Git 标签。R2 清理失败时仍会运行这个 job。在 GitHub Actions 中可单独重跑它，每次都会重新读取当前 Release 列表。

## 发布入口

### 独立 CV runtime 流水线

在默认分支手动运行 [CV runtime release](../.github/workflows/cv-runtime-release.yml)，填写：

- `runtime_version`：新的 `x.y.z` 版本。各平台独立递增；旧的日期格式版本允许迁移到语义版本。
- `platforms`：`all`、`windows-x86_64` 或 `darwin-aarch64`。macOS Intel 暂不参与。

runtime 发布入口为 `scripts/shared/runtime-release.ts`.

流水线只发布启动时默认分支的固定提交，源码与发布工具均使用该 SHA，不接受外部 ref，也不恢复或保存依赖／Rust 缓存。依次运行完整 CV 源码测试、原生构建、从实际 ZIP 解压的冻结 runtime 协议/OCR 检查，以及 Rust 后端 ZIP 安装检查。冻结验证加载该提交生成的内部 code 包；code ZIP 不发布。任一所选平台失败，发布 job 不执行。

ZIP 发布到 `<R2_PREFIX>/runtime/mash-cv/runtime/<platform>/mash-cv-runtime-<platform>-v<version>.zip`。条件写入拒绝覆盖不同内容，上传后经 R2 API 下载并验证 SHA-256。全部平台验证完成后，原子推送 `cv-runtime/<platform>/<version>` tags，指向固定的构建源码提交。不会推进 App 更新通道。

最后自动创建 `codex/cv-runtime-release-<version>-<platforms>` 同步 PR，仅更新所选平台的 `versions.toml` 版本和 `runtime-manifest.json` 版本、CDN URL、SHA-256。合并此 PR 后再发布引用新 runtime 的 App。若默认分支所选平台的 runtime 元数据已被其他发布修改，同步会停止并要求手动处理，不覆盖新的清单。构建计划、通过验证的各平台 ZIP、验证报告与发布回执保留 30 天。

### 本地入口

先提交工作区改动，在 `CHANGELOG.md` 的“未发布”或目标版本标题下准备更新说明。以下为命令用法，版本参数均替换为目标递增版本。

App release 不再根据 runtime 源码文件变更或历史 tag 判断是否必须重发 runtime。它下载清单固定的原生 runtime，验证 SHA-256，并在 Windows 和 macOS 上运行内置识别代码的协议与 OCR 冒烟检查；任一检查失败，发布终止。这些检查覆盖启动和基础 OCR 链路，不代表所有识别功能都经过验证。

仅目录移动或打包脚本整理不要求重发 runtime。确实需要新的原生依赖、OCR 模型或启动器时，在对应平台先发布并应用新 runtime，再重新运行 App release。例如：

```text
scripts/macos/release-cv-runtime.sh --platform darwin-aarch64 <runtime-version>
./scripts/windows/release-cv-runtime.ps1 <runtime-version> -Platform windows-x86_64
```

runtime 发布脚本构建、上传、校验并更新目标平台版本和清单，创建提交与 tag；将这些提交和 tag 同步到远端后再发布引用它的 App。不要覆盖已发布的 runtime ZIP。

## 本地 App 发布

本地需开发依赖、Poetry、AWS CLI、R2 凭据和匹配的 updater 私钥。macOS 默认使用 AWS profile `mash`；Windows 使用默认凭据链。对象前缀默认 `mash`，通道分别为 `stable` 和 `windows-stable`。Windows Authenticode 与 updater 签名独立。

```text
scripts/macos/release.sh <app-version>
scripts/macos/release.sh <app-version> --dmg --push --publish
pnpm release:windows <app-version>
pnpm release:windows <app-version> -Installer -Push -Publish
```

不带发布开关时仅打印计划。需要升级 runtime 时，加 `--cv-runtime <version>` 或 `-CvRuntime <version>`。先提交工作区，并在 `CHANGELOG.md` 中准备用户可见的更新说明。完整验证应包含前端、Rust 与 Python 三套测试。

## 重试与恢复

优先使用 **Re-run failed jobs**，复用固定版本和已验证候选，不重新构建不同内容的同版本二进制。已存在的版本化对象只有哈希相同才允许复用；tag 不移动，通道拒绝降级，指针通过 ETag 条件写入保护。

通道、GitHub 和直接下载入口之间不是原子事务；中断后可能部分推进，重试完成剩余步骤。不要同时运行本地发布脚本和 CI。发布完成需确认版本、tag、签名、R2 内容和通道一致；本地测试不代表已通过真实 Windows 安装或设备验证。资源回滚见[资源流程](asset-bundle-update.md#回滚)。

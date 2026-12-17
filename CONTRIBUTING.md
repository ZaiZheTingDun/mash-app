# 参与贡献

欢迎修复 Bug、完善文档或提交新功能。较大的功能和架构调整请先开 Issue 讨论。

## 开发环境

- Node.js 22，pnpm 版本以 `package.json` 的 `packageManager` 为准。
- Rust stable。
- Windows：Visual Studio C++ Build Tools、Windows SDK、WebView2，详见 [Windows 开发](docs/windows.md)。
- macOS：Xcode Command Line Tools。
- 修改或测试图像识别组件时，需要 Python 3.11–3.14 和 Poetry；CI 使用 Python 3.12。

```bash
git clone https://github.com/ZaiZheTingDun/mash-app.git
cd mash-app
pnpm install --frozen-lockfile
pnpm tauri dev
```

`pnpm dev` 仅启动前端，地址为 `http://localhost:1420`，不提供 Tauri 命令。

运行设备功能前，在应用中安装清单要求的 CV 运行时和资源。开发模式优先读取 `sidecar/cv-code/` 中的 Python 源码，仍需要已安装的原生运行时和 OCR 模型；仅运行离线测试无需连接设备。

## 使用 Storybook 预览组件

运行 `pnpm storybook`，打开 [本地 Storybook](http://127.0.0.1:6006/)。预览使用应用的正式样式和 Radix 主题。示例独立运行，无需启动 Tauri 或连接设备，也不会修改应用设置。

- 在「设计基础」查看文字的实际字号、行高和字重，以及配色、间距、圆角和控件尺寸。顶部工具栏可切换浅色或深色、三种配色和 100%、110%、125%、150% 四档字号。用「字号」检查文字放大，用视口工具检查窗口变窄时的布局。
- 在「业务组件 → 字号设置」中，下拉框和工具栏的字号双向同步。可切换到「保存中」「读取失败」「保存失败」检查控件状态，尝试重试或重新选择。再打开「状态栏」，用 600px 视口和 150% 字号检查运行次数和更新进度是否清晰、按钮是否能独立点击。
- 在「公共组件」用 Controls 调整文案和禁用状态。选择「业务组件」中的指令卡可以编辑规则、切换卡色和打开纹章选择器。含交互检查的示例会在打开时执行 `play`，结果显示在 Interactions 面板。
- 用「公共组件」下的 PageHeader、SectionHeading 和 OptionCardRadioGroup 检查双语标题、开关和选项长文案。在「业务组件 → 队伍选择」搜索并切换示例队伍，在「基础设置」尝试切换配色、调整字号和重试读取主题。
- 「编队卡片」展示空队伍、从者与礼装、指定助战。预览使用缺图时的占位样式，队伍管理和编队编辑不会写入数据。
- 示例放在 [stories](stories/) 下，文件名以 `.stories.tsx` 结尾，直接引用实际组件。[Tauri 模拟层](.storybook/tauri.ts) 只处理已声明的命令，不访问本机账号配置或设备。

`pnpm build-storybook` 单独检查预览代码的类型，并将静态站点输出到 `storybook-static/`。需要通过 HTTP 打开静态站点。应用的 `pnpm build` 保持独立。

### 视觉回归

首次运行或升级 Playwright 后安装配套的 Chromium。已安装浏览器时只需运行第二条命令。

```bash
pnpm exec playwright install --only-shell chromium
pnpm test:visual
```

测试会构建静态 Storybook，在 `127.0.0.1:6092` 临时启动预览并在结束后关闭。所有示例都会检查渲染、已有的 `play` 交互和浏览器错误。[截图用例](.storybook/visual.spec.ts) 还会按指定的窗口宽度、字号、配色和明暗模式比对重点区域。可用 `pnpm test:visual -g basic-settings` 单独复查基础设置。

基准图按操作系统分开，当前提供 [macOS 基准](.storybook/snapshots/darwin/)。常规运行不会写入基准。遇到差异时，在 `.storybook/test-results/` 查看 `actual.png` 和 `diff.png` 后缀的图片，与原图对照。

- 确认改动符合预期后，用 `pnpm test:visual -g basic-settings--retry --update-snapshots=changed` 只更新选中的示例。检查图片差异，再按常规方式复测。
- 添加新用例或首次为其他平台建立基准时，用 `pnpm test:visual --update-snapshots=missing` 补齐缺图。先目视检查新图，再将认可的基准随代码提交。

## 代码约定

- Rust 管理业务状态、校验、默认值与持久化。React 通过 `invoke()` 读取状态和提交操作，本地 state 仅用于弹窗、输入草稿等临时交互。
- Rust 与 TypeScript 的 IPC 类型保持一致，JSON 字段使用 camelCase。
- 功能代码和测试放在所属模块附近，目录职责见[模块结构](docs/module-structure.md)。
- 修改自动化状态、页面路由或模板探针时，同步更新对应的[状态机文档](docs/README.md#自动化与识别)。
- 平台差异集中在 Rust 的 `src-tauri/src/platform/` 和 Python 的 `mash_cv/host/`，共享业务代码调用统一接口。

各层的详细约定见 [前端](src/AGENTS.md)、[Rust 后端](src-tauri/AGENTS.md)和 [Python sidecar](sidecar/cv-code/AGENTS.md)。

## 测试

根据改动运行对应检查：

| 改动范围 | 命令（从仓库根目录执行） |
| --- | --- |
| 前端 | `pnpm build` |
| Rust 后端 | `cargo test --manifest-path src-tauri/Cargo.toml` |
| 构建与发布脚本 | `pnpm test:scripts` |
| Python sidecar | 见下方命令 |

```bash
cd sidecar/cv-runtime
poetry install --no-root
poetry run pytest
```

`pnpm build` 依次运行 ESLint、TypeScript、Vitest 和 Vite 构建。开发时可用 `pnpm test` 或 `pnpm test:watch` 单独运行前端测试。Windows 上运行脚本测试还需要 PowerShell 7（`pwsh`）。

新行为和 Bug 修复应有回归测试。跨层协议或数据结构改动需运行前端、Rust 和 Python 三层测试。常规测试不需要 ADB 设备；纯文案、样式调整和已有测试覆盖的纯重命名可以不新增测试。只能通过设备验证的行为，请在 PR 中说明验证方式与限制；视觉调整无需连接实体设备。

## 构建

```bash
pnpm tauri build
```

Windows 本地未签名安装包使用：

```powershell
./scripts/windows/build-windows.ps1 -Unsigned
```

CV 业务代码随 App 打包，原生 runtime 独立发布，见 [mash-cv](sidecar/cv-code/README.md#build)。维护者发布流程见[发布指南](docs/distribution.md)。

## 提交 Pull Request

1. 围绕一个问题提交改动，说明原有问题和修改后的行为。
2. 运行相关检查，在 PR 中列出结果和未验证项；界面变更附截图。
3. 行为变化同步更新文档。不要提交凭据、个人配置或包含隐私的截图和日志。

安全漏洞请按[安全政策](SECURITY.md)私下报告。

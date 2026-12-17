# Mash 项目约定

Mash 是基于 Tauri、React 和 TypeScript 的桌面应用。前端使用 Vite 和 [package.json](package.json) 锁定的 pnpm 版本，Rust 后端通过 Python sidecar 执行图像识别。

## 实现范围与失败处理

- 实现需求或计划之外的内容前，说明拟增加的内容、原因和影响，等待用户确认。
- 不引入用户未要求的前置条件、阻断条件或限制。必要的校验必须有明确依据。
- 区分已确认不满足的条件和无法验证的条件。辅助检查失败、格式无法识别或临时错误不应直接阻断主流程，可采用警告、有限次重试或手动继续。
- 完成报告列出新增限制。没有新增限制时明确写明“无”。

## 代码审查

- 要求修复前，明确受支持的入口、触发条件、执行顺序和用户能观察到的影响。核实默认设置、模态框、权限和当前状态是否允许触发。
- 对测试构造的场景，核实用户能否通过受支持的入口满足相同的前置条件。
- 区分已复现、通过完整调用路径确认和未验证的问题。未验证的场景不列为必修项，不阻止合并。
- 新增锁、提前返回或禁用控件时，说明受影响的操作、需求或协议依据，以及重试或恢复路径。限制范围和持续时间保持最小。
- 后续复审仅检查已确认的问题及其修复直接引入的回归。

## 模块与职责

| 范围 | 约定与入口 |
| --- | --- |
| [前端](src/AGENTS.md) | `src/` 下的组件、页面、样式和交互。根目录的 `stories/` 和 `.storybook/` 也遵循 [Storybook 约定](src/AGENTS.md#storybook)。 |
| [Rust 后端](src-tauri/AGENTS.md) | `src-tauri/src/` 下的 Tauri 命令、数据持久化、设备通信和自动化执行器。 |
| [识别业务](sidecar/cv-code/AGENTS.md#架构) | `sidecar/cv-code/` 下的 Python 协议、识别逻辑和测试数据。 |
| [原生运行时](sidecar/cv-runtime/AGENTS.md) | `sidecar/cv-runtime/` 下的 Python 依赖、OCR 模型、启动器和打包工具。 |
| [应用资源](src-tauri/resources/README.md) | `src-tauri/resources/servers/{jp,cn,tw,shared}/` 存放各服务器及共享的识别配置或模板。 |
| [构建与发布](docs/distribution.md) | `scripts/{macos,windows,shared}/` 存放平台入口和共享脚本。 |

## 状态管理与 IPC

- Rust 是业务状态的唯一可信来源，负责业务校验、默认值、计算、状态变更、副作用和持久化。
- 前端通过 [src/tauri.ts](src/tauri.ts) 的 `invoke` 读取和修改业务状态，根据命令返回值、事件或重新读取的结果渲染界面。禁止用 HTTP 替代 Tauri IPC。
- React 负责条件渲染、格式化和布局。本地状态仅用于输入草稿、弹窗、动画、焦点等临时交互，不持久化，也不通过逐层传参维护第二套业务状态。
- 前后端 JSON 字段使用 camelCase。修改 IPC 数据结构时，同步更新 Rust serde 定义和 [TypeScript 接口](src/types/)，保持字段名、类型和可选性一致。

## 开发命令

以下命令在仓库根目录执行，完整环境配置见[贡献指南](CONTRIBUTING.md)。

| 用途 | 命令 |
| --- | --- |
| 安装前端依赖 | `pnpm install` |
| 启动 Tauri 开发环境 | `pnpm tauri dev` |
| 启动浏览器预览 | `pnpm dev` |
| 检查前端代码 | `pnpm lint` |
| 构建桌面应用 | `pnpm tauri build` |

## 测试

- 测试验证需求和用户可观察的行为。新增行为、命令、组件、serde 数据结构、CV 计算逻辑或边界情况时补充测试。
- 修改后运行受影响层的测试。新增 Tauri 命令、sidecar REPL 指令或 serde 字段等跨层改动，运行以下全部三套测试。
- 调整视觉效果时，除非用户明确要求，否则不使用实体设备验证。

| 层 | 在仓库根目录执行 |
| --- | --- |
| 前端 | `pnpm test` 或 `pnpm build`（ESLint、类型检查、Vitest 和 Vite 构建）。Story 另按[前端约定](src/AGENTS.md#storybook)验证。 |
| Rust | `cargo test --manifest-path src-tauri/Cargo.toml` |
| Python 业务代码和原生运行时 | `cd sidecar/cv-runtime && poetry run pytest` |

仅以下情况可以省略新增测试。

- 纯外观或文字改动，如 CSS、中文文案或注释调整。
- 必须依赖在线 ADB 设备、scrcpy 实时串流或 PyInstaller 打包产物才能测试。需在 PR 中说明。
- 仅重命名，且已有测试覆盖相应行为。

# Rust / Tauri 后端

## 应用入口与命令

- [main.rs](src/main.rs) 只调用 [lib.rs](src/lib.rs) 的 `run()`。在 `tauri::Builder` 上注册实际使用的插件。
- 在 [src/commands/](src/commands/) 对应的业务模块中用 `#[tauri::command]` 定义命令，在 `lib.rs` 的 `.invoke_handler(tauri::generate_handler![…])` 中注册。
- 命令负责接收参数、调用业务模块并返回 `Result<T, String>` 或带具体错误类型的 `Result`。以 I/O 为主的操作使用异步命令，避免阻塞主线程。
- 遵循[状态管理与 IPC 约定](../AGENTS.md#状态管理与-ipc)。跨 IPC 的数据类型按传输方向派生 `Serialize`、`Deserialize`，用 `#[serde(rename_all = "camelCase")]` 或字段级 `#[serde(rename = "...")]` 对齐命名。
- 前端多处调用同一命令时，优先封装带类型的 TypeScript 函数。

## 状态、平台与权限

- 通过 `tauri::AppHandle` 或 `tauri::State<T>` 访问共享状态。只读数据可用 `OnceLock`，避免可变全局状态。用户数据保存在 `app.path().app_data_dir()` 下。
- 将运行时系统检测、原生 API、可执行文件命名、进程标志、文件系统差异和原生菜单布局集中在 [src/platform/](src/platform/)。共享命令和执行器调用跨平台接口。
- `windows_subsystem` 属性保留在 `main.rs`，平台专用测试数据放在测试中，构建目标由构建和发布脚本选择。
- 在 [capabilities/](capabilities/) 中按需授予最小权限。向 WebView 开放文件系统或 Shell 时限定访问范围。生产构建在 [tauri.conf.json](tauri.conf.json) 中配置 CSP。

## 资源与构建

- 随应用发布的小型静态资源可用 `include_str!` 或 `include_bytes!`。大型数据集优先通过命令按需加载。
- [目录摘要](src/commands/catalog/)从已安装资源包的 `catalogs/` 读取，缺失或无效时报错。禁止内置兼容副本、扫描下载目录重建摘要或改用 `events/catalog.json`、`events/items.json`。离线测试快照放在 [tests/fixtures/catalogs/](tests/fixtures/catalogs/)。
- 列表、筛选、推荐资格、数值、归属、服务器可用性和时间信息以摘要为准。仅在需要摘要之外的字段时，按实体 ID 和服务器读取单个详情文件。国服数据缺失时禁止用日服详情替代。
- 缓存派生的展示数据，安装资源后使相关缓存失效。图片和 CV 模板使用已安装的资源路径。
- 构建桌面应用前，确认 [icons/](icons/) 包含 [tauri.conf.json](tauri.conf.json) 指定的图标。
- [build.rs](build.rs) 将 `sidecar/cv-code/mash_cv/` 复制到 `resources/mash-cv-code/mash_cv/`，排除 OCR 模型和 Python 缓存。开发环境读取源码，发布版只加载内置业务代码。[原生运行时](../sidecar/cv-runtime/AGENTS.md)单独安装。

## 设备自动化

- 执行器传入归一化的 `Point`。所有点击与滑动的坐标随机偏移由[触控层](src/touch/mod.rs)统一处理，偏移后的坐标须落在目标响应区域内。
- 修改自动化状态、画面路由、模板探测、画面变体或状态转换时，同步更新[状态机文档](../docs/state-machines/)，包括对应的[战斗流程](../docs/state-machines/battle-automation.md)或[强化流程](../docs/state-machines/enhancement-automation.md)。
- 在 `cv.json` 中用 `screen` 表示基础画面，用 `variant` 表示同一画面下的不同视图。每个画面至少定义 `variants.main`，允许元素为空。
- 用变体内的 `elements` 表示交互目标和状态探测。菜单展开、弹窗打开、控件可用等状态不单独定义为变体。

## 测试

大型模块使用同级测试文件，如 [runner/tests.rs](src/runner/tests.rs) 和 [screen/tests.rs](src/screen/tests.rs)。小型模块可在文件内使用 `#[cfg(test)] mod tests`。按[项目测试约定](../AGENTS.md#测试)运行相关测试。

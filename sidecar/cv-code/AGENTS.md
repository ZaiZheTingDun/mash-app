# Python 识别业务（mash-cv）

## 架构

以下模块路径相对于 [mash_cv/](mash_cv/)。Python 依赖和 OCR 模型由[原生运行时](../cv-runtime/AGENTS.md)管理，轻量业务分类器放在 [assets/](mash_cv/assets/)。

| 模块 | 职责 |
| --- | --- |
| [cv.py](mash_cv/cv.py) | 选择进程模式，创建并清理会话。包根目录只保留 `__init__.py`、`__main__.py` 和 `cv.py` 三个 Python 文件，命令行工具放在 `tools/`。 |
| [protocol/](mash_cv/protocol/) | 通过标准输入输出与 Rust 交换逐行 JSON，负责请求 ID、错误转换和重试握手。在 [dispatch.py](mash_cv/protocol/dispatch.py) 注册新命令。请求带 ID 时，响应原样返回该 ID。 |
| [commands/](mash_cv/commands/) | 解析字段、应用默认值、选择输入帧、调用识别函数并组装响应。 |
| 识别模块 | 图像分析和阈值按业务放入 `battle/`、`support/`、`team/`、`detection/`、`quests/` 或 `enhancement/`。共享图像操作放在 `core/`，数字识别、OCR 和串流分别放在 `digits/`、`ocr/` 和 `streaming/`。 |
| [CvSession](mash_cv/core/session.py) | 按会话管理配置、模板、缓存、识别模式、OCR、帧来源和诊断信息。禁止用模块级可变全局变量保存会话状态。 |

- 识别器只接收所需资源。识别模块不得导入 `commands/`、`protocol/`、`core.session` 或进程入口。
- 运行时系统检测和原生 API 集中在 [host/](mash_cv/host/)。CV、OCR 和串流代码按需导入 `host.io` 或 `host.process`，避免按平台分支或提前加载图像库。平台专用测试数据放在测试中。

## 模板与识别

- 从 [servers/](../../src-tauri/resources/servers/) 下的 `<服务器>/templates/` 和 `shared/templates/` 加载模板。调整模板路径时，同步检查 `cv.json` 和[战斗场景识别](mash_cv/battle/scene.py)等直接引用模板键的代码。
- [模板键](mash_cv/core/templates.py)取 PNG 文件相对于加载目录的路径，保留子目录，用 `/` 分隔并去掉扩展名。指定 `keyPrefix` 时在路径前加上该前缀。[Rust 加载配置](../../src-tauri/src/commands/runtime/resolution.rs)为共享模板添加 `shared/` 前缀，服务器专属模板不加前缀。
- 用模板宽高占来源截图宽高的比例记录尺寸。匹配前按当前帧宽高换算目标尺寸，使用 `cv2.INTER_AREA` 缩小模板。实现见[助战徽章识别](mash_cv/support/grand.py)。
- 助战列表 OCR 使用 Rust 的 `load_servant_metadata` 提供的本地化名称。国服从者和宝具优先使用 `catalogs/servants.json` 中非空的 `name_cn_server`，其次使用 `name_cn`。

## 测试

- 在 [tests/](tests/) 对应领域编写离线 pytest 用例，使用小写蛇形命名 `test_<feature>.py`，省略 `test_cv_` 前缀。跨模块流程、代码归档和结构检查分别放在 `integration/`、`packaging/` 和 `architecture/`。
- 新增模板或修改画面检测时，同步补充样本和识别测试。每个新模板探测都要将样本缩小到 1920×1080，验证识别结果，参见[助战测试](tests/support/test_details.py)。模板键的测试见[资源测试](tests/core/test_resources.py)。
- 在[会话测试](tests/core/test_session.py)中验证隔离与清理。新增或修改命令时，在[协议测试](tests/protocol/)中以子进程运行 `python -m mash_cv`，验证默认值、响应字段和错误处理。
- 新增识别领域时更新[依赖边界测试](tests/architecture/test_boundaries.py)的 `DOMAINS`。平台依赖由[平台边界测试](tests/architecture/test_host_boundary.py)检查。
- 通过 [paths.py](tests/paths.py) 获取路径，用 [conftest.py](tests/conftest.py) 共享夹具，用 [cv_helpers.py](tests/cv_helpers.py) 共享图像辅助函数。测试命令见[项目测试约定](../../AGENTS.md#测试)。

## 测试数据

- 测试数据统一放在 [tests/test_data/](tests/test_data/)，不依赖临时目录 `.screenshots/`。在 `screenshots/` 中按场景分组并复用截图，保留 `support/`、`stream/` 和 `tw/` 专用数据集。
- 图片文件名用小写蛇形命名，依次包含服务器、场景、状态或数值、可选分辨率，如 `cn_command_crit_100.jpg`。省略未知信息，保留原始字节和格式。
- 保持 `templates/` 下的相对路径不变。移动其他测试数据时，同步检查 pytest 用例、[cases.json](tests/test_data/cases.json)、[回放脚本](tests/replay.py)和 Windows 运行时冒烟测试。集成用例和回放路径均相对于 `tests/test_data/`。

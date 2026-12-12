# CV 重构验收记录

## P0 基线

- 提交 `1d43adcc6dd46dd675fa1d6f33ee4d66abbd5a5b`，macOS 27.2.1 arm64，CPython 3.13.15，RapidOCR 3.10.0，ONNX Runtime 1.24.4，OpenCV headless 4.13.0.92，pytest 9.0.3。模板和配置、OCR 模型、业务分类器的 Git 树依次为 `9d7264ec`、`eeab2b38`、`96d6ecd9`。
- 在 `sidecar/cv-runtime` 使用已安装锁定依赖的 Poetry 环境，执行 `MASH_CV_MODELS_DIR="$PWD/models" poetry run pytest -q -rs`。原始版本 1,206 通过、0 失败、7 跳过。缺少从者素材 4 项、伊织羁绊礼装 1 项，Windows runtime 2 项。
- Rust `screen/protocol.rs` 的 SidecarCommand 与 Python 分发均为 37 项，差集为空。清单见 `tests/protocol/test_contract.py` 中 23 个缺帧命令及 14 个配置、流控制和生命周期命令。子进程校验 3 项通过，覆盖默认值、可选 ID、模板异常、无效 JSON、未知命令和 quit 无回复。
- 同一环境执行下列对照。替换 `--source` 为旧版或解包版含 mash_cv 的目录即可复用同一批模板、样本和模型。标准输出为稳定的识别结果，标准错误记录输入尺寸、Worker 复用和耗时。

```sh
cd sidecar/cv-runtime
export MASH_CV_MODELS_DIR="$PWD/models"
poetry run python ../cv-code/tests/replay.py --source ../cv-code > /tmp/mash-before.json
poetry run python ../cv-code/tests/replay.py --source ../cv-code > /tmp/mash-after.json
cmp /tmp/mash-before.json /tmp/mash-after.json
```

两次回放结果逐字节一致。6 张图各回放 1280×720、1600×896、1600×900、1600×904、1920×1080、2560×1440，共 36 组。国服和台服各两张原图均为 1920×1080，日服战斗帧为 1600×904、选卡为 2560×1440。其余组合均为缩放对照。此矩阵缺少 720p、896 和 900 高度的原始帧，其他专项测试另计。两轮启动至 ping 为 103.92 / 103.99 ms，detect 中位数为 38.84 / 38.25 ms。每轮两次同区域 OCR 复用同一 Worker，首读 982 / 1026 ms，复读 582 / 687 ms。耗时仅作观察。

## P1 测试拆分

业务测试拆分前后各收集 1,201 项，移除文件路径后所有测试名和参数一致。首次全量发现夹具执行顺序和跨文件引用引起 18 项失败，修正后全量 1,210 通过、7 项跳过（较原始版本新增 4 项协议与生命周期测试）。战斗探测和关卡单独运行分别通过 15 和 22 项，两种顺序各通过 37 项。文档聚焦命令通过 50 项、跳过 4 项。

## P2 公共计算

新增 6 项像素与候选排序测试。核心计算、诊断和元素定位专项 65 项通过。全量 1,216 通过、7 项跳过。36 组回放与 P0 字节一致。

## P3 会话资源

用独立的 pytest 会话替代原全局状态清理，测试直接传入所需资源。首次迁移遗漏了部分测试对包导出的引用及 region_tool 对私有匹配函数的导入。更新调用处后全量 1,218 通过、7 项跳过。进一步明确模板函数签名并新增静态图片优先和解码错误测试，资源、诊断、流与触控专项 83 项通过。Rust `screen::` 29 项通过，P0 回放一致。

## P4 页面、关卡、强化与牵绊

全量 1221 通过、7 跳过，36 组回放与 P0 一致。专项 38 项通过，静态网格只读一次，模拟实时流在下一帧找到锚点时停止。整理公共几何与数字模块后再跑网格测试 2 项通过。

## P5 战斗

首轮全量 1,222 通过、7 跳过、1 失败。模型缺失用例只替换了 NP 槽读取处的分类器，预测模块仍能加载真实模型。补齐测试替身后，含该用例的序列专项 54 项和战斗等专项 139 项均通过，36 组回放与 P0 字节一致。新增重复帧、超时返回最新帧和静态图直读覆盖。

## P6.1 助战行与详情

行锚点、技能、戴冠布局、分数和滚动条专项共 89 项通过。

## P6.2 助战文本

姓名与宝具配对、排除项、等级、按行及全列表 OCR、协议诊断共 71 项通过。将候选打分、配对和不限定从者时的行生成分别移出流程函数。指纹仍读取入口 cv.py。

## P6.3 助战礼装

普通、满破及戴冠礼装专项 30 项通过，1 项因仓库未附带编号 1972 的礼装原图跳过。完成 P6 后 36 组回放与 P0 字节一致。

## P7 协议和集成

- 侧车 35 个常规命令、流启动握手和退出命令与 Rust 的 37 个名称逐项一致。运行文档中的入口命令，带 ID 的 ping 成功，quit 后没有多余输出。验证入口指纹实际取自 cv.py，训练工具能读取共享区域、模型和元数据，并导入运行时分类器。
- 本地临时 Rust 程序直接编译仓库的 screen/transport.rs，用标准输入管道替代 Tauri 的写入句柄并启动真实 Python 子进程。首个 ping 以零等待触发超时，第二个请求丢弃 ID 1 的迟到回复后收到 ID 2。模拟视频启动时的重试回调，取消和继续各一次，ID 3、4 一致，随后 ID 5 的 ping 和退出正常。未连接真机。另用 pytest 覆盖首次握手失败、触控错误、异常字段和 stdout/stderr 分离。
- Python 全量 1,225 通过，7 跳过。P5 的模型缺失用例已通过。5 项仓库缺图用例在临时目录关联本机已安装的从者和礼装素材后单独补跑全部通过。最后整理编队命令导入后，协议、流、编队、自有冠位礼装和战斗专项 224 项通过。Rust 1,266 通过、11 忽略，前端 82 个文件共 933 项通过。
- 源码回放输出和 macOS 打包回放输出分别与 P0 字节一致，未发现识别差异。动态路径、入口哈希按含义单测，计时单独写入 stderr。源码启动至 ping 为 107 ms，detect 中位数 38.12 ms，OCR 两次分别为 1,046 和 603 ms。两次请求仅启动一个 Worker，释放时记录 2 次识别。缓存、模板覆盖与会话隔离测试通过。
- 在 cv-runtime 运行 `poetry run python ../cv-code/build_code.py`。对照源文件检查候选 ZIP 全部 85 个条目，包括新包、2 个 ONNX 分类器、对应元数据和 screenshot-regions-v1.json。macOS arm64 使用已安装的 0.2.0 runtime 加载该候选目录，完成启动、模板加载、36 组回放、重复 OCR、释放和退出。启动 463 ms，detect 中位数 41.98 ms，单个 Worker 两次 OCR 分别为 1,296 和 664 ms。耗时仅作记录。
- **8.4 部分完成**。本机 macOS 无法运行 Windows 的两项冻结运行时测试。归档时已补查 Windows CI，实际覆盖及剩余缺口见文末。

### 回放代码目录复验

`tests/replay.py` 将 `--source` 解析为绝对路径，同时用作子进程工作目录和 `MASH_CV_CODE_DIR`。指定目录应包含 `mash_cv/__init__.py`，避免空目录意外加载其他代码包。使用原生 runtime 时，在 `sidecar/cv-runtime` 下将 `RUNTIME_EXE` 设为对应平台可执行文件的绝对路径，使用该版本的模型目录。

```sh
poetry run python ../cv-code/tests/replay.py --runtime "$RUNTIME_EXE" --source ../cv-code/dist/mash-cv-code
```

三个回归用例在修复前均失败，修复后均通过。macOS arm64 原生 runtime 分别在未设置和错误设置 `MASH_CV_CODE_DIR` 时加载指定的候选包，36 组输出均与从 `1d43adcc` 重新导出的基线和当前源码一致。指定空目录时，即使父进程指向有效代码包，回放也会报告缺失文件。

### 测试目录与素材迁移复验

以 `78c7c17d` 为整理前基线。46 个业务测试模块按领域归类后，原 1,250 个 pytest 用例全部保留，另增 1 项测试模块命名检查。素材迁移后 371 个参数化用例的 ID 发生变化，按新旧文件名、路径和区服参数逐项对应后，用例清单一致。

共移动或重命名 182 张图片。全部 234 张图片的 SHA-256 保持不变，模板相对路径未变。`tests/test_data/cases.json` 仅调整截图路径。回放结果以素材路径和分辨率为键，跨目录版本比较时需使用同一份 `tests/replay.py` 和素材目录，分别指定两个 `--source`。将旧结果的路径换成对应新路径后，36 组识别及启动、两次 OCR、释放共 40 项结果均一致。macOS arm64 原生 runtime 0.2.0 使用新路径的回放输出与源码逐字节一致。

两阶段最终各有 1,244 项通过、7 项跳过。素材迁移首次运行发现礼装强化自动设定截图的动态文件名仍保留旧前缀，修正后 1920 和 2560 宽度专项以及完整复跑均通过。分别使用本机已安装素材补跑 5 项均通过，剩余 2 项需要 Windows 冻结运行时。

### 归档复核（2026-12-12）

[PR #225](https://github.com/ZaiZheTingDun/mash-app/pull/225) 的提交 `e8d48e88` 通过了 [CV 工作流](https://github.com/ZaiZheTingDun/mash-app/actions/runs/49002138280)。[Windows 源码测试](https://github.com/ZaiZheTingDun/mash-app/actions/runs/49002138280/job/150721189969) 1,242 项通过、7 项跳过，[macOS 源码测试](https://github.com/ZaiZheTingDun/mash-app/actions/runs/49002138280/job/150721190088) 1,244 项通过、5 项跳过。两个源码任务均排除了单独运行的 Windows 冻结运行时测试。

- **业务代码包与 macOS**。重新构建候选 ZIP，逐项核对全部 89 个文件，包括两个 ONNX 分类器和共享区域配置。业务代码包的 SHA-256 为 `37c72b92fb38b7363eba863df3495da42f440100d675fc3a10d255932a00112f`，与 Windows CI 产物一致。macOS Apple Silicon 已安装的 0.2.0 运行时加载解包后的候选代码，国服、日服和台服共 40 项回放结果与源码逐字节一致。
- **Windows x64**。[打包与集成任务](https://github.com/ZaiZheTingDun/mash-app/actions/runs/49002138280/job/150724318867) 的两项冻结运行时测试均通过，分别加载源码和打包后的业务代码，覆盖启动、模板加载、空白图与日服截图 OCR、退出。Rust 安装并检查两个 ZIP 就绪状态的测试也通过了。
- **8.4 保留未勾选**。Windows CI 使用本次构建的 0.2.0 运行时，ZIP 的 SHA-256 以 `b16423f5` 开头，已发布包在 `src-tauri/resources/runtime-manifest.json` 中的值以 `28be9af2` 开头。冻结运行时测试没有调用 `detect`。仍需在 Windows x64 上使用清单指定的已发布运行时，按上方回放命令加载候选代码并核对截图识别结果。

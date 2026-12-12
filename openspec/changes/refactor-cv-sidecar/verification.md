# CV 重构验收记录

## P0 基线

- 提交 `1d43adcc6dd46dd675fa1d6f33ee4d66abbd5a5b`，macOS 27.2.1 arm64，CPython 3.13.15，RapidOCR 3.10.0，ONNX Runtime 1.24.4，OpenCV headless 4.13.0.92，pytest 9.0.3。模板和配置、OCR 模型、业务分类器的 Git 树依次为 `9d7264ec`、`eeab2b38`、`96d6ecd9`。
- 在 `sidecar/cv-runtime` 使用已安装锁定依赖的 Poetry 环境，执行 `MASH_CV_MODELS_DIR="$PWD/models" poetry run pytest -q -rs`。原始版本 1,206 通过、0 失败、7 跳过。缺少从者素材 4 项、伊织羁绊礼装 1 项，Windows runtime 2 项。
- Rust `screen/protocol.rs` 的 SidecarCommand 与 Python 分发均为 37 项，差集为空。清单见 `tests/test_protocol_contract.py` 中 23 个缺帧命令及 14 个配置、流控制和生命周期命令。子进程校验 3 项通过，覆盖默认值、可选 ID、模板异常、无效 JSON、未知命令和 quit 无回复。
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

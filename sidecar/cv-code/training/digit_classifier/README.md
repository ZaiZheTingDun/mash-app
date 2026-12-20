# Mash 数字识别模型训练

## 模型说明

**训练完整数字模型（CTC）只需标注「完整数字区域」。** 可以跳过单字标注、`digit-suggest` 和 `digit-train`。

| 模型 | 标注示例 | 训练命令 | 导出文件名（不含扩展名） |
| --- | --- | --- | --- |
| 完整数字（CNN-CTC） | `2,200,189` 标为 `2200189` | `sequence-ctc-train` | `digit-sequence-ctc-v1` |
| 单字分类器 | 每个字形标为 `0`–`9` 或 `invalid` | `digit-train` | `digit-classifier-v1` |

## 快速开始

### 1. 安装环境

准备 Python 3.11–3.14、Poetry、Node.js 22+ 和 pnpm。从仓库根目录进入训练目录，后续命令都在这里执行。

```bash
cd sidecar/cv-code/training/digit_classifier
poetry install
```

### 2. 准备截图

将完整战斗截图放到 `data/raw/battle/cn/`（国服）或 `data/raw/battle/jp/`（日服）。
保留原始分辨率，尽量覆盖不同队伍、数字和背景。开发版可在「设置 → 调试」开启「点击攻击前自动截图」。

### 3. 裁剪数字区域

运行 `poetry run digit-crop`，在 `data/previews/` 检查敌我 HP、NP、场次、敌人数和回合数的裁剪框。
新增截图或调整[裁剪配置](../../mash_cv/assets/digit_classifier/screenshot-regions-v1.json)后重新运行。原图不会被修改，相同样本 ID 的标签会保留。

### 4. 标注完整数字

运行 `pnpm --dir ../digit-labeler start`，打开[标注页面](http://127.0.0.1:8765)，切换到「完整数字区域（CTC）」。页面会自动用应用内置模型推荐数字。

- 候选正确时按 Enter 确认。有误或没有候选时，输入 1–12 位数字后按 Enter，保留前导零，省略逗号和百分号。
- 没有数字或裁剪不完整时按 X 标记无效。CTC 跳过无效和未标注的样本。

每次确认都会保存。标注完成后按 Ctrl+C 停止服务。重新裁剪或更换模型后需重启服务并刷新页面。详见[标注工具说明](../digit-labeler/README.md)。

### 5. 训练模型

```bash
RUN="runs/sequence-ctc-$(date +%Y%m%d-%H%M%S)"
poetry run sequence-ctc-train --output "$RUN"
```

脚本选取验证集整串准确率最高的权重，在 `$RUN` 下保存 `.pt` 检查点、`.onnx` 推理模型和 `.json` 元数据及评估结果。后续步骤在同一终端执行。

### 6. 验证模型

查看 `$RUN/digit-sequence-ctc-v1.json` 中的 `test`。同时检查整串准确率（`exactSequenceAccuracy`）、通过置信度门槛的比例（`coverage`）和各来源准确率（`bySourceAccuracy`）。

用同一张完整数字裁剪图对比新旧模型。把 `IMAGE` 换成实际路径，验证已有模型时将 `RUN` 设为直接包含 ONNX 和 JSON 的目录。

```bash
ASSETS=../../mash_cv/assets/digit_classifier
IMAGE=data/regions/battle/cn/1/ally_hp-0.png
poetry run sequence-ctc-predict --run "$ASSETS" "$IMAGE"
poetry run sequence-ctc-predict --run "$RUN" "$IMAGE"
```

核对读数（`value`）和是否通过门槛（`accepted`）。建议补测训练集外不同分辨率的截图，重点检查七位数 HP 的首位和 NP 是否跨过 100% 就绪线。

### 7. 替换应用内模型

确认新模型的准确率和拒识情况符合预期后，将同一次训练的两个文件一起复制到[应用资源目录](../../mash_cv/assets/digit_classifier/)。

```bash
cp "$RUN/digit-sequence-ctc-v1.onnx" "$RUN/digit-sequence-ctc-v1.json" "$ASSETS/"
```

这会更新工作树中的 CTC 模型。单字模型和已安装的应用不受影响。

## 数据集划分与训练策略

- **按原图划分**。CTC 沿用 `manifest.jsonl` 中已有的划分，其余原图按 `parentId` 自动分配到训练集、验证集和测试集，比例约为 80% / 10% / 10%。无需手动执行 `split`。
- **样本不足时**，请补标不同原图。三组都要有有效标注，同一张图的所有区域只会进入其中一组。
- **己方 HP 增强**。仅在训练时按原图高度、槽位和标签分组，降低高频样本的抽样权重，并以 50% 概率遮挡有效图像左侧的 4%–9%。训练参数见 [sequence_ctc.toml](configs/sequence_ctc.toml)。

## 单字模型训练（可选）

需要单字推荐时，在启动标注服务前运行 `poetry run digit-suggest`。在「单个数字区域」标完所有样本，覆盖 `0`–`9` 和 `invalid`。单字模型会学习 `invalid` 类别。

```bash
poetry run digit-manifest data/manifest.jsonl split
poetry run digit-train
```

## 目录结构

`data/` 和 `runs/` 仅保存在本地，Git 会忽略这两个目录。

| 用途 | 路径 |
| --- | --- |
| 原图与裁剪预览 | `data/raw/`、`data/previews/` |
| 完整数字裁剪图与标签 | `data/regions/`、`data/sequence-manifest.jsonl` |
| 单字裁剪图、标签与已有划分 | `data/crops/`、`data/manifest.jsonl` |
| 训练检查点、导出模型和评估结果 | `runs/` |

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

将完整战斗截图放到 `data/raw/battle/cn/`（国服）、`data/raw/battle/jp/`（日服）或 `data/raw/battle/tw/`（繁体字服）。
保留原始分辨率，尽量覆盖不同队伍、数字和背景。开发版可在「设置 → 调试」开启「点击攻击前自动截图」。

### 3. 裁剪数字区域

运行 `poetry run digit-crop`，在 `data/previews/` 检查敌我 HP、NP、场次、敌人数和回合数的裁剪框。
新增截图或调整[裁剪配置](../../mash_cv/assets/digit_classifier/screenshot-regions-v1.json)后重新运行。原图不会被修改，相同样本 ID 的标签会保留。

繁中服战斗 NP 的整串裁剪使用 `sequenceRegionsByServer.tw`，和运行时共用配置。1920×1080 下左、中、右槽的宽度分别为 63、63、65 像素。国服、日服沿用默认 `sequenceRegions`，三服的单字框都沿用 `regions`。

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

#### 三服统一模型

当前内置模型采用国服、日服、繁中服联合训练。准备好三服的真实标注后，可以使用同一训练方案。

```bash
RUN="runs/sequence-ctc-unified-$(date +%Y%m%d-%H%M%S)"
poetry run sequence-ctc-train --unified-seed 20260918 --output "$RUN"
```

- 每批 64 个真实区域，国服 32、日服 16、繁中服 16。每服独立打乱并循环采样，因此训练集需要同时包含三服。保留我方 HP 重采样和左侧遮挡，额外以 50% 概率对我方 HP 调整亮度、对比度、顶部背景或模糊程度。
- 训练到第 4,166 步导出终点权重。前 3,409 步使用配置中的学习率，最后 757 步降至原值的 20%。该模式使用固定批次和步数，取代配置中的 `batch_size`、`epochs`，不与额外合成或微调轮次混用。
- `--unified-seed` 控制模型初始化和训练抽样。原图划分仍按清单和配置中的 `split_seed` 决定。同一批数据比较不同训练种子时，应保持清单、顺序及划分一致。元数据中的 `updates` 和 `experiment` 记录步数与训练参数。省略该选项时仍按轮次训练。

#### 日服、繁体字服合成数据与真实截图微调（可选）

`--synthetic-per-epoch` 指定第一阶段每轮额外合成的样本数，`--finetune-epochs` 指定第二阶段只用真实样本训练的额外轮数。两个参数都默认为 0，可以独立使用。

```bash
RUN="runs/tw-ctc-$(date +%Y%m%d-%H%M%S)"
poetry run sequence-ctc-train --synthetic-per-epoch 90 --finetune-epochs 12 --output "$RUN"
```

- 第一阶段使用配置文件中的 `epochs` 和学习率。例如每轮有 486 个真实样本，增加 90 个合成样本后，合成占比为 15.6%。
- 微调从第一阶段最后一轮继续，沿用模型和优化器状态，将学习率降至原值的 20%。保留真实截图的原有增强。启用微调时只在微调轮次中按验证集整串准确率选权重，同分时取最早一轮。
- [生成器](digit_training/synthesis.py)只从训练集已标注的日服或繁体字服战斗区域取材，按原图高度换算位置。两服的字形、标签和数值范围独立采样，按各自的字距和文字位置拼接。它从同一数字的多个裁剪估计白色笔画和深色描边的透明度，清除原数字后整串共用一个背景，保留分隔符和区域文字。合成图在二值化前加入亮度、对比度变化和随机模糊、JPEG 压缩。
- 场次保留原总数，当前场次不超过总数。回合和敌人数按已观察到的同位数标签采样。敌我 HP 各自保留原首位，在同位数训练样本的最小值和最大值之间组合。NP 单独采样个位，以兼容旧截图中裁剪不全的字形，最大为 300。没有可用字形的数字不会凭空生成。
- 启用合成需要可用的日服或繁体字服训练区域。场次支持左右各一位，敌人数支持一位。回合支持日服一位、繁体字服一至两位。日服右侧敌人 HP 可能因单体首领布局而左移，个位区域的亮像素占比不在 10%–65% 时跳过该区域的拼接。未覆盖的布局仍用于原始数据训练。合成样本按种子、轮次和索引在内存生成，不写回标注清单。验证集和测试集始终使用真实截图。

元数据的 `sampleCounts` 只统计真实样本。`syntheticPerEpoch`、`finetuneEpochs` 和 `bestEpoch` 分别记录每轮新增数、微调轮数和最终选中轮次。`history` 记录每轮的阶段、累计更新次数和学习率。对照实验可将纯真实组的合成数量设为 0，按每轮批次数调整第一阶段轮数以对齐更新次数。连续截图建议按整场战斗预先划分，在 `manifest.jsonl` 中给同一场的原图赋予相同的 `split`。

### 6. 验证模型

查看 `$RUN/digit-sequence-ctc-v1.json` 中的 `test`。同时检查整串准确率（`exactSequenceAccuracy`）、通过置信度门槛的比例（`coverage`）和各来源准确率（`bySourceAccuracy`）。

训练评估、预测工具和运行时均先合并 CTC 连续重复字符，取各段内该数字的最高概率，再对各段等权求平均。空白分开的相同数字分别计分。空输出的置信度为 0。应用内置门槛保持为 0.65，战斗识别还会检查 NP 范围和场次格式。元数据的 `coverage` 只统计模型通过置信度门槛的比例。

正常裁剪使用灰度阈值 140。若最亮像素达到 140，则阈值取 140 与峰值的 60% 四舍五入后的较小值，以保留暗图笔画。整张低于 140 的区域仍为空白。联合训练时我方 HP 的明暗增强保留固定阈值，避免抵消主动施加的亮度变化。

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

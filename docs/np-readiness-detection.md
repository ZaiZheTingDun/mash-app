# 宝具就绪检测

Sidecar 提供宝具卡、底部条亮度及数字槽的原始测量，Rust 根据配置选择就绪规则。识别位于 [noble_phantasms.py](../sidecar/cv-code/mash_cv/battle/noble_phantasms.py)，采样位于 [attack/selection_runtime.rs](../src-tauri/src/runner/attack/selection_runtime.rs)，完整性与聚合规则位于 [attack/noble_phantasm.rs](../src-tauri/src/runner/attack/noble_phantasm.rs)。

## 识别方式与升级

在「设置 → 高级设置 → 宝具识别」中按账号选择。新账号或配置缺少 `noblePhantasmDetectionMode` 时，默认使用「宝具条识别（推荐）」。无需先打开设置即可开始战斗。

| 模式 | 采样时机 | 就绪条件 |
| --- | --- | --- |
| 宝具条识别（推荐） | Battle 页面、点击攻击前 | NP 达到 100%，没有可靠读数时检查该槽百位数字 |
| 指令卡识别 | Attack 页面、普通指令卡检查通过后 | 使用上方宝具卡的 `cardReady` |

已保存的 `card` 和 `gaugeBeforeAttack` 分别保留指令卡识别和攻击前读数。旧「宝具条识别（选卡时）」的 `gauge` 在加载时自动映射到 `gaugeBeforeAttack`，下次正常保存识别设置时写回。每个账号独立处理。

从者台词可能遮挡宝具条。设置页和战斗日志保留提醒，手动切换到推荐项并保存成功后会显示关闭字幕的设置示例。加载默认值或升级配置时不会自动弹窗。

## 采样与重试

普通战斗和戴冠战都按当前回合的出卡需求决定是否采样。无需宝具时直接跳过宝具识别。

- **宝具条识别**在点击攻击前采样至少 1 秒，每槽至少需要 3 个有效结果。严格多数达到 100% 才就绪，票数相同视为未就绪。结果缓存在 `BattleState.pre_attack_nps`，进入 Attack 后使用。首次读取普通卡时保留卡面入场探测。
- **指令卡识别**跳过攻击前 NP 采样和卡面入场探测。进入 Attack 后先检查五张普通卡的卡色和图标，再读取三个槽位的 `cardReady`。

任一槽位缺少足够的有效数字判定或所需的卡面状态时，等待 `ACTION_DELAY` 后按原方式重试，用户可取消。两种方式均不使用亮度补判。

从选卡画面中途启动时，若需要攻击前读数且没有缓存，Mash 会返回战斗画面采样，再点击攻击继续选卡，期间不重复施放技能。指令卡识别和无需宝具的回合直接继续选卡。

选卡卡住返回 Battle 时，按实际提交的三张卡决定是否复核宝具。含宝具时，宝具条模式在再次点击攻击前重新采样，指令卡模式在选卡画面稳定后重新读取宝具卡。复用原方案时只替换已不可用的宝具，不重复施放技能。即使配置了宝具，若首次已补为三张普通卡，重试全程跳过宝具识别。

## 亮度与数字信号

`npGlowScore` 仅用于调试，表示底部宝具条右端小区域的灰度均值，归一化至 `[0, 1]`。区域以 [digits/regions.py](../sidecar/cv-code/mash_cv/digits/regions.py) 的 `DEFAULT_NP_GAUGE_DIGIT_REGIONS` 为准，偏移见 [gauge.py](../sidecar/cv-code/mash_cv/battle/gauge.py) 的 `NP_GAUGE_GLOW_*` 常量。

选卡前默认用 CNN-CTC 读取完整百分比，接受置信度合格且范围为 0–300 的结果。模型没有可靠读数或无法运行时，使用固定百位检测。百位检测先检查白色数字主体的高度与位置，再按当前数字槽的像素高度缩放通用数字模板进行匹配，以排除宝具标签笔画、底线、百分号和字幕残片。

Beta 和开发版的「设置 → 应用 → 应用调试」中，「图像识别调试」可单独验证单数字模型，「完整数字识别调试」可单独验证 CNN-CTC。影子模式比较结果，不一致即停止。规则见[识别模式](battle-scene-detection.md#识别模式)。

## 响应字段

| 字段 | 用途 |
| --- | --- |
| `slot` / `cardRegion` | 槽位编号与宝具点击区域 |
| `ready` / `readySource` | 原始值可来自亮度，自动战斗由 Rust 按所选方式更新为 `gaugeDigits` 或 `card` 的判定 |
| `cardReady` | 指令卡识别的判据 |
| `npGlowScore` / `npGlowReady` / `npGlowRegion` | 端帽测量、阈值判断与区域 |
| `gaugeHundredsVisible` / `gaugeDigitCount` / `gaugeRegion` | 是否达到 100%、数字数量与区域 |
| `edgeFrac` / `stdBgr` / `edgeThreshold` | 上方宝具卡的纹理诊断，不作为宝具条模式的备用规则 |

## 调试与回归

调试页仍可查看单张截图的亮度。`debug_read_noble_phantasm_gauges_live` 对实时亮度采样一秒，按槽位取中位数，达到 `0.5` 时标记为亮。此标记不影响自动出卡。

```bash
cd sidecar/cv-runtime
poetry run pytest ../cv-code/tests/battle/test_noble_phantasms.py ../cv-code/tests/battle/test_digit_policy.py
cd ../..
cargo test --manifest-path src-tauri/Cargo.toml np_recognition
```

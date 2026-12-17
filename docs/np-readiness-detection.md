# 宝具就绪检测

Sidecar 提供宝具卡、底部条亮度及数字槽的原始测量，Rust 根据配置选择就绪规则。识别位于 [noble_phantasms.py](../sidecar/cv-code/mash_cv/battle/noble_phantasms.py)，采样位于 [attack/selection_runtime.rs](../src-tauri/src/runner/attack/selection_runtime.rs)，完整性与聚合规则位于 [attack/noble_phantasm.rs](../src-tauri/src/runner/attack/noble_phantasm.rs)。

## 三种模式

| 模式 | 采样时机 | 就绪条件 |
| --- | --- | --- |
| `Card`：宝具指令卡 | Attack 页面 | 使用上方宝具卡的 `cardReady` |
| `Gauge`：选卡时宝具条 | Attack 页面 | 端帽亮度 `npGlowScore ≥ 0.5` |
| `GaugeBeforeAttack`：选卡前宝具条 | Battle 页面、点击攻击前 | CNN-CTC 读数达到 100%，没有可靠读数时检查百位数字槽 |

攻击前结果缓存在 `BattleState.pre_attack_nps`，进入 Attack 后复用。当前出卡配置无宝具时跳过采样；从者台词可能遮挡攻击前读数，运行时会提示关闭台词。

## 采样与重试

两种宝具条模式均采样至少 1 秒、取得至少 3 次结果，并按槽位聚合：

- 选卡时：有效端帽亮度的中位数达到 `0.5` 即就绪。
- 选卡前：有效读数中，严格多数达到 100% 才就绪。票数相同视为未就绪。

完整读取要求三个槽位都有对应测量；端帽分数或百位可见性缺失属于未知，不当作未就绪。结果不完整时等待 `ACTION_DELAY` 后重试，用户取消可退出。

Attack 页面先确认手牌可操作，再读取卡色和归属。五个槽位均有效、同一手牌稳定时，卡色或归属仍然缺失可按未知处理。宝具卡模式以三个槽位各自的 `cardReady` 为准。

正常选卡与重进使用相同的采样逻辑。完整结果立即采用。缺少读数时至少尝试三次且至少观察三秒，宝具条每个采样窗口算一次。仍不完整时只使用最后一次结果中可确认的槽位，缺失、重复或越界的槽位都不参与就绪判断。不跨窗口拼凑，也不让未知槽位命中要求未就绪的条件。剩余位置按原有普通卡策略补足。失败的采样不投票，影子模式明确不一致仍中止调试。

## 亮度与数字信号

`npGlowScore` 是底部宝具条右端小区域的灰度均值，归一化至 `[0, 1]`。区域以 [digits/regions.py](../sidecar/cv-code/mash_cv/digits/regions.py) 的 `DEFAULT_NP_GAUGE_DIGIT_REGIONS` 为准，偏移见 [gauge.py](../sidecar/cv-code/mash_cv/battle/gauge.py) 的 `NP_GAUGE_GLOW_*` 常量。

选卡前默认用 CNN-CTC 读取完整百分比，接受置信度合格且范围为 0–300 的结果。模型没有可靠读数或无法运行时，使用固定百位检测。百位检测先检查白色数字主体的高度与位置，再按当前数字槽的像素高度缩放通用数字模板进行匹配，以排除宝具标签笔画、底线、百分号和字幕残片。

Beta 和开发版的「设置 → 应用 → 应用调试」中，「图像识别调试」可单独验证单数字模型，「完整数字识别调试」可单独验证 CNN-CTC。影子模式比较结果，不一致即停止。规则见[识别模式](battle-scene-detection.md#识别模式)。

## 响应字段

| 字段 | 用途 |
| --- | --- |
| `slot` / `cardRegion` | 槽位编号与宝具点击区域 |
| `ready` / `readySource` | 当前读数的就绪状态与来源，Rust 按模式和聚合结果更新 |
| `cardReady` | 宝具卡模式的判据 |
| `npGlowScore` / `npGlowReady` / `npGlowRegion` | 端帽测量、阈值判断与区域 |
| `gaugeHundredsVisible` / `gaugeDigitCount` / `gaugeRegion` | 是否达到 100%、数字数量与区域 |
| `edgeFrac` / `stdBgr` / `edgeThreshold` | 上方宝具卡的纹理诊断，不作为宝具条模式的备用规则 |

各模式的未知读数不使用其他模式替代。若中途接管选卡且本来就没有点击攻击前的采样记录，沿用既有的单次宝具卡识别，并在日志中提示。

## 调试与回归

`debug_read_noble_phantasm_gauges_live` 对实时亮度采样一秒，无需落盘截图。测试覆盖未满 / 已满、超过 100%、变暗、标签和字幕遮挡、百位误匹配，以及 Rust 聚合与模式选择。

```bash
cd sidecar/cv-code
poetry -P ../cv-runtime run pytest tests/battle/test_noble_phantasms.py -k NoblePhantasms
cd ../..
cargo test --manifest-path src-tauri/Cargo.toml np_gauge
```

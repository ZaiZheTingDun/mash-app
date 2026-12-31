# 战斗场景检测

`read_battle_scene` 读取 HUD 的 `m/n`，用于选择场次配置并避免重复执行技能。识别入口为 [scene.py](../sidecar/cv-code/mash_cv/battle/scene.py) 的 `_read_battle_scene`，Rust 状态转换位于 [runner/state.rs](../src-tauri/src/runner/state.rs)。

## 模板识别

`BATTLE_SCENE_REGION` 使用归一化区域 `(0.587, 0, 0.160, 0.062)`。按当前区服加载 `battle/text_battle_label` 和 `digit/digit_0`–`digit_9`，并按实际帧尺寸缩放；旧的平铺 key 仍兼容。

繁体字服的 [0–9 数字模板](../src-tauri/resources/servers/tw/templates/digit/)来自同一场战斗的 `TURN` 栏。第 1–9 回合各取对应数字，第 10 回合只取个位的 `0`。从 1920×1080 原帧裁剪后，按 2560 像素参考宽度等比例换算模板尺寸。运行时仍从 `BATTLE` 栏读取场次。

1. 在区域内匹配标签，分数至少 `0.7`，取标签右侧作为数字 strip。
2. 对 0–9 匹配数字模板，保留分数至少 `0.8` 的候选。
3. 标准 `1920×1080` 画面使用国服、日服共用的固定斜杠区 `[1350, 1371)`。标签位置或帧尺寸有变化时，按标签左缘和帧宽定位。跳过与斜杠区重叠的匹配，在两侧分别执行横向 NMS。两侧都能在斜杠附近读到数字，并通过后续校验时，采用分区结果。
4. 分区无有效结果时，在完整数字区重新去除重叠候选，并按 x 排序，以最大间隙为分隔。间隙须至少为平均字宽的 `0.5` 倍。接近最大间隙的候选按两侧数字中的较低得分择优，容差为 1080p 下的 1 像素，并随帧宽缩放。
5. 从两侧外缘清理孤立数字，间隔门槛为平均字宽的 `0.6` 倍。若左侧多位读数导致场次越界，尝试去除前导误匹配。
6. 解析并确认 `1 ≤ scene ≤ total`，否则返回未识别。

成功返回 `{"scene": 2, "total": 3}`；普通未匹配返回两项 `null`。Rust 只接受完整数对，不用半个结果推进。

`Battle.variants.main.elements.battle_scene_anchor` 只暴露调试探针，完整数字解析仍走专用命令。

## 识别模式

Beta 和开发版的「设置 → 应用 → 应用调试」提供「图像识别调试」和「完整数字识别调试」，分别控制单数字 ONNX 模型和 CNN-CTC。两项可独立配置。

| 模式 | 行为 |
| --- | --- |
| 关闭 | 使用当前基线 |
| 打开 | 使用模型结果，保留置信度与合法范围校验 |
| 影子模式 | 保留基线结果并比较模型；任何不一致，包括仅一方识别成功，都会报错并停止 |

单数字模型利用标签右侧区域识别数字并分割。CNN-CTC 在当前基线上读取完整数字区域，仍经过标签探针入口，避免非战斗区域误读。启用或影子模式要求启动时成功加载模型，不静默降级。选择与数值解释见 [battle/digit_policy.py](../sidecar/cv-code/mash_cv/battle/digit_policy.py)。

## 场次与回合

`tick_scene_state` 将 HUD 读数映射为配置下标：

| 观察 | 状态变化 |
| --- | --- |
| 首次成功读到 `m` | 对齐至 `m - 1`，支持中途启动 |
| 后续读数变化 | 下标仅增加 1，不按任意读数跳跃 |
| 重复读到相同 `m` | 不重复执行已完成配置 |
| 普通读取失败 | 保留下标和上次成功读数 |
| 普通模式有场次配置，首次读数未确认 | 重读约 3 秒，仍未识别时停止并尝试保存失败诊断 |

“未识别”不会自行推进下一场。普通模式的回合计数独立于场次：攻击结束后短暂等待可靠 HUD，确认仍为同一场再推进回合；等待耗尽时使用既有回合推进路径，进入新场则重置。完整执行关系见[战斗状态机](state-machines/battle-automation.md)。

## 诊断与校准

请求带 `debug: true` 时返回锚点分数、搜索区域、数字候选、保留结果、分割位置和 `failReason`；模型分支另附模型诊断。

| 原因 | 含义 |
| --- | --- |
| `empty_region` / `region_smaller_than_label` | 区域尺寸无效 |
| `anchor_below_threshold` | 标签不匹配或被遮挡 |
| `strip_too_narrow` | 标签右侧区域不足 |
| `no_digit_candidates` / `fewer_than_two_digits` | 数字模板未匹配或过滤后不足 |
| `no_separator_gap` | 无法找到分隔两数的间隙 |
| `cohesion_trim_emptied_side` / `parse_error` / `invalid_scene_range` | 清理、解析或范围校验失败 |
| `anchor_unavailable` | 单数字模型没有可用的锚定区域 |

以上为普通未识别。模板缺失 / 损坏是独立的[模板加载错误](state-machines/README.md#画面与模板)，不返回普通空读数；影子模式不一致也直接报错。

模板按区服校准。数字存在却无法识别时，保存原始帧，用 `debug_read_battle_scene` 检查候选位置和得分，重新裁剪对应区服模板并加回归。不要靠降低阈值掩盖字体差异。仅修改模板无需重建 CV runtime，但发布时需更新应用资源。

## 回归测试

模板识别覆盖 JP、CN、TW，以及标签缺失、遮挡、孤立数字和非法场次。模型与切换策略由数字和序列识别测试覆盖。

[繁体字服回归测试](../sidecar/cv-code/tests/integration/test_tw_battle_screens.py)使用真实截图验证 `1/2`、`2/2`、`1/3` 和 `2/3`，另将 `TURN` 栏的 4–10 放入场次栏，模拟 `1/n` 和 `n/n`。三场关卡和模拟用例都覆盖 1280、1600、1920 和 2560 四种帧宽。

```bash
cd sidecar/cv-code
poetry -P ../cv-runtime run pytest tests/battle/test_scene.py::TestReadBattleScene tests/integration/test_tw_battle_screens.py tests/battle/test_digit_policy.py tests/digits/test_classifier.py tests/digits/test_sequence_classifier.py
cd ../..
cargo test --manifest-path src-tauri/Cargo.toml tick_scene_state
```

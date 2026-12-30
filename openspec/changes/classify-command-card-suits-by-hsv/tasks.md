# Tasks

工作区已有 HSV 实现和离线回归样本。以下清单用于在应用变更时核对已有实现并补齐边界测试。

## 1. 核对逐槽投票和返回值

- [x] 1.1 核对 `battle/cards.py` 中的 HSV 区间及取样框，运行 `test_suit_score_counts_both_ends_of_red_and_only_valid_votes`，确认两端红色合计 40 票、得分为 40/70，金色、近白和暗色不计票。
- [x] 1.2 核对 `core/templates.py` 和引用处已移除卡色签名缓存及二次读取，运行无法行动标记和助战图标测试，确认其他模板照常匹配。
- [x] 1.3 在 `tests/battle/test_cards.py` 补测最高票未过半和同票情形，验证蓝、红、绿各 3、4、3 票时返回红卡及 0.4，并列最高时按蓝、红、绿顺序取值。
- [x] 1.4 补测连续两帧中仅第二槽从绿卡变为无有效票的情况，确认该槽省略三个卡色字段，仍返回五条记录且其他四槽结果不变。

## 2. 验收真实牌面和调用方兼容性

- [x] 2.1 运行 `test_command_card_suits_across_servants_and_overlays`，确认 `jp_command_olga_quick_720.png` 返回 `aqabb`，并核对三服 16 张既有截图原图及 720p 下全部 80 张卡的预期颜色。
- [x] 2.2 对照 1600×896、1600×904、1920×1080 缩放结果，确认五槽顺序与原图相同。将奥尔加玛丽误判帧按调试页质量 85 编码为 JPEG 后回读，确认第二槽仍为 `q`。
- [x] 2.3 在 `sidecar/cv-runtime` 运行 `poetry run pytest`，检查卡色、出卡时机、归属、暴击和纹章测试。记录环境导致的跳过项，区分已验证的用例和未运行的用例。

## 验证记录

- macOS Apple Silicon 上执行 `poetry run pytest -q -rs`，1712 项通过，6 项跳过，无失败。
- 工作区缺少默认从者头像目录。使用本机已安装的从者资源补跑 `test_cards.py`、`test_card_presentation.py` 和 `test_command_codes.py`，93 项全部通过，包含上面跳过的 4 项归属和暴击测试。
- 余下 2 项 `test_windows_runtime.py` 需要本地构建的 Windows CV Runtime，本次未运行。

# Proposal

## Why

日服 720p 选卡画面中，U－奥尔加玛丽的金色衣领和红色装饰随卡面浮动进入取样区，导致同一张 Quick 在 100 帧实测串流中有 15 帧被识别为 Buster。自动战斗和调试页都依赖这个结果判断指令卡是否符合指定颜色。

## What Changes

- 保留各槽位的取样区域，按 HSV 色相分别统计蓝、红、绿像素，过滤浅色文字、暗色描边和金色装饰。
- 将 `iconScore` 的含义从颜色余弦相似度改为获胜卡色的有效票数占比。没有有效票时保留槽位及其他识别结果，省略卡色相关字段。
- 将误判帧加入离线回归测试，并用国服、日服、繁体字服现有截图核对五张卡的顺序和颜色。

## Capabilities

### New Capabilities

- `command-card-suit-recognition` 规定普通指令卡的逐槽颜色判定、得分含义及无有效颜色时的返回行为。

### Modified Capabilities

## Impact

- 涉及 Python sidecar 的 `battle/cards.py`、`core/templates.py` 和识别测试。移除卡色对图标模板平均颜色及其缓存的依赖。
- `find_command_cards` 的字段、类型及槽位坐标保持兼容。Rust 沿用现有出卡规则，调试页沿用现有分数字段。无需新增依赖、账号配置或资源下载。

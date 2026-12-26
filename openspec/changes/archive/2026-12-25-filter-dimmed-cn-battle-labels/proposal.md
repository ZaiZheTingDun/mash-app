# Proposal

## Why

国服结算转场中，变暗的「战斗场次」仍可能匹配战斗模板。一旦 Mash 将背景识别成 `Battle`，后续未识别的奖励画面就失去结算跳过条件，可能一直停到识别超时。

## What Changes

- 国服战斗画面识别在模板命中后复核「战斗场次」字形的亮度。确认文字已明显变暗时，排除该帧的 `Battle` 候选，继续识别其他画面。
- 保留已识别的升级、结算、指令卡等页面。没有其他候选时返回 `Unknown`，由现有流程按上一已知画面决定是否尝试跳过。
- 用真实战斗、指令卡和结算截图做多分辨率回归，包含结算特征暂时不可见的情形。亮度无法可靠计算时沿用原模板判定。

## Capabilities

### New Capabilities

- `battle-screen-recognition` 定义战斗画面与遮罩下战斗背景的区分规则，以及对其他候选和未识别画面的处理。

### Modified Capabilities

无。牵绊等级读取、自动停止和轮次计数沿用现有规格。

## Impact

- 涉及国服 `src-tauri/resources/servers/cn/cv.json`、Python 的 `mash_cv/detection/screen.py`、离线识别测试及战斗状态机文档。复用现有模板和 OpenCV。
- 日服、繁体字服沿用原判定。无需调整用户设置、Rust 点击逻辑、IPC 或原生运行时。

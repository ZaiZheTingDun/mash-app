# Proposal

## Why

玩家可以在 Mash 编队配置中留空，只指定需要战前核对的项目。正式规格目前只在自有冠位礼装章节描述留空行为，需要将同一约定明确为整个战前编队校验的规则。

## What Changes

- 记录战前编队校验的现有规则。配置留空的从者、普通礼装、冠位礼装和御主礼装均跳过，游戏画面中的实际装备或识别结果无须满足空位条件。
- 记录混合配置的行为。队伍同时有留空项和已配置项时，已配置项仍按照各自的规则校验。

## Capabilities

### New Capabilities

- `prebattle-formation-verification` 规定战前编队校验如何处理已经指定和留空的配置项。

### Modified Capabilities

## Impact

- 同步正式 OpenSpec 规格，覆盖已经在战斗运行器中实现并测试的行为。

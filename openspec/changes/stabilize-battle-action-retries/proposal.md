# Proposal

## Why

低性能 Windows 设备上曾出现御主技能面板已展开、二技能却被报告无响应的情况。迟到与漏点在前几秒可能呈现相同画面，技能、选卡和资源确认各自需要不同的证据才能安全继续。

## What Changes

将[评估过的 16 项操作](design.md)全部纳入[分阶段实施与验收清单](tasks.md)。每阶段同时交付相应的识别素材、执行行为和回放验证。

| 阶段 | 操作编号 | 预期结果 |
| --- | --- | --- |
| 1. 通用反馈 | 1–16 共用 | 短暂无反馈时可以恢复，已完成的步骤不再重复，补点只作用于允许恢复的当前步骤 |
| 2. 从者技能与弹框 | 3–7 | 接入冷却变化辅助判断，识别确认过渡、友方目标和二次选择，避免漏掉短动画后误停 |
| 3. 御主与换人 | 1–2、8–9 | 区分开关和技能图标，保留原面板单次补点，避免反选及重复提交 |
| 4. 攻击与选卡 | 10–12 | 等待发牌就绪，逐张核对普通卡和宝具，处理撤销、返回和重进，按实际出手推进回合 |
| 5. AP 恢复 | 13–14 | 区分列表与确认框，核对道具、数量和限额，消费结果只记一次 |
| 6. 选敌与令咒 | 15–16 | 在同一波核对选敌，识别两类令咒菜单与确认流程，防止重入时重复消费 |

## Capabilities

### New Capabilities

- [`battle-action-feedback`](specs/battle-action-feedback/spec.md) 定义共用的等待、恢复、取消、重入与诊断行为。
- [`battle-skill-execution`](specs/battle-skill-execution/spec.md) 覆盖从者、御主技能、冷却反馈、弹框和换人。
- [`battle-card-execution`](specs/battle-card-execution/spec.md) 覆盖攻击入口、倍速、发牌、逐张选择及提交恢复。
- [`battle-enemy-targeting`](specs/battle-enemy-targeting/spec.md) 核对当前敌方目标与同波次补选条件。
- [`battle-command-spells`](specs/battle-command-spells/spec.md) 核对令咒行动、决定、目标及执行结果。

### Modified Capabilities

- [`ap-recovery`](specs/ap-recovery/spec.md) 保留翻页与候选顺序，增加道具选择、消费确认和用量核实的要求。

## Impact

计划涉及 Rust 战斗执行、运行统计、Python 画面识别、三服识别资源和测试样本。沿用现有出卡策略、宝具检测模式、账号隔离、启动时的道具选择及限额、圣晶石授权和 AP 确认等待设置。Mash「技能使用确认」保持默认关闭，队伍显式设置仍优先于账号设置。

不同动作共享观察规则，各自规定补点条件。AP 决定、令咒决定及令咒目标不自动重发。新增素材按覆盖缺口分期补齐，不要求用户在运行自动化前提供截图。

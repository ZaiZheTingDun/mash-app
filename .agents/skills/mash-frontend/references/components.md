# 组件使用指南

先按操作语义选择[公共组件](../../../../src/components/common/)，再参考 [Story 示例](../../../../stories/)确认交互方式。页面结构和反馈位置见[页面布局](page-patterns.md)。

## 选择与输入

| 使用场景 | 推荐组件 | 使用规范 |
| --- | --- | --- |
| 单选下拉框 | [MashSelect](../../../../src/components/common/MashSelect.tsx) | 用 `label` 指定触发按钮的无障碍名称，用 `MashSelect.Item` 分离选项值与显示文本。 |
| 操作菜单 | Radix `DropdownMenu` | 用于重命名、删除等即时操作。 |
| 单选卡片 | [OptionCardRadioGroup](../../../../src/components/common/OptionCardRadioGroup.tsx) | 由组件统一处理卡片和单选按钮的点击。富文本标题提供 `ariaLabel`。`onSelect` 仅初始化关联状态，通过 `onValueChange` 提交选择。 |
| 开关 | [DiamondSwitch](../../../../src/components/common/DiamondSwitch.tsx) | 提供与设置项一致的无障碍名称，传入 `checked` 和 `onCheckedChange`。 |

## 操作按钮

| 使用场景 | 推荐组件 | 使用规范 |
| --- | --- | --- |
| 添加条目 | [AddRowTrigger](../../../../src/components/common/AddRowTrigger.tsx) | 用子元素提供操作文案，按需通过 `iconSize` 调整图标大小。 |
| 设置行操作 | [SettingsResourceAction](../../../../src/features/settings/SettingsResourceRow.tsx) | 用于设置行内的紧凑操作，例如重试或下载。 |
| 任务启停 | [TaskActionButton](../../../../src/components/common/TaskActionButton.tsx) | `running` 控制外观和默认文案，调用方通过 `onClick` 指定启动或停止操作。 |
| 任务辅助操作 | [TaskSecondaryActionButton](../../../../src/components/common/TaskSecondaryActionButton.tsx) | `label` 提供主文案和无障碍名称，`eyebrow` 提供辅助文字。 |
| 本轮结束后停止 | [StopAfterRoundButton](../../../../src/components/common/StopAfterRoundButton.tsx) | 用 `selected` 表示已请求停止。选中后组件会禁用重复操作。 |
| 其他操作 | Radix `Button`、`IconButton` | 保留表单提交、对话框和焦点行为。纯图标按钮提供无障碍名称。 |

## 复用与扩展

只涉及特定功能的数据或行为时，在对应功能目录内组合现有组件。多个调用方需要相同交互时，再考虑扩展公共组件，保留现有调用方依赖的默认行为。

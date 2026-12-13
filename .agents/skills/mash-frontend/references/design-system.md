# 设计系统

标准控件优先使用 Radix Themes 的属性和尺度。自定义样式从[样式入口](../../../../src/styles/index.css)引入，按用途选用 Mash 设计变量。

## 颜色（Color）

| 用途 | 变量 | 使用规范 |
| --- | --- | --- |
| [页面与容器](../../../../src/styles/tokens/colors.css) | `--mash-color-background-*`、`--mash-color-surface-*` | 页面底色和控件表面分别使用对应变量。 |
| 文字与边框 | `--mash-color-text-*`、`--mash-color-border-*` | 按信息层级、边界强度和交互状态选择。 |
| 主题强调 | `--mash-color-accent-*` | 用于跟随主题配色的强调元素。 |
| 交互状态 | `--mash-color-state-*` | 选中标记用 `--mash-color-state-selected`，选中背景用 `--mash-color-surface-selected`。 |
| 通用反馈 | `--mash-color-status-*` | 表达成功、警告、错误或一般信息。 |
| [业务状态](../../../../src/styles/tokens/status.css) | `--mash-color-task-*`、`--mash-color-message-*`、`--mash-device-*` | 任务操作、诊断消息和设备连接各用对应变量。 |
| [指令卡](../../../../src/styles/tokens/cards.css) | `--mash-color-card-*` | 按卡种选择，保持游戏含义独立于主题配色。 |

## 字体与排版（Typography）

- [字体栈](../../../../src/styles/tokens/fonts.css)按用途区分。控件用 `--mash-font-ui`，装饰文字用 `--mash-font-decorative`，计数器用 `--mash-font-numeric` 配合 `tabular-nums`，日志和调试输出分别用 `--mash-font-log` 和 `--mash-font-debug`。
- [文本样式](../../../../src/styles/tokens/typography.css)优先按角色选择。例如正文用 `--mash-text-body-size` 和 `--mash-text-body-line`，强调时用 `--mash-text-body-strong-weight`。特殊字号再选 `--mash-font-size-*`。
- 文档根节点的 `--mash-font-scale` 同时作用于页面和 Portal。[Radix 文本尺寸](../../../../src/styles/typography.css)、Mash 字号和固定行高 `--mash-line-*` 已包含缩放。自定义像素字号或流式字号表达式只缩放一次。无单位行高 `--mash-leading-*`、图标尺寸和 Radix `--scaling` 保持独立。

## 间距（Spacing）

自定义布局的间隙和内边距使用[间距变量](../../../../src/styles/tokens/spacing.css) `--mash-space-*`。数字后缀表示 CSS 像素，例如 `--mash-space-12`。保留插图定位和视觉对齐所需的局部偏移。

## 圆角（Radius）

自定义控件使用[圆角变量](../../../../src/styles/tokens/radius.css) `--mash-radius-*`。数字后缀表示 CSS 像素，胶囊形和圆形使用 `--mash-radius-full`。

## 尺寸（Sizing）

[共享尺寸](../../../../src/styles/tokens/sizing.css)按控件定义。下拉框、开关和任务按钮分别使用 `--mash-size-select-*`、`--mash-size-switch-*` 和 `--mash-size-task-*`。控件与所在布局列共用尺寸时同步调整。

## 主题（Theme）

[AppThemeRoot](../../../../src/AppThemeRoot.tsx) 分别通过 `data-theme` 和 `data-color-theme` 管理明暗模式与[主题配色](../../../../src/styles/tokens/palettes.css)。同一语义在不同主题下沿用同一变量名。

保持[颜色入口](../../../../src/styles/color-tokens.css)的导入顺序。界面与业务颜色定义先于 [Radix 兼容映射](../../../../src/styles/theme/compatibility.css)和[页面覆盖样式](../../../../src/styles/theme/overrides.css)。Mash 将 Radix 蓝色色阶映射到主题语义色，指令卡等游戏元素使用独立的业务颜色。

## 响应式布局（Responsive Layout）

断点由使用控件的布局定义。可伸缩区域按可用空间分配宽度，紧凑布局优先复用已有的 `-compact` 尺寸。例如[设置行](../../../../src/styles/settings.css)在窄窗口改为单列，让控件使用整行空间。验证场景见[视觉回归测试](visual-testing.md)。

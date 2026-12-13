# 组件预览与 Storybook

## 选择预览环境

| 目标 | 启动命令 | 数据来源 |
| --- | --- | --- |
| 独立展示组件、切换状态、验证交互 | `pnpm storybook`（端口 6006） | [Storybook 模拟实现](../../../../.storybook/tauri.ts) |
| 浏览完整页面和导航流程 | `pnpm dev`（端口 1420） | 无 Tauri 环境时使用 [devMock](../../../../src/devMock.ts) |

[Storybook 的 Vite 配置](../../../../.storybook/vite.config.ts) 将相对路径导入的 Tauri 通信模块映射到独立模拟实现。两种预览的数据各自维护。新增命令时，按实际使用场景补齐对应的模拟数据。

## 编写 Story

- [Storybook 配置](../../../../.storybook/main.ts) 加载 `stories/**/*.stories.tsx`。优先在[现有 Story](../../../../stories/)中补充同一组件的状态。
- 使用真实组件，保留影响布局的父级类名和必要的上下文。[全局装饰器](../../../../.storybook/preview.tsx)通过 [MashTheme](../../../../src/components/common/MashTheme.tsx) 应用主题和设计变量。用工具栏切换视口、明暗模式、配色和字号。
- 用 `args` 表示可配置属性，受控组件可通过 `useArgs` 同步选中值。在 Story 中按需模拟异步状态和原生事件。
- 在 `play` 中使用 `storybook/test` 验证可见结果。普通元素从 `within(canvasElement)` 查询，Radix Portal 从 `within(canvasElement.ownerDocument.body)` 查询。等待预期状态稳定后结束，供[视觉回归测试](visual-testing.md)截图。

## 实现参考

| 场景 | 示例 |
| --- | --- |
| 选项、长文本与弹出菜单 | [MashSelect](../../../../stories/MashSelect.stories.tsx) |
| 受控选择与回调 | [OptionCardRadioGroup](../../../../stories/OptionCardRadioGroup.stories.tsx) |
| 页面上下文、工具栏联动与读取失败 | [SettingsBasicPage](../../../../stories/SettingsBasicPage.stories.tsx) |

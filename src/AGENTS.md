# 前端

使用 [mash-frontend](../.agents/skills/mash-frontend/SKILL.md) 查阅组件、布局、交互和预览指南。

## 界面规则

- 按[组件使用指南](../.agents/skills/mash-frontend/references/components.md)复用 Mash 公共组件，按[页面布局指南](../.agents/skills/mash-frontend/references/page-patterns.md)组织页头、分区、反馈和任务操作。
- 通用控件与布局优先使用 Radix Themes。仅在组件属性无法表达所需形状或间距时添加自定义 CSS。
- 界面文案使用中文，图标优先选用 `@radix-ui/react-icons`。
- 保持紧凑的操作布局，用蓝、金、银点缀、半透明面板和细线条体现 FGO 风格。避免照搬游戏界面、营销横幅、嵌套卡片、大面积装饰和额外的解释性文案。

## 设计变量

- 遵循[设计系统](../.agents/skills/mash-frontend/references/design-system.md)的颜色、排版、间距、圆角和尺寸约定。保留[颜色导入顺序](styles/color-tokens.css)，区分主题色、交互状态、游戏语义色和业务状态色。
- 明暗模式通过 CSS 变量适配。仅需要中性底色的图片或美术素材容器可固定使用白色背景。
- 文字只应用一次字号缩放，共享控件尺寸与所在布局同步调整。

## 代码约定

- 只用函数组件。公共组件放在 `src/components/`，功能专属界面放在 `src/features/<feature>/`。
- 遵循[状态管理与 IPC 约定](../AGENTS.md#状态管理与-ipc)。临时交互使用 React 本地状态和 Hook，不引入外部状态库。
- 样式统一从 [src/styles/index.css](styles/index.css) 引入，按功能拆分。大型功能使用子目录和 `index.css` 汇总。不使用 Tailwind、CSS Modules 或 styled-components。
- 同一从者可同时作为自有从者和助战。更新、移除、换位、排序或更换礼装时，优先使用槽位或成员实例标识，禁止仅按 `servantId` 定位成员。助战标记用于校验、展示和助战专属行为。

## 测试

- Vitest 测试放在对应功能或公共组件目录下的 `__tests__/` 中，遵循 [Vite 测试配置](../vite.config.ts)。
- 组件测试使用 [renderWithTheme](test/renderWithTheme.tsx) 挂载。Tauri 模拟和交互断言见[交互测试指南](../.agents/skills/mash-frontend/references/interactions.md#交互测试)。
- 按[视觉回归指南](../.agents/skills/mash-frontend/references/visual-testing.md)检查自定义面板、输入框和按钮在浅色与深色模式下的各个状态，以及下拉框和任务按钮在布局断点前后的宽度。

### Storybook

- 新增公共组件、可复用的业务组件、交互复杂或具有多种视觉状态的组件时，必须提供对应的 [Story](../.agents/skills/mash-frontend/references/storybook.md)。
- 修改组件的公开属性、交互行为或视觉状态时，同步更新相关 Story。
- 简单的页面内部组件按需编写 Story。纯布局容器和父组件 Story 已充分覆盖的内部组件无需单独编写。
- 新增或修改 Story 时，运行 `pnpm build-storybook` 检查类型并构建。涉及交互或视觉回归时，再运行相关 Playwright 用例。运行全套用例可直接用 `pnpm test:visual`，其中已包含构建。

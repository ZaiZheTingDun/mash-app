---
name: mash-frontend
description: 开发、调试或审查 Mash 桌面应用前端时使用。适用于 mash-app 的 React 和 Radix UI 组件、页面布局、设置与任务交互、设计变量、Storybook 预览及视觉回归检查。
---

# Mash 前端开发

按[仓库规则](../../../AGENTS.md)和[前端约定](../../../src/AGENTS.md)确定改动范围、架构和测试要求。命令均在仓库根目录执行。

从用户操作或可见状态出发，找到实际调用入口和最相似的现有页面。修改公共组件的默认行为前，检查各处用法。审查代码时，沿实际可达的路径核实问题并给出证据。

按任务需要查阅相应指南。

| 任务 | 指南 |
| --- | --- |
| 选择或扩展公共组件 | [组件使用指南](references/components.md) |
| 组织设置页、任务页和反馈区域 | [页面布局](references/page-patterns.md) |
| 选择设计变量，适配主题和响应式布局 | [设计系统](references/design-system.md) |
| 对接 Rust、管理交互状态和测试行为 | [交互与状态管理](references/interactions.md) |
| 选择预览环境或编写 Story | [组件预览与 Storybook](references/storybook.md) |
| 选择验证场景、运行检查和判断截图覆盖范围 | [视觉回归测试](references/visual-testing.md) |

实现后按受影响层的要求运行测试。界面有变化时，在浅色和深色模式下检查真实组件。报告实际验证的操作、未验证的状态和新增限制。

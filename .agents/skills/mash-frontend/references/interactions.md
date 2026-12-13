# 交互与状态管理

## 状态归属

| 状态 | 管理方式 |
| --- | --- |
| 应用设置、项目数据、任务进度 | Rust 负责校验、默认值、计算和持久化。前端渲染命令返回或事件通知的已确认状态。 |
| 输入草稿、拖动位置、焦点、弹窗开关 | React 管理当前交互。编辑或拖动期间，后台刷新不覆盖用户输入及联动显示。 |
| 读取、保存和错误提示 | 关联到对应请求和操作。区分尚未读取、读取失败和已确认的空值。 |

## 数据流

页面或 Hook 通过 [Tauri 通信模块](../../../../src/tauri.ts) 的 `invoke` 调用 [Rust 命令](../../../../src-tauri/src/lib.rs)。[TypeScript 接口](../../../../src/types/)中的参数和返回值应与 Rust serde 的字段名、可选性一致。写入后使用返回值、事件或重新读取的结果更新界面。

- 刷新列表时，用稳定标识保留仍有效的选择。队伍成员按槽位或成员实例区分，遵循[前端约定](../../../../src/AGENTS.md#代码约定)。
- 较早请求的响应不能覆盖较新的已确认状态。跨窗口同步时，处理初始读取与事件的先后顺序，卸载时解除订阅。参考 [useAppFontScale](../../../../src/features/settings/useAppFontScale.ts)。
- 首次读取失败时提供重试路径。保存失败时保留上次确认值和重新操作的入口。参考 [FontScaleSetting](../../../../src/features/settings/FontScaleSetting.tsx)。
- 启动与停止操作的可用状态分别判断。

## 交互测试

用 [renderWithTheme](../../../../src/test/renderWithTheme.tsx) 挂载组件，按角色和无障碍名称操作。[测试环境](../../../../src/test/setup.ts)已模拟 Tauri 核心接口。可在组件实际导入的通信模块上分别控制请求返回值、失败和完成顺序。

按改动覆盖用户能观察到的结果，例如保存后重新打开的值、失败后的可用操作、刷新后的选择。参考 [SettingsBasicPage 测试](../../../../src/features/settings/__tests__/SettingsBasicPage.test.tsx)。

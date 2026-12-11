# 设置页控件复用检查

以下记录统一组件前的情况，供核对本次迁移。检查范围为 [设置导航](../src/features/settings/SettingsPage.tsx) 注册的 10 个分区及其实际渲染的子组件、弹窗。应用调试分区受 `featureToggles.settingsDebug` 控制。以下为源码检查，按用户可见的控件用途计数，同一设置在启用和禁用分支中只计一次。

| 控件 | 当前复用情况 |
| --- | --- |
| 单值下拉框 | 9 处均直接组合 Radix Select。基础设置 5 处和高级设置 1 处共用完整的 Mash 触发器与菜单样式，应用调试 2 处只指定触发器类，新建账号的区服 1 处直接用 Radix 默认样式。尚无通用 React 下拉框封装。 |
| 操作按钮 | 资源与存储操作共用 `SettingsResourceAction`。打开目录、恢复默认、队伍导入导出等操作直接使用 Radix Button 加设置页样式。导航、图标操作、弹窗确认还有各自的按钮形态。 |
| 二态开关 | 15 项中有 10 项共用 `DiamondSwitch`，覆盖基础、高级和 MCP。其余 5 项都在应用调试，直接使用 Radix Switch。导出和清理时用于勾选条目的复选框另计。 |
| 底部消息 | 阈值、队伍管理、应用调试、存储管理均有 `FooterNote` 调用。基础、高级、MCP 等分区仍各自渲染页末状态。即使在同一页，底部说明、操作反馈和字段校验也可能走不同组件。 |

## 各分区的实际调用

| 分区 | 控件和消息 |
| --- | --- |
| [基础设置](../src/features/settings/SettingsBasicPage.tsx) | 主题、技能设置、御主性别、自动展开，以及子组件里的[触控方式](../src/features/settings/TouchControlSetting.tsx)共 5 个 Mash 样式下拉框。5 项二态设置使用 DiamondSwitch。目录按钮使用 settings-folder-action，触控方式的重试按钮直接使用 Button。页末读取、保存和错误消息使用 Text。 |
| [高级设置](../src/features/settings/SettingsAdvancedPage.tsx) | 宝具识别下拉框使用完整 Mash 样式。画面识别超时、技能使用确认和助战列表 OCR 回退使用 DiamondSwitch。提示弹窗使用 Button，页末反馈使用 Text。 |
| [阈值设置](../src/features/settings/SettingsRecognitionPage.tsx) | 行内重置使用 Button 加 settings-reset-action，底部帮助使用 FooterNote。输入校验和单项保存结果在对应行内使用 Text。 |
| [队伍管理](../src/features/settings/SettingsDataManagementPage.tsx) | 导入、导出入口使用 Button 加 settings-data-action，弹窗关闭后在页面用 FooterNote 显示成功或失败。弹窗内使用自己的操作按钮和反馈。 |
| [账号管理](../src/features/settings/SettingsProfilesPage.tsx) | 新建账号的区服选择直接使用 Radix Select。新增入口复用 AddRowTrigger，编辑和删除使用 IconButton，重命名保存、取消使用 settings-data-action。创建和删除确认使用 Radix 按钮，错误使用带 alert 角色的 Text。 |
| [应用调试](../src/features/settings/SettingsDebugPage.tsx) | 两种识别调试模式都是三选一。两处触发器带 recognition-mode-select，但该页缺少完整触发器样式依赖的 settings-basic 容器，菜单也未使用 settings-select-menu。另有 5 个原生 Radix Switch。开发者说明使用 FooterNote，读取与保存反馈使用 Text。 |
| [MCP 服务](../src/features/settings/SettingsMcpPage.tsx) | 服务和战斗权限使用 DiamondSwitch。三项复制操作直接使用 Radix Button。页末复制结果和错误使用带 status 或 alert 角色的 Text。 |
| [资源管理](../src/features/setup/SetupPage.tsx) | 嵌入设置页时，[运行时](../src/features/settings/RuntimeBundleButton.tsx)和[素材包](../src/features/settings/AssetBundleButton.tsx)操作共用 SettingsResourceAction。行内进度和反馈由 SettingsResourceRow 承载，面板末尾的检查状态和错误使用 Text。 |
| [存储管理](../src/features/settings/SettingsStoragePage.tsx) | 目录操作、刷新和[清理面板](../src/features/settings/StorageCleanupPanel.tsx)的操作复用 SettingsResourceAction，确认弹窗直接使用 Button。迁移与清理结果使用 FooterNote，清理面板末尾的错误和警告仍使用 Text。 |
| [软件自检](../src/features/settings/SettingsSelfCheckPage.tsx) | 重新检查直接使用 Radix Button。加载、失败和详细结果由内嵌的 [SelfCheckContent](../src/features/settings/SelfCheckDialog.tsx) 展示。 |

[下拉框和按钮样式](../src/styles/settings.css)中的 CSS 类可以复用外观，但调用方仍需逐处组装控件。[设置操作按钮](../src/features/settings/SettingsResourceRow.tsx)、[菱形开关](../src/components/common/DiamondSwitch.tsx)和[底部消息](../src/components/common/FooterNote.tsx)则已有可直接导入的组件。队伍专属设置不计入上述数量，其[队伍设置弹窗](../src/features/projects/ProjectSettingsDialog.tsx)和[运行设置](../src/features/projects/ProjectRunSettings.tsx)也沿用了相同的下拉框样式组合。

## 迁移与验证结果

设置导航内的 9 个下拉框现已使用 [MashSelect](../src/components/common/MashSelect.tsx)，15 个二态开关均使用 DiamondSwitch。设置行文字操作统一为 SettingsResourceAction，账号重命名保留表单提交行为。页面或分区末尾的提示、状态和错误使用 FooterNote。输入旁的校验、下载行内进度、导航按钮和弹窗操作保留原有位置和用途。

| 检查环境 | 已验证的行为 |
| --- | --- |
| 隔离标识的 macOS Tauri 开发窗口 | 操作 9 个下拉框、基础与高级设置开关、调试开关、4 个阈值的恢复默认、MCP 启停与战斗权限、3 项复制、打开截图文件夹、账号重命名保存与取消、存储重新扫描和软件自检。 |
| 真实配置文件 | 核对 app_ui_settings.json、touch_control_settings.json、recognition_settings.json 和 debug_settings.json 的保存值。重启测试应用后再次从界面核对技能设置、御主性别、触控方式和自动申请好友。 |
| 浏览器端到端检查 | 以浅色和深色遍历全部 10 个分区，逐个打开并选择 9 个下拉框，检查触发器尺寸、菜单交互和账号弹窗；在 560 像素宽的窗口检查下拉框和页面横向溢出。 |
| 使用测试数据的浏览器操作 | 验证账号创建、改名、取消和删除，队伍导入导出、分组展开折叠，目录迁移、重新检查、清理确认与取消，以及运行库下载与导入、素材下载与导入的取消反馈。系统选文件、远端下载及现有用户数据的迁移或删除未作实盘验证。 |

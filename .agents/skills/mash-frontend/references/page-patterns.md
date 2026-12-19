# 页面布局

## 设置页

在 [SettingsPage](../../../../src/features/settings/SettingsPage.tsx) 中确定设置项所属页面，沿用已有分组和行布局。

| 使用场景 | 布局组件 | 内容安排 |
| --- | --- | --- |
| 普通设置 | [SettingsRow](../../../../src/features/settings/SettingsRow.tsx) | `label` 显示标题，`description` 放简短说明，`help` 放字段反馈或重试操作，子元素放控件。 |
| 资源管理 | [SettingsResourceRow](../../../../src/features/settings/SettingsResourceRow.tsx) | 操作按钮作为子元素，`feedback` 放反馈。无下载任务时省略 `progress`，准备下载时传 `null`，收到进度事件后传入 `ResourceDownloadProgress` 对象。文件总大小未知时将 `totalBytes` 设为 `null`。 |

设置行内的控件需独立提供无障碍名称。单个下拉框直接作为设置行的子元素，以便[布局样式](../../../../src/styles/settings.css)按控件内容分配列宽。用法见 [SettingsBasicPage](../../../../src/features/settings/SettingsBasicPage.tsx)。

## 任务页

[工作区布局](../../../../src/styles/workspace-page.css)由页头、可滚动的主体和页脚组成。页头和页脚是 `.workspace-page` 的直接子元素。

| 区域 | 布局组件 | 内容安排 |
| --- | --- | --- |
| 页头 | [PageHeader](../../../../src/components/common/PageHeader.tsx) | 展示标题和返回操作。有项目上下文时，子元素使用带 `headerStyle` 的 [ProjectBar](../../../../src/features/projects/ProjectBar.tsx)，沿用现有项目标识和回调。无项目选择器时传入 `{null}`。 |
| 主体 | [SectionHeading](../../../../src/components/common/SectionHeading.tsx) | 长内容在主体内滚动，按任务步骤或功能分区。标题旁的附加操作可放在 `accessory` 中。 |
| 页脚 | `.page-footer` | 放置页面级反馈和[任务按钮](components.md#操作按钮)，保持操作区独立于主体滚动。 |

独立任务参考[友情点召唤](../../../../src/features/friend-point-summon/FriendPointSummonPage.tsx)，使用项目配置的任务参考[强化任务](../../../../src/features/rank-up-quest/RankUpQuestPage.tsx)。

## 反馈位置

字段错误就近展示。页面或分区底部使用 [FooterNote](../../../../src/components/common/FooterNote.tsx)，普通提示沿用默认的 `note`，进度或成功消息用 `status`，错误用 `alert`。

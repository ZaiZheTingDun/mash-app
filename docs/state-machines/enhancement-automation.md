# 从者强化

仅支持日服。实现入口位于 [enhancement_runner/mod.rs](../../src-tauri/src/enhancement_runner/mod.rs)，启动命令位于 [automation/enhancement.rs](../../src-tauri/src/commands/automation/enhancement.rs)。生命周期和错误处理见[公共约定](README.md)。

## 启动与收尾

同一账号的「运行状态」面板及现有[从者强化组件](../../src/features/enhancement/EnhancementPage.tsx)都可控制从者强化的[暂停与继续](README.md#桌面端暂停与继续)。组件保留目标从者变体、进度、日志和「停止」操作。首页没有从者强化入口，强化任务和概念礼装强化页均不控制该运行。

`start_enhancement_automation` 预留当前账号的设备操作，取得设备目标，校验服区、目标从者编号和变体。上述步骤失败时释放已取得的预留，保留上次状态。通过后进入 `starting`，启动进度写入诊断记录。工作线程创建失败时释放预留并报告 `error`。准备完成且未取消才进入 `running`。

支持动态报告时，准备视频会话、从者强化和再临共用一次[设备可用性订阅](README.md#设备可用性与自动暂停)。准备失败或执行结束时，工作线程先退订再进入终态处理。

`stop_enhancement_automation` 与关闭账号都能独立停止本次运行，暂停中无需先继续。启动判定时若已取消，即使准备返回错误也按停止处理。运行中已确定的失败或完成不会被迟到的停止覆盖。

| 结果 | 对外状态 |
| --- | --- |
| 停止或关闭账号 | `idle` |
| 满级且没有再临入口 | `finished`，报告当前等级 |
| 启动失败、再临不可执行、素材校验失败、不可恢复的识别错误或触控失败 | `error`，保留原始原因 |

结果确定后退出循环，不再发起业务识别或触控。工作线程清理触控会话，按原规则向本账号归还可复用的 sidecar。若在启动阶段失败或停止，先写完本次启动诊断，避免下一项任务接收旧日志。随后清空当前控制并释放设备，再更新 `get_enhancement_automation_status` 的查询结果并发布一次 `enhancement-automation-status` 终态事件。

## 画面流程

```mermaid
stateDiagram-v2
    Main --> Enhancement: 展开菜单，进入强化
    Enhancement --> ServantEnhancement: 选择从者强化
    ServantEnhancement --> ServantSelect: 选择目标
    ServantSelect --> ServantEnhancement: 头像匹配成功
    ServantEnhancement --> MaterialSelect: 未满级，选择素材
    MaterialSelect --> MaterialSelect: 确认 EXP 筛选和显示密度
    MaterialSelect --> ServantEnhancement: 选好素材
    ServantEnhancement --> ConfirmDialog: 强化
    ConfirmDialog --> ServantEnhancement: 强化完成
    ServantEnhancement --> Ascension: 满级且可再临
    ServantEnhancement --> [*]: 满级且无再临入口
    Ascension --> [*]: 再临不可执行，报告错误
    Ascension --> AscensionServantSelect: 选择目标
    AscensionServantSelect --> Ascension: 已选择
    Ascension --> AscensionConfirm: 确认再临
    AscensionConfirm --> AscensionResult: 再临完成
    AscensionResult --> Ascension: 关闭结果
    Ascension --> ServantEnhancement: 返回强化
    ProfileUpdateDialog --> ServantEnhancement: 关闭资料更新
```

选择页是所属 screen 的 variant；确认框和结果页部分依赖 OCR。

## 识别与模板

先匹配 screen anchor，再识别 variant，最后通过 element 判断菜单、筛选框和可执行状态。配置见 [JP cv.json](../../src-tauri/resources/servers/jp/cv.json)，默认 screen 阈值为 `0.85`，variant / element 阈值为 `0.80`。

| Screen | Anchor |
| --- | --- |
| `Main` | `button_notification` |
| `Enhancement` | `text_enhancement` |
| `ServantEnhancement` | `text_enhancement_servant` |
| `Ascension` | `screen_enhancement_ascension` |

| 视图 / 状态 | 模板或元素 |
| --- | --- |
| 主菜单展开 / 收起 | `button_enhancement` / `button_menu` |
| 从者强化主视图 | `text_enhancement_result` |
| 从者选择 | `text_enhancement_servant_select` |
| 素材选择 | `text_enhancement_material` |
| 素材筛选框 | `dialog_filter_setting` |
| 再临主视图 / 从者选择 | `text_ascension_main_variant` / `text_enhancement_ascension_servant_select` |
| 再临不可执行 | `enhancement_ascension_not_ready` |
| 最大列表密度 | `button_scale_level_3` |

国服不配置这些从者强化专用画面；国服礼装强化使用独立的 `CraftEssenceEnhancement` 配置。

## 执行条件

- 从者列表先确认最大显示密度；未命中时最多切换 3 次，再通过头像匹配目标。
- 素材页用 OCR 确认仅筛选 EXP 素材，确认显示密度后选择 20 个素材。`text_filter_setting_type` 只证明筛选标签存在，不能证明 EXP 选项已启用。
- 在 720p 和 900p 的视频流上，按 1080p 的参考尺寸放大从者等级数字区域，调试坐标映射回原帧。保留原有数字模板和识别阈值。
- 等级达到上限后，仅检查再临入口。再临处于 `NotReady` 时报告错误并结束。
- 对话框 OCR 限定在中部文字区；等级和素材计数分别读取对应的小区域。

## 暂停与继续

日服从者强化通过[统一控制协议](README.md#统一控制协议)登记 `servantEnhancement` 和本次 `runId`，与战斗中的强化任务分开。准备期间可以请求暂停。`pausing` 时显示「正在暂停」，等到 `paused` 且设备可用后才能继续。启动失败和任务收尾都会注销本次身份。

[执行循环](../../src-tauri/src/enhancement_runner/runtime.rs)在每次识别请求和触控前检查暂停与停止。准备期间收到的暂停请求在首次业务识别前生效。已放行的识别或手势完整返回，手势时长不变。暂停时业务状态仍为 `running`，保留设备和会话。继续时默认仍在原页面，沿用当前步骤，只等待剩余时长。

| 步骤 | 继续时保留的进度与检查 |
| --- | --- |
| 选人 | 保留密度切换次数、排序和滚动进度。离开选人页才清除密度检查结果 |
| 筛选 | 最多滚动 5 次查找 EXP。选中后等满 400 毫秒再点确定，期间停止则不再确定 |
| 选材 | 仅在确认纯 EXP 且未发现 ATK、HP 或芙芙标记后选材。拖选后等 1000 毫秒再读数。不足 20 个时逐格补选，每击后等 140 毫秒再读数，不重拖、不重复点击。最终读数失败或不足 20 个时不提交 |
| 确认 | 保留素材校验结果和待确认的强化或再临操作。遇到「★4以上」警告且未确认仅使用经验素材时，报告错误，不点击确认 |
| 未知画面 | 每 800 毫秒观察一次，连续 6 次未识别则报错。暂停不增加或重置次数 |

## 动画等待

确认后等满 900 毫秒，再按待确认的操作进入动画观察并开始计时。强化的超时阈值为 30 秒，再临为 90 秒。等待、超时和点击间隔均按[有效运行时间](README.md#安全点等待和计时)计算，实际暂停期间不计时。

1. 每轮先识别目标。强化回到从者强化页，再临到达结果页、再临页或不可执行状态时，结束观察。
2. 遇到资料更新弹窗时先关窗，等 700 毫秒再观察，不重置计时起点。
3. 其余画面先检查超时，再决定是否点击中心跳过动画。首次可立即点击，后续距上次点击结束至少 1200 毫秒，每轮等待 400 毫秒。若从本轮识别开始到点击跳过或关窗前实际暂停过，继续后重新观察，不执行过期点击。

观察超时或发生可恢复的识别错误时，返回常规画面识别。停止直接结束本次运行，必要模板加载失败、跳过或关窗触控失败均按错误收尾。

## OCR 与兼容路径

等级、已选素材数量、二次确认、资料更新和再临结果仍依赖 OCR 或既有坐标恢复。结果返回时优先使用 `button_enhancement_ascension_to_servant`。

替换这些路径需要可唯一识别确认框、资料更新、再临结果、素材数量和 EXP 三态筛选的模板；不要用单个标签命中代替完整状态校验。现有兼容路径见 [Fallback 注册表](../fallbacks.md)。

测试覆盖[启动与设备释放](../../src-tauri/src/commands/automation/enhancement/tests.rs)、[生命周期与画面路由](../../src-tauri/src/enhancement_runner/tests.rs)、[暂停与停止](../../src-tauri/src/enhancement_runner/runtime/tests.rs)、[选材与确认](../../src-tauri/src/enhancement_runner/runtime/material_tests.rs)及[动画等待](../../src-tauri/src/enhancement_runner/runtime/animation_tests.rs)。识别回归位于 [sidecar tests](../../sidecar/cv-code/tests/)。

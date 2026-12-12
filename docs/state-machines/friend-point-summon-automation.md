# 友情点召唤

仅支持国服，由 [friend_point_summon_runner.rs](../../src-tauri/src/friend_point_summon_runner.rs) 独立执行，启动命令位于 [automation/friend_point.rs](../../src-tauri/src/commands/automation/friend_point.rs)。生命周期、设备互斥和模板错误处理见[公共约定](README.md)。

## 状态转换

```mermaid
stateDiagram-v2
    [*] --> VerifyStart: 友情百连
    [*] --> Cleanup: 单独清理
    AwaitInitialConfirmation --> Cleanup: 满仓
    AwaitRepeatConfirmation --> Cleanup: 满仓
    AwaitResult --> Cleanup: 满仓
    Cleanup --> Finished: 单独清理结束
    Cleanup --> Error: 未授权、无法核实或没有腾出空间
    Cleanup --> ReturnToPool: 联动清理结束
    ReturnToPool --> VerifyStart: 原主页特征匹配
    ReturnToPool --> Error: 未能找到原卡池
    AwaitResult --> Finished: 达到批次上限
    VerifyStart --> AwaitInitialConfirmation: 主页连续匹配两帧，点击召唤 100 次
    VerifyStart --> Error: 10 次检查仍无法稳定匹配
    AwaitInitialConfirmation --> AwaitResult: 确认框连续匹配两帧，点击决定
    AwaitInitialConfirmation --> AwaitInitialConfirmation: 点击未生效，有限重试
    AwaitInitialConfirmation --> Error: 等待超时
    AwaitResult --> AwaitResult: 续抽后上一批按钮仍可见，等待画面切换
    AwaitResult --> AwaitRepeatConfirmation: 新结果稳定，结算 100 次并继续
    AwaitResult --> Finished: 结果页稳定且无继续按钮
    AwaitResult --> AwaitResult: 动画中点击顶部跳过
    AwaitResult --> Error: 1000 秒未返回结果
    AwaitRepeatConfirmation --> AwaitResult: 再次确认后召唤
    AwaitRepeatConfirmation --> AwaitRepeatConfirmation: 点击未生效，有限重试
    AwaitRepeatConfirmation --> Finished: 无法再次打开确认框
    Finished --> [*]
    Error --> [*]
```

## 启动与卡池确认

用户先手动进入目标友情池。启动时确认召唤页面外壳，排除确认框和结果页，再记录临时主页特征；候选特征连续两帧匹配后才点击。主页特征只用于识别启动页面，不能证明卡池类型；每次“决定”前仍须连续两帧命中独立的友情点确认框。

主页比对标题和中央卡池画面两个区域，阈值均为 `0.90`，搜索范围向外扩展 `0.005`，避开余额和日期。候选采样后保持固定，未知页面不得覆盖；启动期间分辨率变化立即报错。

临时参考由应用级任务 handle 持有，不进入 sidecar 缓存。仅下一次被接受的手动启动会替换参考；停止、完成、失败或被拒绝的启动不清除它，应用退出时释放。

## 识别与交互

配置位于 [CN cv.json](../../src-tauri/resources/servers/cn/cv.json)，标准画面模板按 `templateReferenceWidth: 1920` 缩放。宽屏按高度缩放，标题靠右，卡池和确认框居中。

| 探针 | 用途 |
| --- | --- |
| `screen_grand_summon` | 召唤页面外壳，限制候选捕获和辅助结果判断 |
| `button_grand_summon_friends_point_100` | 首次及重试只点击匹配到的「召唤 ×100」中心 |
| `text_grand_summon_friends_point` | 启动后流程的静态主页文字探针 |
| `dialog_grand_summon_friends_point_confirmation` | 以“自动变还设定”按钮识别友情点确认框 |
| `button_grand_summon_friends_point_continue_100` | 结果页继续按钮，按匹配中心点击 |

确认框优先于继续按钮、主页特征和页面外壳，避免弹窗背景绕过校验；确认探针不匹配金额或卡池说明，也不点击“自动变还设定”。

- 每个点击最多重试 3 次；无法解释的页面或超时停止。
- 动画每 400 ms 检查画面、每 1000 ms 点击顶部跳过，最多等待 1000 秒。
- 从主页开始的百连，连续两帧看到「继续」即可结算。续抽点「决定」后，上一批结果可能仍可见。连续两次观察到确认框和「继续」都消失后，再连续两次看到「继续」，才按新结果结算。确认框重新出现时重置判断。
- 若轮询错过动画，沿用结果页稳定等待时长，连续 20 次看到「继续」后才结算并继续。确认框或「继续」可见时不点顶部跳过。若仅有结果页外壳且连续 20 次没有「继续」，结算后结束。每批只计数一次，达到上限后不再继续。
- 确认框消失后短暂露出主页属于正常过渡，不据此停止。满仓和清理不计入召唤批次。
- 点击保留物理坐标抖动，具体区域以 runner 常量和配置为准。

## 库存清理

启动参数 `options` 只用于本次任务。默认不限批次，搓丸子关闭。游戏内的自动变还配置保持原样。启动时遇到免费十连会提示先手动处理。选择批次后，结果计数达到目标即结束，不再点击继续按钮。

- 单独清理（`cleanupOnly`）从游戏菜单或概念礼装强化主页进入，按选定的策略搓丸子，结束后不进入召唤。
- 联动模式在等待召唤确认或结果时用 OCR 复核满仓提示。连续两次识别到同一类别后，仅在礼装仓满且已启用搓丸子时处理。没有授权或无法定位按钮就提示手动处理。两次召唤结果之间同一类别再次满仓时停止。
- 搓丸子结束后，同时识别概念礼装强化标题和左上角的「关闭」或「返回强化菜单」，再退出强化页。经强化菜单返回时，打开右下角菜单，选择「召唤」。
- 查找原池时只使用菜单、公告关闭按钮和前一个卡池箭头。卡池背景文字干扰箭头匹配时，改用白色双箭头的轮廓定位。箭头动画移出屏幕边缘或卡池画面暂时无法确认时，不点击，间隔 400 毫秒重新识别页面和箭头，沿用导航的 90 秒总时限。每次切换前先检查是否已经回到原池，不复用之前的箭头坐标。常规友情池与限时友情池的标题可能相同，仍须同时匹配启动时记录的标题和中央卡面，随后重新核对主页和友情点确认框。找不到原池时停止，可手动定位后重启。

### 概念礼装

`craftMode` 选择 [节省 QP 或快速策略](craft-essence-enhancement-automation.md)，共用当前任务的设备租约、视频会话与停止信号。子流程进度通过友情点任务上报。出错、取消或联动时未完成任何强化，均不恢复召唤。

## 事件与回归

`friend-point-summon-automation-status` 包含 `status`、`currentScreen`、`message`、`completedBatches` 和 `summonedCount`，计数由 Rust 维护。

[离线测试](../../sidecar/cv-code/tests/test_friend_point_summon.py)覆盖常规 / 限时池、1080p / 720p 缩放、压缩、余额与日期变化，以及标题替换和弹窗遮挡等负例。尚未覆盖所有卡池布局；特征不稳定时停止并调整采样区域。

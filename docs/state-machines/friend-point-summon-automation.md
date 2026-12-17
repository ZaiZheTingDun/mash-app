# 友情点召唤

仅支持国服，由 [friend_point_summon_runner/mod.rs](../../src-tauri/src/friend_point_summon_runner/mod.rs) 独立执行，启动命令位于 [automation/friend_point.rs](../../src-tauri/src/commands/automation/friend_point.rs)。生命周期、设备互斥和模板错误处理见[公共约定](README.md)。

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

启动参数 `options` 只用于本次任务。页面默认指定 3 批，每批 100 次。指定批次必须填写正整数，选择「持续召唤」才会不限批次。满仓处理与底部「单独清理」分别设置，两者默认均关闭出售和搓丸子。游戏内的自动变还配置保持原样。启动时遇到免费十连会提示先手动处理。选择批次后，结果计数达到目标即结束，不再点击继续按钮。

- 单独清理（`cleanupOnly`）从游戏菜单、灵基变还的从者列表或概念礼装强化主页进入，依次处理已选的从者、经验值卡和丸子，结束后不进入召唤。
- 联动模式在等待召唤确认或结果时用 OCR 复核满仓提示。连续两次识别到同一类别后，从者仓仅处理已启用的从者和经验值卡，礼装仓仅处理丸子。没有授权或无法定位按钮就提示手动处理。类别不明的页面不触发出售。两次召唤结果之间同一类别再次满仓时停止。
- [快速策略](craft-essence-enhancement-automation.md#快速策略)连续搓丸子。满级、经验溢出后等级不可读且上限无冲突，或强化返回后两次确认空槽且等级和上限均为空时，结算一次并重新查找目标。素材耗尽或未找到足够同名底卡时结束本轮，有强化记录才返回原友情池。
- 节省 QP 和快速策略在推荐素材耗尽后均先关闭残留的推荐选择窗口。搓丸子结束后，同时识别概念礼装强化标题和左上角的「关闭」或「返回强化菜单」，再退出强化页。经强化菜单返回时，打开右下角菜单，选择「召唤」。
- 查找原池时只使用菜单、公告关闭按钮和前一个卡池箭头。卡池背景文字干扰箭头匹配时，改用白色双箭头的轮廓定位。箭头动画移出屏幕边缘或卡池画面暂时无法确认时，不点击，间隔 400 毫秒重新识别页面和箭头，沿用导航的 90 秒总时限。每次切换前先检查是否已经回到原池，不复用之前的箭头坐标。常规友情池与限时友情池的标题可能相同，仍须同时匹配启动时记录的标题和中央卡面，随后重新核对主页和友情点确认框。找不到原池时停止，可手动定位后重启。

### 灵基变还

[库存识别](../../sidecar/cv-code/mash_cv/detection/friend_inventory.py)通过 `read_friend_inventory` 从同一帧返回按钮、筛选和警告状态。模板位于国服 `summon_friends_point/inventory_*.png`。弹窗居中，HUD 锚定两侧，按画面高度缩放。

1. 进入变还时，标题可能比从者页签、选择对象和筛选按钮先出现。导航中遇到 `otherTab` 或 `unknown` 时不点击，间隔 300 毫秒重新识别。每次前往灵基变还、概念礼装强化或返回原池的各段跳转共用 90 秒，等待期间每 10 秒提示一次，超时后可手动定位并重试。进入变还后的筛选、选卡和确认仍各自最多检查 15 次。确认从者页处于选择对象模式、计数为 0/999 且决定按钮未激活后才开始筛选。16:9 和宽屏布局的「决定」高度不同，亮度采样跟随实际匹配位置。有事先选好的卡时保留原选择并停止。
2. 每批重新初始化筛选，核对星级、职阶和种类。出售从者（`sellServants`）仅选 ★1–3 剑弓枪骑术杀狂，狗粮（`emberStars`）只选指定的 ★2–5 经验值卡，不限职阶。芙芙不选。按游戏允许选择的卡批量操作，不解锁、不保留最后一张。筛选会留在游戏中。
3. 筛选结果非空时，长按首张 1.5 秒，沿第一列拖至下沿并保持 8.5 秒，让列表自动向下滚动。保持按压向右扫过末行，再松手。单次手势约 11 秒，ADB Input 可能更久。按固定时间停留，长列表可能分批处理。
4. 拖动途中计数仍为零。松手后等画面更新，再核对筛选状态、居中的 0/999 和「决定」亮度。单独比对首位数字，避免把 6/999 或 10/999、70/999 的尾部当成零。未选中时结束该项，不提交变还。
5. 确认有选择才点击决定。连续核对两帧变还标题、取消和变还按钮。有额外红字或非预期的四星以上警告时取消并停止。最终变还只提交一次，等待返回空选择状态，再处理下一批。
6. 停止请求阻止后续点击。已发出的拖动会完成并松手，可能留下已选卡，恢复前请检查并清空。已提交的变还无法撤回。

### 概念礼装

`craftMode` 选择 [节省 QP 或快速策略](craft-essence-enhancement-automation.md)，共用当前任务的设备租约、视频会话与停止信号。子流程进度通过友情点任务上报。出错、取消或联动时未完成任何强化，均不恢复召唤。

## 事件与回归

`friend-point-summon-automation-status` 包含 `status`、`currentScreen`、`message`、`completedBatches` 和 `summonedCount`，计数由 Rust 维护。账号窗口统一接收任务事件并写入操作日志。任务运行期间，从抓包页返回时仍显示本次启动的批次、出售选项和搓丸子策略，不会重新启动任务。

[离线测试](../../sidecar/cv-code/tests/detection/test_friend_point_summon.py)覆盖常规 / 限时池、1080p / 720p 缩放、压缩、余额与日期变化，以及标题替换和弹窗遮挡等负例。尚未覆盖所有卡池布局；特征不稳定时停止并调整采样区域。

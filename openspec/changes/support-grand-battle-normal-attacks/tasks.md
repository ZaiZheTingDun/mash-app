# Tasks

## 1. 回合模型、保存和分享

- [x] 1.1 扩展 Rust 与 TypeScript 的 `AdvancedBattleTurn`，同步默认值、旧回合构造和编辑命令。用 serde 和 `command_editor.rs` 测试验证旧队伍继承、手动新增默认策略、首次普通出卡补齐三行、切回后两套配置保留。
- [x] 1.2 将两套配置接入成员元数据刷新、编队换位和空行清理。在 `formation/tests.rs` 覆盖同图鉴号自有与助战换位、移到后排、清空卡位和保存重开，断言成员引用与纹章归属。
- [x] 1.3 更新分享协议的必需功能声明与校验，在 `formation_share` 和 `config_transfer` 验证旧 v1 样例、仅有冠位策略的旧码、启用或隐藏普通优先级的新码、旧端升级提示以及 ZIP 往返。将实际功能号、默认值与成员引用约定写入 `docs/formation-sharing.md`、`docs/team-member-identity.md`。

## 2. Rust 阵容回放与编辑器返回值

- [x] 2.1 在 `runner/party` 提取按准备后前排解析戴冠战普通优先级的逻辑。用同名助战、换位后槽号改变、已离场、纯位置旧数据和后备行测试验证指定成员缺席时不误用旧槽位。
- [x] 2.2 复用 `ObservedPartyState` 生成两种战斗的逐回合预计阵容。测试整手绑定与去重、普通跨面、后备宝具、莉莉丝两种选项与队友宝具、三回合过期、后排暂停及哈贝特洛特回合末退场。确认暴击、高级和戴冠战策略不读取隐藏宝具。
- [x] 2.3 按戴冠战实际启动分支交错处理控制和回合行动。用 `runner/tests/startup.rs` 同类场景对照提前启动、在选卡页启动及后续控制，验证预览不提前应用未来行动或猜测自动换人对象。
- [x] 2.4 在 `load_command_editor`、`mutate_command_editor` 返回逐行动及出卡前的只读快照，更新 IPC 类型。测试载入、撤除前一回合宝具和换人后快照立即变化，切账号后隔离，磁盘指令、分享数据与运行配置均不含预览。
- [x] 2.5 更新 `docs/change-order-servants.md`，用莉莉丝成功放宝具、宝具被替换两例核对编辑预览、导入记录和实际提交三种输入的区别。

## 3. 戴冠战执行器

- [x] 3.1 在 `attack/decision.rs` 统一选择生效回合、出卡方式和识别需求。用决策测试覆盖启动前、Turn 1、混合回合、超配沿用、旧规则，核对宝具条、宝具卡、纹章 ID 去重与当前账号偏好。
- [x] 3.2 在直接选卡和执行行动后重新读牌两条路径复用普通选卡。扩展 `advanced_runtime/tests/opening.rs` 和 `decision.rs`，验证启动等待只出指令卡、成功启动、自动换人、按当前身份放宝具及超配不重放技能。
- [x] 3.3 在 `runner/tests/normal_attack.rs` 和冠位选卡用例对照固定行继承、后备补牌、严格及优先纹章匹配。验证三宝具就绪但只指定两个时第三手仍为指令卡，切回策略后恢复自定义优先与原职阶排序。
- [x] 3.4 覆盖 `selection_runtime.rs` 提交与重试。以离线桩验证无宝具时攻击前读条重试可完成、宝具被替换时莉莉丝留下、动态出卡成功时德雷克递补、重复结算事件不重复退场。
- [x] 3.5 同步 `docs/state-machines/battle-automation.md` 与 `docs/grand-battle-auto-strategy.md`，按启动、控制、识别、重试、超出配置回合的用例逐条核对实际分派。

## 4. 编辑器与交互

- [x] 4.1 从 `BattleSceneBlock.tsx` 复用普通出卡编辑区，在 `AdvancedCommandEditor.tsx` 增加逐回合选择。通过组件测试验证三手、后备、纹章、隐藏设置、空配置、删除确认、取消和切换草稿，普通战斗仍保留原三种模式。
- [x] 4.2 将两个编辑器、准备行动编辑和已用技能标记改为消费 Rust 快照。用 `CommandEditor.test.tsx` 验证简易与引导式布局中新增、修改行动、选择目标及出卡头像均对应正确时点，保留主冠位自动换人专用目标入口。
- [x] 4.3 更新 `useCommandDocument` 的预览刷新及浏览器预览模拟。用延迟回包和失败重试测试覆盖换队、改编队、改冠位设置和切回合，确认旧结果不会覆盖新阵容，失败后还能重试。
- [ ] 4.4 为共用出卡编辑区与戴冠战模式切换补充真实组件 Story 和交互用例，运行 `pnpm test:visual`（包含 Storybook 构建），检查浅色、深色、紧凑窗口及放大字号下的模式按钮、纹章选择和递补成员。

## 5. Chaldea 导入

- [x] 5.1 提取普通优先级转换，替换 `formation_draft/chaldea/grand.rs` 的任意卡补位。更新 `chaldea/tests.rs`，覆盖一至三张攻击、纯指令卡、空记录、自动追加攻击、技能与攻击目标切换、关闭自动换人及保留冠位角色。
- [x] 5.2 扩展 `formation_share/tests/chaldea_import.rs`，用 84214、77881、101110 及日服莉莉丝记录验证导入、持久化、编辑器和运行快照。核对双宝具顺序、换人归属、德雷克三技能和宝具，保留普通波次、仅阵容、无效记录告警与国服资源隔离。
- [x] 5.3 在 `docs/formation-sharing.md` 记录逐回合映射，按混合记录核对明确攻击、自动回合及历史自定义规则的处理差异。

## 6. 跨模块验收

- [x] 6.1 串联导入、编辑、再分享和离线执行。日服骑阶 Turn 1 莉莉丝三技能选第二项并提交宝具，Turn 2 能重新编辑并执行德雷克三技能。再让宝具被替换，确认运行器跳过未上场的德雷克，预览不干预实战。
- [x] 6.2 运行 `pnpm build`、`cargo test --manifest-path src-tauri/Cargo.toml` 和 `cd sidecar/cv-runtime && poetry run pytest`，记录结果。核对 Windows x64 与 macOS Apple Silicon 可用的平台测试结果，标明未验证项。
- [x] 6.3 对照四份增量规格检查验收记录，运行 `openspec validate support-grand-battle-normal-attacks --strict`，确认无校验错误，未验证或失败的任务保持未勾选。

## 验收记录

在 macOS 27.3（Apple Silicon）上，以包含 #253 的 `origin/main` 提交 `36e2399b` 为基线。未在 Windows x64 或实体设备上验证。

| 规格 | 离线验证 |
| --- | --- |
| `battle-project-editing` | 两种编辑布局和两种战斗类型均使用 Rust 回包。覆盖载入、撤除宝具、切换模式、换人、账号隔离、再编辑和隐藏配置往返。 |
| `chaldea-battle-import` | 用 84214、77881、101110 及日服莉莉丝记录覆盖明确攻击、自动回合、换人、敌方目标与国服资源隔离。编辑后的德雷克三技能经分享码往返仍绑定同一成员。 |
| `grand-battle-default-card-selection` | 在普通出卡回合跳过冠位规则，切回策略后恢复自定义优先与职阶回退。 |
| `grand-battle-turn-attacks` | 覆盖启动前等待、启动后重新读牌、同名助战、纹章、后备及超配。莉莉丝成功提交宝具后德雷克上场，重试时被替换则跳过仍在后排的德雷克，重复结算无副作用。 |

- `pnpm build` 通过，88 个测试文件共 1,070 项通过。
- `cargo test --manifest-path src-tauri/Cargo.toml` 通过，1,482 项通过，11 项忽略。
- `cd sidecar/cv-runtime && poetry run pytest -q` 通过，1,339 项通过，7 项跳过。
- `pnpm test:visual` 构建成功，140 项通过，9 项旧截图比对失败。用相同环境在未修改的 `36e2399b` 上复测这 9 项，最终两组实际截图逐文件字节一致，与仓库基准图各差 1 到 10 个像素。保留现有基准图，4.4 暂未勾选。
- 新增的戴冠战普通出卡交互在 1100、850、600 像素宽度全部通过。已查看浅色、深色、125% 和 150% 字号的组件截图，核对模式切换、德雷克递补、纹章与后备行显示。
- 已逐项核对四份规格的 27 个场景，`openspec validate support-grand-battle-normal-attacks --strict` 通过。

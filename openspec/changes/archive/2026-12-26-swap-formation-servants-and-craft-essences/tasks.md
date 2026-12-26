# Tasks

## 1. 从者交换与拖动区域

- [x] 1.1 在 `ContentGrid` 同步改用两端交换预览和两端 ID 对调。更新 `ContentGrid.test.tsx`，断言将第 3 位同名助战拖到首位后的顺序为 3、2、1、4、5、6，另测跨前后排和整卡移到空位。复跑 Rust 编队重排用例，确认普通和戴冠战指令、装备与成员的对应关系。
- [x] 1.2 在 `ContentGridSlot` 分离头像起拖与整卡落点，排除卡片内按钮和礼装区。扩充 `stories/FormationCards.stories.tsx` 和 `.storybook/visual.spec.ts`，用真实指针验证拖动中间卡不顺移，取消、原位松手和区域外松手不发保存，点击与右键入口正常。

## 2. 礼装交换和持久化

- [x] 2.1 在 Rust `commands/projects/formation.rs` 和 `src/types/project.ts` 对齐 `swapCraftEssences`、`from`、`to` 及两端的 `slotId`、`position`。通过反序列化和编队测试验证同一成员不同格能区分，专属格、跨自有与助战、已关闭的冠位额外格不能被改写。
- [x] 2.2 实现自有礼装单格交换，保留普通位兼容字段和两种满破字段。用 `formation/tests.rs` 验证普通对普通、冠位内部、跨成员第 1 对第 3 格、普通对冠位及空位，重开后检查同 ID 不同档位、未记录档位和隐藏配置。
- [x] 2.3 实现冠位助战第 1、3 格整组对调。通过 Rust 测试验证 10 张对单张、多张对多张、移入空组及只有旧首选字段的存档。检查列表顺序、首选、缺项与两端满破要求，第 2 格、牵绊形态和普通助战配置保持原样。
- [x] 2.4 接入 `mutate_formation_at` 的一次提交路径。在编队测试中模拟写入失败，核对两端均保留原值，重试成功后只交换一次，指令文件、其他队伍与账号数据不变。
- [x] 2.5 在 `useProjects` 接入双端操作的队列和失败追踪，同步 `projectDevMock.ts`。用延迟回包、失败重试和切换队伍的测试确认按项目顺序保存、只更新原队伍且成功重试后可正常分享。

## 3. 礼装拖放与预览

- [x] 3.1 在 `ContentGridOverlays` 和 `ContentGridSlot` 注册逐格拖动区域，助战叠图共用一个起点。用组件测试确认普通自有和冠位第 1、3 格可接收交换，普通助战和专属格不独立拖放，空礼装位可接收装备。
- [x] 3.2 在 `ContentGrid` 按指针实际落点预览并提交单次交换。覆盖自有跨格、同卡交换、助战整组、无效落点、取消和保存失败。断言没有额外重排或弹窗，原添加、替换、管理、清除和键盘操作仍可用。
- [x] 3.3 更新编队卡片 Story 和 Playwright 用例，使用真实指针把叠放的多张助战礼装跨过第 2 格拖到第 3 格，再验证落在第 2 格时无交换。核对自有跨卡移入空格时只预览两端，以及松手后的数量、满破标识与成员位置。

## 4. 联合验收

- [x] 4.1 对照[编队编辑规格](specs/battle-project-editing/spec.md)验证换位、换装、保存重开和再次交换。用国服、日服目录样例检查缺项保留，在可用的 macOS Apple Silicon 和 Windows x64 环境核对明暗主题、窄窗和放大字号，记录未验证项。
- [x] 4.2 运行 `pnpm build`、`pnpm test:visual`（含 Storybook 构建）、`cargo test --manifest-path src-tauri/Cargo.toml` 和 `cd sidecar/cv-runtime && poetry run pytest`，记录结果并运行 `openspec validate swap-formation-servants-and-craft-essences --strict`。

## 验收记录

- 在 macOS Apple Silicon 上用 Chromium 验证了 1100 像素浅色窗口（100%）和 600 像素深色窗口（150%）。7 项新增指针测试通过。拖动头像时中间成员留在原位，拖动助战叠图经过专属格时整组移动，拖入空礼装位时从者保持原位。未在 Windows x64 或实体设备上验证。
- 组件测试用国服、日服目录样例验证了缺项占位和重新载入。Rust 测试覆盖保存重开、再次交换、同 ID 不同满破状态、旧版助战首选字段以及写入失败后重试。
- 在 `main` 的 `d94a4f87` 上集成后重跑验证。`pnpm build` 通过，前端 1109 项测试通过。`cargo test --manifest-path src-tauri/Cargo.toml` 通过 1581 项，忽略 13 项。`cd sidecar/cv-runtime && poetry run pytest` 通过 1498 项，跳过 7 项。
- `pnpm test:visual` 的 Storybook 构建成功，163 项通过，11 项截图比对失败，涉及项目栏、字体排版、指令卡准备目标和状态栏。在未改动的 `d94a4f87` 上单独重跑这 11 项，失败项及 Playwright 标出的差异像素位置、数量均一致。未更新基准图。
- 归档前 `openspec validate swap-formation-servants-and-craft-essences --strict` 通过。同步后 `openspec validate --specs` 和 `openspec validate battle-project-editing --type spec --strict` 通过。全库严格校验仅报告既有的 `battle-master-skills` 用途说明过短。

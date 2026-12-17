# Tasks

## 1. 核对和补齐规格

- [x] 1.1 核对战前校验计划与运行器，确认未指定的从者、普通礼装、冠位礼装和御主礼装各自跳过。运行 `cargo test --manifest-path src-tauri/Cargo.toml --offline --quiet runner::team_verification`，确认空位置、混合配置和三个冠位礼装位均留空的回归均通过。
- [x] 1.2 将留空规则记录为 `prebattle-formation-verification` 增量规格，并通过 `openspec validate skip-unconfigured-prebattle-slots --strict`。

## Workflow follow-up

- 将增量同步到正式规格并验证，再归档规格变更。

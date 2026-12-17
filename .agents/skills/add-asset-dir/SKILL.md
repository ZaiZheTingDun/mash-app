---
name: add-asset-dir
description: 将新的顶层目录纳入 Mash 资源包管理。需要让目录参与归档识别、安装、替换和清理时使用。嵌套目录和无关的应用内置资源不适用。
---

# 添加资源目录

将用户指定的顶层资源目录登记到 Mash 的资源包管理系统。

## 操作步骤

1. 将用户提供的名称视为单个顶层目录名。未提供时先询问。名称不能为空，不能为 `.` 或 `..`，也不能包含 `/` 或 `\\`。
2. 查看 `src-tauri/src/commands/assets.rs` 中当前的 `ASSET_DIRS`，不要依赖复制出来的列表。如果已包含该目录，保持原样并告知用户。
3. 将名称追加到 `ASSET_DIRS`，保留原有顺序和格式。这样 `install_asset_directories` 会识别并安装该目录，`cleanup_replaced_asset_trees` 会清理过期的 `.replaced-*` 目录树。
4. 搜索列举受管目录的测试和提示信息，更新受影响的预期。补充或调整回归测试，验证仅含新目录的归档可以导入，替换后遗留的旧目录也会被清理。
5. 加入 `ASSET_DIRS` 不会自动生成目录专属的统计或状态。检查是否需要单独的状态、计数、运行时路径解析或前端字段，仅按用户要求添加。相关位置包括
   - `AssetBundleImportResult` 和 `AssetDownloadInstallResult`
   - `asset_bundle_status_from_root` 和 `AssetBundleStatus`
   - `SelfCheckStatus` 和 `self_check_status_for_app`
   - `install_asset_directories` 中按目录记录信息的逻辑
   - 前端通信类型以及使用变更字段的代码
6. 保留工作区中的无关改动，检查 Rust 格式并运行测试。

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo test --manifest-path src-tauri/Cargo.toml
```

Rust 测试无法覆盖真实设备和实际资源包。若未验证其中任何一项，明确说明。

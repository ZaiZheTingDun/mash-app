# Tasks

## 1. Export chooser data

- [x] 1.1 Return ordered group sections from `list_exportable_configs` using the active profile's normalized catalog. Add Rust tests for saved group and team order, ungrouped teams, and export selection with a missing or unreadable catalog. Verify that an unreadable catalog produces a warning and leaves the available teams selectable.
- [x] 1.2 Update the TypeScript response type and frontend mocks. Verify the app builds against the grouped response and the development mock returns the same shape.

## 2. Grouped export dialog

- [x] 2.1 Render groups as a vertical, collapsible list that starts collapsed, with the group selection checkbox to the left of the heading and team rows inline. Add UI tests for saved ordering, default collapse, selection retention, and catalog warnings.
- [x] 2.2 Wire group, individual, and global checkboxes to one selection set. Test initial selection across groups, clearing all, selecting and clearing an entire group, the indeterminate state, and selection retention when groups are collapsed and expanded. Verify that Export submits only the selected IDs and is disabled for an empty selection.
- [x] 2.3 Review existing user and developer instructions for selecting teams to export. Update any affected guidance and verify the described controls and output format match the dialog.

## 3. Export compatibility

- [x] 3.1 Verify that IDs selected from multiple groups produce one ZIP containing exactly those teams and their instructions. Use the existing import preview to verify that it reads the package and lists the selected teams.
- [x] 3.2 Run `pnpm build`, `cargo test --manifest-path src-tauri/Cargo.toml`, and `poetry run pytest` from `sidecar/cv-runtime`. Record the results and any checks that could not be completed.

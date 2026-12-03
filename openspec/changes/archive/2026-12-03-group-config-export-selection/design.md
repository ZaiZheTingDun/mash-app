# Design

## Context

The export dialog calls `list_exportable_configs` for a flat list and submits selected team IDs to `export_configs`. Team Management already uses a per-profile catalog for group membership and order. The ZIP builder loads the selected teams and their instructions separately from the chooser. See [the proposal](proposal.md) and [the export spec](specs/team-config-export/spec.md) for the intended behavior.

## Goals / Non-Goals

Use the existing catalog as the source for the export chooser and keep each selection scoped to the open dialog. The design covers the chooser and its read response. The selected IDs continue through the existing export and import package contract.

## Decisions

### Build the ordered chooser data in Rust

Change `list_exportable_configs` to return ordered group sections with team IDs and names. Read the teams and their catalog for the invoking profile under the same project-store lock, then reuse catalog normalization for group membership and order. The Ungrouped section contains teams assigned there by normalization, including teams from older profiles without a saved catalog. A single response gives the dialog a consistent snapshot. The chooser only needs IDs and names, so battle instructions are loaded when building the export package.

### Keep group expansion and selection independent

Use the existing Team Selector as the visual reference: render groups vertically, start them all collapsed each time the dialog opens, put each group selection checkbox to the left of its heading, and expand or collapse team rows inline. Keep group expansion and the one set of selected team IDs as temporary dialog state. Derive each group checkbox from its membership and that set. Team, group, and global controls all update the same set, so folding a group does not reset its selections or write to the catalog.

### Export using the existing team IDs

Pass the selected IDs to `export_configs`. It resolves those IDs against the current profile, loads their instructions, and writes a single ZIP after the user picks a destination. Group membership is used to present the chooser. The existing ZIP schema and import flow already accept the resulting package, so this change requires no data migration.

## Risks / Trade-offs

- If the team list loads but the catalog is unreadable, show the available teams in a single section with a warning that their groups could not be loaded. This keeps export available and avoids writing to the catalog during a read.
- If a team is deleted while the chooser is open, keep the export command's existing missing-team error. Reopening the dialog loads a fresh selection list.

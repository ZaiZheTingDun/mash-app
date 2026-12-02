# Proposal

## Why

The export dialog in Settings under Team Management shows every team in a single list. Users who organize their teams into groups have to find and select each team individually to export a group.

## What Changes

- Show existing groups and an Ungrouped section as a vertical list that starts collapsed. Show each group's teams inline in the team catalog's saved order, with the same mode label used by the Team Selector.
- Put each group's selection checkbox to the left of its heading. Let users select or clear an entire group, then adjust the selection team by team. Show a partially selected group as indeterminate and retain selections when users collapse and expand groups.
- Keep the initial selection set to all teams and retain the global Select All control.
- Export the selected teams together in one ZIP using the existing package format so the current import flow can read it.

## Capabilities

### New Capabilities

- `team-config-export`: Browse and select teams by group when exporting a configuration package.

### Modified Capabilities

## Impact

The Team Management export dialog and the backend data it reads will use the existing team catalog to present groups and team order. The export package continues to contain team configurations and their instructions in the current format.

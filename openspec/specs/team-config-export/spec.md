# team-config-export Specification

## Purpose

Let users browse and select teams by their existing groups when exporting a portable configuration package.

## Requirements

### Requirement: Browse teams by group

The Export Teams dialog under Settings → Team Management SHALL show existing team groups and Ungrouped as a vertical list in saved catalog order. All groups SHALL start collapsed when the dialog opens. Each group SHALL be collapsible, with its teams shown inline beneath the heading while expanded. Team order SHALL match Team Management.

#### Scenario: Open the export dialog

- **GIVEN** Team Management has multiple groups with saved teams
- **WHEN** the user opens Export Teams
- **THEN** the group headings appear in their saved order and all start collapsed

#### Scenario: Expand a team group

- **GIVEN** a group is collapsed in the export dialog
- **WHEN** the user expands its heading
- **THEN** the group's teams appear inline in their saved order

#### Scenario: Collapse and expand a team group

- **GIVEN** a group is expanded in the export dialog
- **WHEN** the user collapses and then expands its heading
- **THEN** the group's teams are hidden and shown inline without changing their export selection

#### Scenario: Browse ungrouped teams

- **GIVEN** some teams have no assigned group
- **WHEN** the user expands Ungrouped in the export dialog
- **THEN** the team list shows the ungrouped teams in their saved order

### Requirement: Identify group and team selections

Each group selection checkbox SHALL appear to the left of its expand/collapse control. Every team row SHALL show the team name and its normal or advanced mode label.

#### Scenario: Identify selectable groups and teams

- **GIVEN** the export dialog shows saved groups and their teams
- **WHEN** the user inspects a group and its team rows
- **THEN** the group selection checkbox appears before the group heading
- **AND** each team row shows its name and mode

### Requirement: Select teams across groups

The export dialog SHALL allow users to select or clear all teams, all teams in a group, or an individual team. Selections SHALL persist when groups are collapsed or expanded. A nonempty group SHALL appear checked when all its teams are selected, unchecked when none are selected, and indeterminate when some are selected.

#### Scenario: Select a group and refine the selection

- **GIVEN** the user cleared the global Select All control and a group contains multiple teams
- **WHEN** the user selects that group and clears one of its teams
- **THEN** the other teams in that group remain selected and the group appears indeterminate
- **AND** teams in other groups remain unselected

#### Scenario: Collapse and reopen a group after changing a selection

- **GIVEN** the user selected some teams in a group
- **WHEN** the user collapses and expands that group
- **THEN** the group's individual selections and checkbox state are preserved

#### Scenario: Use the global Select All control

- **WHEN** the user opens the export dialog with available teams
- **THEN** all teams are selected initially, including teams outside the active group
- **AND** clearing the global Select All control clears every selection and disables Export until a team is selected

### Requirement: Export a compatible package

When the user confirms an export, the application SHALL write the selected teams and their instructions to a single ZIP in the existing configuration package format.

#### Scenario: Export teams selected across groups

- **GIVEN** the user selected teams from multiple groups and left some teams unselected
- **WHEN** the user chooses Export and confirms a destination folder
- **THEN** the application writes one ZIP containing the selected teams and their instructions
- **AND** the existing Import Teams flow can read the ZIP and list those teams for import

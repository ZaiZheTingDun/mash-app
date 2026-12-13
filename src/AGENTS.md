# Frontend

## UI Rules

- Use [MashSelect and MashSelect.Item](components/common/MashSelect.tsx) by default for single-value dropdowns. Supply a descriptive label and pass selection state and change handlers through to the component. Use `DropdownMenu` for menus of actions.
- Choose the Mash button for the action. Default to [SettingsResourceAction](features/settings/SettingsResourceRow.tsx) for compact setting-row actions, [AddRowTrigger](components/common/AddRowTrigger.tsx) for adding a row, and [TaskActionButton](components/common/TaskActionButton.tsx) or [TaskSecondaryActionButton](components/common/TaskSecondaryActionButton.tsx) for task controls. Use Radix `Button` or `IconButton` for other actions, preserving form submission, dialog behavior, and accessible names.
- Use [DiamondSwitch](components/common/DiamondSwitch.tsx) by default for an on/off setting. Use [FooterNote](components/common/FooterNote.tsx) for messages at the bottom of a page or section. Its default role is `note` for guidance. Use `status` for progress or success and `alert` for errors. Keep field-specific feedback with its control.
- Prefer Radix Themes components and props for other common UI, including `Card`, `Dialog`, `Tabs`, `TextField`, `Checkbox`, and layout primitives. Add custom CSS only when Radix cannot express the required shape or spacing.
- For selectable option cards, reuse `OptionCardRadioGroup` instead of hand-rolling a `RadioGroup` plus clickable card shell. `onSelect` is only for related state initialization; the component must still commit the selected `value` through `onValueChange`.
- For battle-page section titles, reuse `SectionHeading` instead of duplicating the `.battle-section-heading` wrapper.
- Use Mash color roles for shared UI and Radix scales for standard controls. Keep light and dark values in CSS variables. See [Design tokens](#design-tokens).
- Keep the FGO-inspired look abstract: restrained blue/gold/silver accents, translucent panels, fine grid or line details, and compact operational layouts. Avoid copying game UI literally or adding decorative effects that compete with the controls.
- Every custom surface, input, and button state must be checked in both light and dark mode. Avoid fixed white backgrounds unless the element is an image/art container that needs a neutral canvas.
- Preserve dense, task-focused layouts. Do not add marketing-style hero sections, nested cards, large decorative panels, or explanatory in-app text.
- User-facing text should stay Chinese. Icons should come from `@radix-ui/react-icons` when available.

## Design tokens

- [Color entrypoint](styles/color-tokens.css) loads [UI roles](styles/tokens/colors.css), [palettes](styles/tokens/palettes.css), [card colors](styles/tokens/cards.css) and [status colors](styles/tokens/status.css) before [Radix and legacy mappings](styles/theme/compatibility.css) and [page overrides](styles/theme/overrides.css). Keep this order.
- Use `--mash-color-card-arts` for Arts stripes and `--mash-color-state-selected` for selection. Radix `--blue-9` follows the active palette. Keep task stops, connection LEDs, log messages and game indicators independent, even when their colors coincide. General feedback roles such as `--mash-color-status-danger` belong to surfaces like FooterNote.
- [Typography](styles/typography.css) loads the [font stacks](styles/tokens/fonts.css) and [type scale](styles/tokens/typography.css). Use UI for controls, decorative for display text, numeric with tabular figures for counters, and the log or debug stack for the corresponding monospace output. Fixed `--mash-line-*` lengths and unitless `--mash-leading-*` ratios have different inheritance behavior.
- Use the shared text roles (micro, meta, caption, label, body, subtitle, heading and title) for common UI. Emphasize body text with `--mash-text-body-strong-weight`. Reserve numeric steps for specialized text such as counters.
- Set `--mash-font-scale` on the document root (default `1`, e.g. `1.25` for 125%). Mash sizes, absolute text lines and Radix text metrics already include this factor. Apply it once to any custom pixel length or entire fluid font size. Keep unitless line heights, icon dimensions and Radix `--scaling` independent. Check text in open menus, command cards and task actions when changing typography.
- For custom UI, use the [spacing](styles/tokens/spacing.css) scale for gaps and insets and the [radius](styles/tokens/radius.css) scale for corners. Numeric suffixes describe CSS pixels. Preserve Radix scales, fluid layouts, artwork, and optical offsets where they serve a different purpose.
- Keep shared [control dimensions](styles/tokens/sizing.css) aligned with their layout. Change a select and its settings column together. Check task and select widths across 600px and 850px. Component-specific overrides such as `AddRowTrigger.iconSize` remain supported.

## Conventions

- **State management**: React local state only (`useState`, `useEffect`, `useMemo`, `useCallback`). No external state libraries.
- **Components**: Functional components only. Shared primitives live under `src/components/`; larger feature-owned UI should live under `src/features/<feature>/` once it has a clear owner.
- **Types**: Shared interfaces live in `src/types/`. TS interfaces must stay aligned with Rust serde structs.
- **Styling**: Use `src/styles/index.css` as the single imported stylesheet entrypoint, split into feature-oriented CSS modules under `src/styles/`. Large feature styles should live in a subdirectory with an `index.css` aggregator (for example `src/styles/team/`). No Tailwind, CSS Modules, or styled-components.
- **FGO team member identity**: A team may contain the same servant once as an owned servant and once as a support servant. Team-related mutations must never identify members by `servantId` alone. Prefer slot/member-instance identity for operations such as update, remove, swap, ordering, and craft-essence changes; keep the support-servant flag as semantic metadata for validation, display, and support-specific behavior.

## Testing

Vitest + `@testing-library/react` + jsdom. Configured in [vite.config.ts](../vite.config.ts) under the `test` block (`include: ["src/**/__tests__/**/*.test.{ts,tsx}"]`). The shared setup (`src/test/setup.ts`) stubs `@tauri-apps/api/core` so `invoke()` resolves against an in-memory mock; component tests use `renderWithTheme` from `src/test/renderWithTheme.tsx` to mount inside a Radix `<Theme>`. **Test files live in a sibling `__tests__/` folder next to the feature or shared component code they cover** (e.g. `src/features/team/__tests__/ContentGrid.test.tsx` for `src/features/team/ContentGrid.tsx`) — never colocated alongside the component file.

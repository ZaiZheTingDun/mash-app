# Design

## Context

React uses `featureToggles.settingsDebug` to decide whether the settings navigation includes the debug page. Rust uses `cfg!(debug_assertions)` to decide whether the current build may load, save, and return non-default debug settings. The Beta release process already writes the same `-beta.<build number>` version to `src-tauri/tauri.conf.json` and the Cargo package manifest on both supported platforms.

## Goals

- Keep the front-end navigation and Rust settings policy aligned across development, Beta, and stable builds.
- Preserve the current profile-scoped `debug_settings.json` format and the existing commands and sidecar fields.

## Decisions

1. Use the existing release version to identify Beta. Feed the app version from the Tauri config to the front-end feature toggle at build time. In Rust, use the Cargo package version to recognize the same prerelease suffix. Both values come from the release metadata updater, so a separate CI flag could drift without adding information.
2. Extend the existing checks for `settingsDebug` and for Rust debug settings to permit Beta. Apply the Rust policy to loading, updating, and reading the settings through the current shared path. This makes the visible controls work through the existing persistence and automation paths. The separate CV debugging tools are outside this settings change.
3. Use `应用调试` as the navigation label and reuse the recipe from the threshold settings page for the warning. Render `FooterNote` with `settings-footer-note` inside `settings-with-footer`, below the settings panel. The existing layout places the note at the bottom with short content and lets it scroll with longer content.

## Risks / Trade-offs

- If Beta detection diverges across layers, a visible setting could revert to its default after a save. Verify both release channels against the versions that release preparation writes, and verify that a Beta setting reaches its existing consumer.
- Loading a profile without a debug-settings file should produce the same defaults as before. Cover a new profile and an existing profile with saved preferences.

## Migration Plan

Existing profile files can be read using the current fields and defaults. The change requires no data migration.

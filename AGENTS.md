# AGENTS.md

## Project Overview

**mash** is a desktop application built with **Tauri 2** (Rust backend) + **React 18** (TypeScript frontend) + **Vite 6**. It uses **pnpm** as the package manager (pinned version in `package.json`).

## Implementation Scope and Failure Handling

- Before implementing anything not covered by the requirements or plan, explain the proposed addition, its rationale, and its impact, and wait for user confirmation.
- Do not introduce unrequested prerequisites, blocking conditions, or limits. Necessary validation must have a clear basis.
- Distinguish confirmed unmet conditions from conditions that cannot be verified. Failed auxiliary checks, unrecognized formats, or transient errors should not directly block the main workflow; consider warnings, bounded retries, or a manual path instead.
- Tests should verify requirements and user-visible behavior, rather than merely lock in implementation choices. Completion reports must list any new restrictions, or explicitly state "None".

## Code Review Rules

- Establish production reachability before requesting a fix. Identify the supported entry point, trigger conditions, execution order, and observable impact. Check default settings, modal behavior, permissions, and state constraints that may prevent the scenario.
- State whether the issue was reproduced, established by a complete production call path, or remains unverified. For scenarios constructed in tests, establish that the same preconditions can occur through a supported production entry point to establish reachability. Defer unverified scenarios and exclude them from required fixes and merge blockers.
- For a new lock, early return, or disabled control, name the affected user action and the requirement or protocol that justifies the restriction. Use the narrowest scope and shortest duration needed, and describe any available retry or recovery path. Limit follow-up reviews to confirmed findings and regressions directly introduced by their fixes.

## Directory Structure

```
src/                              # React frontend
  main.tsx                        # Entry point, wraps app in Radix <Theme>
  App.tsx                         # Top-level layout, stage routing, servant loading
  styles/                         # CSS entrypoint and feature-oriented style modules/subdirectories
  components/common/              # Shared component primitives used across features
  features/                       # Feature-owned UI, helpers, and sibling __tests__ folders
  test/                           # Shared frontend test helpers (setup.ts, renderWithTheme.tsx)
  types/                          # Shared TypeScript interfaces
src-tauri/                        # Tauri / Rust backend
  src/
    main.rs                       # Thin entry: calls mash_lib::run()
    lib.rs                        # Tauri builder, managed state, plugin/menu setup, command registration
    commands/                     # Domain commands; larger domains use sibling subdirectories
      automation/                 # Battle/enhancement/CE/friend-point lifecycle commands
      catalog/                    # CE catalog, servant metadata, and skill helpers
      debug/                      # Session/capture plus battle/NP/support/enhancement diagnostics
      assets/, projects/, runtime/ # Download, persistence, and runtime-resolution helpers
    adb.rs                        # ADB device connection, tap, swipe
    screen.rs, screen/            # Sidecar client, protocol, CV DTOs, and operation groups
      operations/                 # Battle/support/enhancement/template-matching IPC
    runner/                       # Battle automation runner modules and shared tests
      actions/                    # Skill/action helper functions
      attack/                     # Selection, critical, NP, condition, and runtime modules
      grand/                      # Grand-class strategies and rule engine
      party/                      # Lineup, resolution, replay, and identity runtime
      support/                    # Support-selection runtime
    enhancement_runner/           # Servant-enhancement runtime helpers
    craft_essence_enhancement_runner/ # CE enhancement policy/material/runtime helpers
    touch/                        # Low-level touch event helpers
    resources/                    # Embedded catalog JSON used by Rust
  resources/                      # Bundled runtime assets (see resources/README.md)
    runtime-manifest.json         # Required external mash-cv artifact versions
    servers/{jp,cn,shared}/       # Per-server/shared CV config and PNG templates
    images/                       # Bundled UI/game-derived image assets
    scrcpy/                       # Pinned scrcpy-server.jar for realtime streaming
  capabilities/                   # Tauri permission capabilities
  tauri.conf.json                 # Tauri app configuration
  Cargo.toml                      # Rust dependencies
sidecar/cv-code/                  # App-bundled Python business code
  mash_cv/                        # Sidecar entry point (cv.py) and recognition packages
    protocol/, commands/          # JSON-line REPL, dispatch and handlers
    battle/, support/, team/      # Combat, support selection and party verification
    detection/, quests/, enhancement/ # Screen, quest and enhancement recognition
    core/, digits/, ocr/          # Session resources, image operations and text recognition
    streaming/, host/, tools/     # scrcpy, platform adapters and region CLI
  tests/                          # pytest suite + sample screenshots/templates
  build_code.py                   # Internal code candidate ZIP
sidecar/cv-runtime/               # Independently versioned native runtime
  models/                         # OCR models
  pyproject.toml, poetry.lock      # Shared locked Python environment
  runtime_launcher.py             # Frozen launcher for app-bundled code
  build_runtime.py                # Native PyInstaller builder
  tests/                          # Native build and frozen runtime checks
scripts/{macos,windows,shared}/   # Platform entry points and shared release helpers
```

## Tech Stack

| Layer             | Choice                                                |
| ----------------- | ----------------------------------------------------- |
| Desktop runtime   | Tauri 2                                               |
| Frontend          | React 18, TypeScript (strict mode)                    |
| Bundler           | Vite 6                                                |
| Package manager   | pnpm (pinned)                                         |
| UI framework      | Radix UI Themes + @radix-ui/react-icons               |
| Drag & drop       | @dnd-kit (core, sortable, utilities)                  |
| IPC bridge        | `invoke` from `@tauri-apps/api/core`                  |
| Persistence       | Rust file I/O to `app_data_dir()` (JSON files)        |
| Device control    | ADB (Android Debug Bridge)                            |
| Image recognition | Python sidecar (`mash-cv`) — OpenCV + NumPy + PyAV    |
| Device streaming  | scrcpy 2.7 server (pushed over ADB, decoded via PyAV) |

## Development Commands

```bash
pnpm install          # Install frontend dependencies
pnpm tauri dev        # Start Tauri dev mode (Vite + Rust hot reload)
pnpm tauri build      # Production build
pnpm dev              # Vite-only dev server (no Tauri shell)
pnpm lint             # Run ESLint
pnpm test             # Run the frontend Vitest suite (jsdom + RTL)
pnpm test:watch       # Watch-mode for the same suite
pnpm build            # Lint + type-check + Vitest + Vite build (in that order)
```

Backend Rust tests (run from repo root):

```bash
cargo test --manifest-path src-tauri/Cargo.toml    # Unit tests under #[cfg(test)]
```

Sidecar commands (run from `sidecar/cv-runtime/`):

```bash
poetry install --no-root    # Install locked Python deps
poetry run pytest           # Run business + runtime test suites
poetry run python build_runtime.py # Build the native runtime ZIP
python ../cv-code/build_code.py    # Build the internal code candidate ZIP
```

## Testing

Three independent test runners cover the three layers — none of them require an ADB device, scrcpy stream, or PyInstaller-bundled sidecar:

- **Frontend** — Vitest + `@testing-library/react` + jsdom. See `src/AGENTS.md` for setup and conventions.
- **Rust** — `cargo test` against sibling `tests.rs` modules and local `#[cfg(test)]` blocks. See `src-tauri/AGENTS.md` for conventions.
- **Python sidecar** — pytest under `sidecar/cv-code/tests/`. See `sidecar/cv-code/AGENTS.md` for conventions.

`pnpm build` runs `eslint . && tsc && vitest run && vite build` in order, so a broken test fails the production build (and therefore `pnpm tauri build`). Always run the layer-appropriate test command after edits. The Vite dev server runs on port **1420** with `strictPort: true`.

### Test-First Expectation

**Every change must consider tests.** Before opening a PR or marking a task done, ask:

1. **Does this change need a new test?** New behavior, new commands, new components, new serde shapes, new CV math, new edge cases — yes, write one. The seed suites in each layer are the templates to follow.
2. **Does this change break an existing test?** Run the relevant suite locally:
   - Frontend / TS edits → `pnpm test` (or `pnpm build` for full lint+types+test+build).
   - Rust edits in `src-tauri/` → `cargo test --manifest-path src-tauri/Cargo.toml`.
   - Python edits in `sidecar/` → `cd sidecar/cv-runtime && poetry run pytest`.
3. **Does this change cross layers?** (e.g. a new Tauri command, a new sidecar REPL verb, a new serde field.) Run **all three** suites; type alignment between Rust serde structs and TS interfaces is one of the easiest things to silently break.

The only acceptable reasons to skip writing a test are: (a) the change is purely cosmetic (CSS, Chinese copy, comment tweaks), (b) the surface is genuinely untestable without a live ADB device / scrcpy stream / PyInstaller bundle (document this in the PR), or (c) the change is a pure rename whose behaviour is already pinned by an existing test.

For visual adjustments, do not use a physical device for validation unless the user explicitly requests it.

## Architecture: Backend-Owned State

The Rust backend is the single source of truth for all application state. The frontend is a pure rendering layer.

- **All state lives in the backend.** Store, mutate, validate, and persist data in Rust. The frontend never independently creates, modifies, or derives authoritative state.
- **Frontend reads state via `invoke()`.** Components fetch the current state from Rust commands and render it. They do not cache or transform it into a separate local model.
- **User actions dispatch to the backend.** When the user interacts with the UI (click, drag, input), the frontend calls an `invoke()` command that performs the mutation in Rust, then re-fetches or receives the updated state to re-render.
- **No business logic in React.** Validation, defaults, computed values, and side effects belong in Rust. React components should contain only presentation logic (conditional rendering, formatting, layout).
- **React local state is only for transient UI concerns** — dialog open/close, input field drafts before submission, animation flags, hover/focus tracking. These are never persisted or shared across components via prop drilling as a substitute for backend state.

## CV Sidecar Architecture

Keep the `mash_cv/` package root for entry points. Route requests through `protocol/` and `commands/` to the owning recognition domain. Follow [the sidecar architecture rules](sidecar/cv-code/AGENTS.md#architecture) for dependency direction, session resources and test placement.

## Cross-Layer Conventions

- **JSON field naming**: camelCase on the wire — Rust structs use `#[serde(rename = "...")]` to match TypeScript field names.

See `src/AGENTS.md` for React/TypeScript conventions, `src-tauri/AGENTS.md` for Rust/Tauri conventions, and `sidecar/cv-code/AGENTS.md` for Python sidecar conventions.

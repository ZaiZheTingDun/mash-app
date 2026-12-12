# Python Sidecar (`mash-cv`)

## Architecture

Module paths in this section are relative to `sidecar/cv-code/mash_cv/`. Python dependencies are managed in `sidecar/cv-runtime/`.

- **Entry points.** Keep only `__init__.py`, `__main__.py` and `cv.py` as top-level Python files. Use `cv.py` to select the process mode, create the session and clean up on exit. Put CLI utilities in `tools/`, alongside `tools/region.py`.
- **Protocol.** Exchange one JSON object per line with Rust over stdin and stdout. Keep this I/O, request IDs, error translation and retry handshakes in `protocol/`. Register new commands explicitly in `protocol/dispatch.py`. Echo the optional request ID so Rust can discard late replies.
- **Commands.** In `commands/`, parse request fields, apply defaults, select the input frame, call the domain function and assemble the response. Keep image analysis and recognition thresholds in the domain module.
- **Recognition.** Place new recognition logic with its domain in `battle/`, `support/`, `team/`, `detection/`, `quests/` or `enhancement/`. Domain modules must not import `commands/`, `protocol/` or the process entry points. Share image operations through `core/` and use `digits/`, `ocr/` and `streaming/` for their respective services.
- **Session resources.** Let `CvSession` in `core/session.py` own per-session configuration, templates, caches, recognition modes, OCR, frame sources and diagnostics. Keep imports of `core.session` out of recognition domains. Pass only the resources each recognizer needs. Do not introduce mutable module globals for session state.

For example, `commands/battle.py` reads the `find_command_cards` request, `battle/presentation.py` handles frame timing and `battle/cards.py` recognizes a single frame.

## Platform and recognition conventions

- Keep runtime OS detection and native APIs inside `mash_cv/host/`. CV, OCR, and streaming code call `host.io` or `host.process` without branching on OS. Import only the needed submodule so process callers do not eagerly load image libraries. Build-time platform selection belongs in `../cv-runtime/build_runtime.py`; host-specific fixtures belong in tests.
- Templates are loaded by filename stem from `src-tauri/resources/servers/*/templates/`. Most are referenced via `cv.json`, but the battle-scene OCR set (`text_battle_label`, `digit_0`..`digit_9`) is looked up by name directly by `battle/scene.py` in `_read_battle_scene`, which anchors on the gold `BATTLE` label and splits the digits to its right into `(m, n)` by the largest x-gap.
- **Template resolution ≠ frame resolution.** The PNG templates shipped under `src-tauri/resources/servers/*/templates/` were almost all extracted from ~2K (2560×1440) captures, but the scrcpy stream from real emulators/devices comes in at 1080p (1920×1080) by default. Treat every template's pixel size as a normalized constant (`tw/w_source`, `th/h_source`), not a real pixel count: before calling `cv2.matchTemplate(frame, template, …)` from any new probe, resize the template to the expected normalized size in the *current frame's* pixel grid with `cv2.resize(template, (round(norm_w * w), round(norm_h * h)), interpolation=cv2.INTER_AREA)`. `_support_grand_badge_visible_near_buttons` is the canonical example; skipping the resize is how a 314-px-wide template silently stops matching against a 282-px ROI at 1080p and silently returns "miss" on every row.
- Support-list OCR target names are localized in Rust by `load_servant_metadata`. On CN, if a servant or Noble Phantasm entry in the installed `assets/catalogs/servants.json` has a non-empty `name_cn_server`, use that value before `name_cn` because the CN client may display server-renamed text.
- When adding new templates or changing screen detection behavior, mirror test fixtures under `sidecar/cv-code/tests/test_data/` and add a pytest case — the sidecar tests run entirely offline and are the fastest feedback loop for CV changes. Pin the resolution-independence of any new template probe by adding a downscaled (1920×1080) variant of the fixture inside the test, the way `test_grand_badge_visible_hits_on_1920x1080_downscale` does — the ~2K → 1080p path is the most common silent regression vector for CV code.
- Keep fixtures under `tests/test_data/`. Never make tests depend on the temporary `.screenshots/` directory.

## Test data

- Group screenshots by scene under `screenshots/`, for example `battle/cards/`, `battle/np/`, `battle_result/` and `quests/interlude/`. Share one copy across tests. Keep the existing specialized sets in `support/`, `stream/` and `tw/`.
- Use lower snake case for image names. Start with the server when known and useful, then the scene, distinguishing state or values and optional resolution. Examples include `cn_command_crit_100.jpg` and `jp_attack_clear_904.png`. Omit unknown details and preserve the original image bytes and format.
- Preserve `templates/` paths because each relative path without the extension is a template key. Integration case images in `cases.json` and replay paths in `tests/replay.py` are relative to `tests/test_data/`. When moving fixtures, check those references and the Windows runtime smoke test as well as direct pytest consumers.

## Testing

Place pytest cases under `sidecar/cv-code/tests/` in the matching domain or service directory. Use `integration/` for workflows spanning modules, `packaging/` for code archives and `architecture/` for structural checks. Tests run offline without an ADB device, a live scrcpy stream or a PyInstaller bundle.

Name test modules `test_<feature>.py` in lower snake case. Omit the old `test_cv_` prefix and avoid repeating the directory name when the feature is clear. Use `tests/paths.py` for fixture, source and resource paths so moving a test does not change what it reads. Share fixtures through `conftest.py` and image helpers through `cv_helpers.py`.

`tests/architecture/test_boundaries.py` checks test module names, the package root and direct imports in the six recognition domains. When adding a recognition domain, include it in `DOMAINS` there. `tests/architecture/test_host_boundary.py` checks platform-specific dependencies.

For a new recognizer, extend the closest domain suite or add a focused `test_<feature>.py`. Test the recognizer directly with fixtures. For example, use `tests/battle/test_cards.py` for card attributes and `tests/battle/test_card_presentation.py` for frame timing.

Cover session isolation and cleanup in `tests/core/test_session.py`. For new or changed commands, exercise `python -m mash_cv` as a subprocess in `tests/protocol/test_contract.py` or `tests/protocol/test_repl.py` to verify request defaults, response fields and errors.

Run from this directory with `poetry -P ../cv-runtime run pytest`, or run both business and native tooling tests with `cd ../cv-runtime && poetry run pytest`. OCR models live in `../cv-runtime/models/`; keep lightweight business classifiers under `mash_cv/assets/`.

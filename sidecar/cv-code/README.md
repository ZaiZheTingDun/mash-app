# mash-cv

OpenCV / OCR sidecar for Mash, including scrcpy video decoding through PyAV. It runs as a persistent process and exchanges one JSON object per line with the Rust backend over stdin/stdout.

## Setup

Requires Python 3.11–3.14 and Poetry. CI uses Python 3.12. Run these commands from `sidecar/cv-code/`:

```bash
poetry -P ../cv-runtime install --no-root
poetry -P ../cv-runtime run python -m mash_cv
```

The Tauri development build reads Python source from this directory, using the installed CV runtime and OCR models.

## Layout

| Path | Purpose |
| --- | --- |
| `mash_cv/cv.py` | Choose main or OCR worker mode, create a session and release resources on exit |
| `mash_cv/protocol/` | JSON lines, response IDs, retry decisions and command dispatch |
| `mash_cv/commands/` | Request defaults, frame selection and command-specific results |
| `mash_cv/core/` | Session resources, templates, configuration, geometry, matching, sampling and diagnostics |
| `mash_cv/detection/`, `mash_cv/quests/` | Screens, elements, rank-up quests and interludes |
| `mash_cv/enhancement/` | Item grids, levels and craft essence recognition |
| `mash_cv/battle/` | Battle counters, digit interpretation, command cards and codes, NP gauges and bond |
| `mash_cv/support/` | Anchors, row OCR, name pairing, skills, scores and craft essences |
| `mash_cv/team/` | Party slot verification and owned Grand Craft Essence recognition |
| `mash_cv/digits/` | Digit and sequence classifiers, recognition modes and shared region definitions |
| `mash_cv/ocr/` | Server selection, OCR worker lifecycle and client/worker protocol |
| `mash_cv/streaming/` | scrcpy startup, PyAV video decoding and touch control |
| `mash_cv/host/` | OS-specific I/O and process handling |
| `mash_cv/tools/region.py` | Template-region CLI |
| `tests/` | Offline tests and fixtures |
| `build_code.py` | Internal code candidate ZIP, using only the Python standard library |
| `../cv-runtime/` | Locked native dependencies, OCR models, launcher and runtime builder |
| `training/` | Digit classifier training and labeling tools |

## Protocol

Requests include a `cmd` and may include an `id`, which is echoed in responses. The Rust client uses IDs to discard stale replies. Keep stdout for protocol output and write diagnostics to stderr.

Example request and response:

```text
→ {"id":1,"cmd":"ping"}
← {"id":1,"ok":true,"recognitionDiagnosticsVersion":1}
```

Common commands:

| Command | Purpose |
| --- | --- |
| `load_templates` | Load PNGs from `dir`; `append` preserves existing templates and `keyPrefix` adds a namespace |
| `load_config` | Read `cv.json` from `path`; `merge` deep-merges it into the current config |
| `set_server` | Select the game server |
| `start_stream` / `stop_stream` | Manage the device video stream |
| `detect` | Classify the current frame or `imagePath` |
| `find_element` | Match `templateKey` in a normalized `region` |
| `find_element_by_name` | Look up an element by `screen` and `element` |
| `find_region` | Match a template loaded from `templatePath` |
| `read_battle_scene` | Read the battle counter; `debug: true` adds diagnostics |
| `find_noble_phantasms` | Read NP readiness |
| `quit` | Stop the process |

Regions use normalized `x`, `y`, `w`, `h` coordinates in `[0, 1]`. Template keys preserve the relative path without `.png`, for example `battle/button_attack` or `shared/screen_team_party`.

The [REPL](mash_cv/protocol/repl.py) reads requests and delegates to [dispatch](mash_cv/protocol/dispatch.py) and [command handlers](mash_cv/commands/). Rust request types and wrappers live in [screen/](../../src-tauri/src/screen/). A `start_stream` request with `confirmRetry` and an integer ID can receive an intermediate `retryReady` response. Before sending another command, the client replies with the same ID and a boolean `retry` to continue or cancel. The final stream response carries the original ID. Both `quit` and EOF close the session without a reply.

See [CV resources](../../src-tauri/resources/README.md), [battle-scene detection](../../docs/battle-scene-detection.md), and [NP readiness](../../docs/np-readiness-detection.md) for configuration and detection details.

## Region CLI

```bash
poetry -P ../cv-runtime run python -m mash_cv.tools.region --screenshot /path/to/screenshot.png --template /path/to/template.png --padding 0.02 --threshold 0.8
```

Outputs JSON with `found`, `score`, the normalized center `x` / `y`, matched `region` / `originalRegion`, and expanded `paddedRoi`. Use `--padding-x` and `--padding-y` to override padding per axis.

## Tests

```bash
poetry -P ../cv-runtime run pytest
```

Tests are grouped by domain and service. Run a whole directory with `poetry -P ../cv-runtime run pytest tests/battle/` or select a module such as `tests/battle/test_cards.py`. Cross-domain workflows live in `tests/integration/`, code archive tests in `tests/packaging/` and architecture checks in `tests/architecture/`.

Use [the shared paths](tests/paths.py) to locate fixtures under [tests/test_data/](tests/test_data/). Screenshots are grouped by scene, for example [battle cards](tests/test_data/screenshots/battle/cards/) and [interludes](tests/test_data/screenshots/quests/interlude/). The [integration cases](tests/test_data/cases.json) and [replay script](tests/replay.py) use paths relative to that data directory. Routine tests need no ADB device or running stream. Tests of packaged runtimes additionally require the built artifacts.

New template probes should include a 1920×1080 downscaled fixture to check resolution independence. See [sidecar conventions](AGENTS.md).

## Build

The app build stages `mash_cv/` into `src-tauri/resources/mash-cv-code/mash_cv/`.
Business code and lightweight classifier assets ship with the app. OCR models,
native dependencies and the launcher live in [cv-runtime](../cv-runtime/README.md)
and retain their per-platform runtime versions.

From this directory, build the internal compatibility-test candidate with:

```bash
python build_code.py
```

It writes `dist/mash-cv-code-v<appVersion>.zip`, using `[app].version` from
`versions.toml` or the candidate override `MASH_APP_VERSION`. The ZIP is used
for native-runtime compatibility checks and comparison with app resources;
it is not published independently. It requires no Poetry environment or
runtime build. See [distribution](../../docs/distribution.md) for publishing.

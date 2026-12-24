# Architecture and handover notes

For a new Claude Code session (or anyone) picking up this project. Read
this after `CLAUDE.md` and `docs/PLAN.md`. It explains how the code is put
together, how to test it, and the traps already found, so changes and
fixes are quick and safe.

Last updated 2026-12-16, part way through Phase 5. The short status and
next steps are in `CLAUDE.md` ("Status and next steps").

## 1. Where things stand

- Phases 0–4 are built: project files with automatic compile order and
  incremental builds, OSVVM/UVVM/Quartus library installs, a GUI to
  build/run with live output and problems, a waveform engine, and a full
  waveform viewer.
- Added since, on the user's requests: add/remove files, testbench list
  kept in sync, Run builds only what the testbench needs, Files/Hierarchy
  views, editor tabs, Output/Problems in a bottom panel, port arrows,
  dragging instances, bus-to-bits, analog display, go to declaration,
  Save image.
- **Phase 5 is in progress** (source, diagnostics, hierarchy) — see
  `docs/reference/prompt-plan.md`. Remaining: error-to-line,
  assert-to-waveform-time, external editor, source watching, diagnostics
  filters, waveform instance browser.
- Pending user checks for Phase 4: compare colours/values with Questa,
  and debug a real issue with the viewer.
- The user's process: each phase starts with research and a short design
  proposal (`docs/phaseN-design.md`) with questions; decisions go into
  `docs/PLAN.md`; then the phase is built in numbered steps. At the start
  of each step say briefly what you'll do; after each step run build,
  test and clippy, commit, and **wait for the user's OK**. Push only when
  asked. The user is an FPGA engineer, not a software engineer: explain
  in plain terms (hardware analogies help) and ask before big decisions.

## 2. Crates and what lives where

```
studio-core  shared types (no deps on other crates)
   ↑
  nvc        runs nvc as a subprocess, parses output, installs libraries
   ↑
 project     project.toml, scanner, compile order, incremental build, run testbench
 wave        waveform reading (wellen) and queries        ← only crate using wellen
   ↑
 app (GUI)   eframe/egui window          cli   headless command-line tool
```

Rules (from `CLAUDE.md`): GUI code only in `app`; every other crate is
testable without a GUI. NVC is GPL: only ever run it as a process.

### studio-core (`crates/core`)
| File | Holds |
|---|---|
| `time.rs` | `SimTime` (femtoseconds, `u64`), parse/display (`"15 ns"`). |
| `severity.rs`, `diagnostic.rs` | `Severity`, `Diagnostic`, `SimMessage`, `Location`. |
| `value.rs` | `Logic` (std_logic's 9 values), `Value` (Logic vector MSB-first / Text / Real). |
| `radix.rs` | `Radix`, `format_value`/`format_logic` (unknown-safe: `X5`, `?`), `default_radix` from VHDL type name, `format_vhdl_time`. |
| `parse.rs` | `parse_logic_value` — what the user typed (`A5`, `0x1F`, `-3`, `X`) → bits. Inverse of `radix.rs`. |
| `cancel.rs` | `CancelToken` (Stop flag), re-exported by `nvc`. |

### nvc (`crates/nvc`)
| File | Holds |
|---|---|
| `bundle.rs` | What our installer puts next to the program: nvc, compiled libraries, Tcllib. `library_dirs` lists every installed-library folder. |
| `locate.rs` | Find nvc (ours if installed with the installer, PATH, then `C:\Program Files\NVC`), check version ≥ 1.23.0. |
| `options.rs` | `NvcOptions` → argument lists per step (`-L`, `--map`, extra args). |
| `runner.rs` | `run_process(_with_env)`: spawn, stream lines from stdout/stderr via reader threads, cancel by killing. |
| `diagnostics.rs` / `sim_messages.rs` | Parsers: "full" style (analyse/elaborate) and "compact" style (run). |
| `steps.rs` | `Nvc::{analyse, elaborate, run}` → `StepReport`. |
| `format.rs` | Parsed output → text (CLI and GUI log). |
| `install.rs` | OSVVM/UVVM/Quartus install by running nvc's own `libexec/nvc/install-*.sh` with bash (see gotchas); `InstallOptions` (Tcllib, Quartus folder), `find_quartus`. |
| `tcllib.rs` | Tcllib for the OSVVM install: check whether Tcl has it, download our own copy (system `curl`, fixed version and checksum). |

### project (`crates/project`)
| File | Holds |
|---|---|
| `config.rs` | `ProjectConfig` (serde) = `project.toml` schema; checks with clear messages. |
| `files.rs` | Expand `files` globs per library, minus the `exclude` list. |
| `declaration.rs` | `find_declaration(project, plan, "top_tb.dut.sig")`: follow the hierarchy to the entity, then find the declaring line (port/signal/constant) by text in its entity and architecture files. |
| `hierarchy.rs` | `design_hierarchy(plan, top)`: tree of instances below a testbench, from the scanner's `instances` (label, parent entity, target). Architectures in separate files count; recursion is cut. |
| `highlight.rs` | Splits VHDL into coloured pieces (keywords, types, comments, literals, numbers) for the editor; never fails on half-typed text. |
| `edit.rs` | `remove_file`: edit project.toml in place with `toml_edit`, keeping comments. |
| `generics.rs` | `entity_generics`: an entity's generics with type and default, from its source text. |
| `run_tests.rs` | `run_test` (one testbench → `TestResult`), `run_tests` (build once, then each in turn), `summarise`. |
| `scanner.rs` | Token-based VHDL scanner: units defined, names referenced, instances (label + which architecture they're in). |
| `order.rs` | Dependency graph, topological compile order, cycle reporting. |
| `state.rs` | Content fingerprints in `build/build-state.toml`; what needs recompiling. |
| `build.rs` | `Project`, `plan_build`, `BuildPlan::limit_to` (only what a testbench needs; Run uses it), `run_build` (one nvc process per file), `run_testbench` (writes `build/waves/<tb>.fst`). |
| `new_project.rs` | "New project" from a folder of VHDL files. |

### wave (`crates/wave`)
| File | Holds |
|---|---|
| `waveform.rs` | `Waveform::open` (tree + change times), `load` (lazy per signal), `value_at`, `SignalView` (indexed changes). `ScopeId`/`SignalId`/`SignalInfo`. | Bits of buses: `bits(bus)`, ids marked by a high bit, changes derived lazily (`BitChanges`, cached behind a Mutex).
| `query.rs` | Viewer queries: `changes`, `summary` (per-pixel Quiet/One/Many), `next/prev_change`, `next/prev_equal`. Binary search everywhere. |
| `background.rs` | `open_in_background`, `load_in_background` (thread + channel, progress, Stop between signals). |
| `convert.rs` | wellen → our types; `value_matches` compares in place (fast search). |
| `examples/bench.rs` | Timing program (`cargo run --release -p wave --example bench`). |

### app (`crates/app`) — the GUI
Pattern: **logic in egui-free modules (tested), drawing in `ui.rs`,
`sidebar.rs`, `messages.rs`, `wave_ui.rs` and `editor_ui.rs`.** Background work never blocks the window.

| File | Holds |
|---|---|
| `main.rs` | Starts eframe. `app <project>` or `app <file.fst>`. |
| `state.rs` | `AppState`: project, nvc, jobs, session, `waves`; actions (open project, start job, poll, open waveform after a run). Owns the *waker* (egui `request_repaint`). |
| `worker.rs` | `Job` (Build / Run / RunAll / Install) on a thread; `WorkerMessage`s through a channel; `JobOutcome` (incl. `wave_file`). |
| `session.rs` | Output log, Problems list, progress line (from worker messages). |
| `settings_form.rs`, `settings_dialog.rs` | Testbench settings: the fields and their checks (no egui), and the dialog. |
| `recent.rs` | Recent projects list (saved via eframe storage). |
| `ui.rs` | The window's frame (`StudioApp`): toolbar, tabs, status bar, "nvc not found" banner, and where each panel goes. |
| `menus.rs` | The menu behind the menu button (project, waveform, add files). |
| `sidebar.rs` | The icon strip and the views it switches between: Files, Design, Signals, Tests, Libraries. |
| `messages.rs` | The bottom panel: Output, Problems and Test results; clicks on messages. |
| `theme.rs` | Fonts, sizes and colours of the dark and light themes (a test checks text contrast). |
| `icons.rs` | Line icons drawn on a 16 x 16 grid; toolbar buttons, sidebar buttons and tabs. |
| `editor.rs` | `Editors` / `OpenFile`: source files in tabs; modified?, save (keeps CRLF), non-UTF-8 → read-only, reload or warn when changed on disk, `find_next`. |
| `editor_ui.rs` | Draws file tabs and the editor (line numbers, highlighting via `project::highlight` in egui's `FrameCache`, find bar, Ctrl+S/Ctrl+F/F3) and the "save changes?" dialog for tabs and window close. |
| `wave_state.rs` | `WaveState`: open waveform, `list` of rows, selection, cursors, timeline, navigation (`step_edge`, `find_value`), tree search, layout autosave/reload/file watching. |
| `wave_list.rs` | `SignalList`: rows = signals, dividers, one-level groups; move/group/remove (single and multiple rows), drop targets. Tracks signals by id when moving several. |
| `timeline.rs` | Time↔pixel maths: zoom about a point, pan, fit, ruler ticks, pixel-precise time text. |
| `cursors.rs` | Two cursors + markers, snapping rule, drag targets, 1/Δ frequency text. |
| `wave_style.rs` | How values look (`Look`, `Level`), `Palette` (dark/light), per-signal `WaveColour`. |
| `layout.rs` | Wave view layout ↔ TOML (signals by path), capture/restore. |
| `history.rs` | Undo/redo for the wave list. Compares the list once per frame (`WaveState::track_edits`), so code that edits the list needs to do nothing. Versions name signals by path, so undo works across re-runs. |
| `shortcuts.rs` | Every keyboard shortcut outside the editor, in one table. Wave keys are ignored while a text field has the focus or a menu is open. |
| `row_layout.rs` | Row positions when rows differ in height (`index_at`, `position_at` for dragging). Every wave-view row calculation goes through it. |
| `png_export.rs` | `save_png`: RGBA pixels to a PNG file (for Save image...). |
| `analog.rs` | Value -> number (unsigned/two's complement/real) and number -> height (`Scale`) for the analog display. |
| `wave_ui.rs` | Draws the Waves tab: names/values columns, ruler, waves (per-pixel summary), cursors, menus, all mouse/keyboard handling. Also the signal tree + search (`signals_panel`, in the sidebar) and the cursor times (`cursor_bar`, in the status bar). |

### cli (`crates/cli`)
`cli run <files> --top tb`, `cli build [project] [--run tb] [--dry-run] [--force]`,
`cli install [package]`.

## 3. How the main flows work

**Build and run (GUI):** Run button → `AppState::start_job(Job::Run)` →
`RunningJob::start` spawns a thread running `worker::run_job` → it calls
`project::plan_build` / `run_build` / `run_testbench`, sending each
`BuildEvent` as a `WorkerMessage` and calling the waker → each frame
`AppState::poll` drains messages into `Session` → on `Finished`, the plan
is refreshed and, after a successful run, `open_run_waveform` reloads or
opens `build/waves/<tb>.fst` in the Waves tab.

**Waveform view:** `WaveState::open_with_layout` starts
`wave::open_in_background`; `poll` receives the `Waveform`, restores the
pending layout, and starts `load_in_background` for shown signals. Each
frame `wave_ui::wave_canvas` asks `Waveform::summary(id, visible, pixels)`
per visible row — cost depends on pixels, not on the number of changes
(21 M changes draw in ~1.6 ms in release).

**Layouts:** `Layout::capture(&WaveState)` / `restore`. Autosaved one
second after the last change (`WaveState::autosave`, called from
`AppState::poll`), on exit (`on_exit`), and before opening another file.
Project runs: `<project>/layouts/<tb>.toml`; other files:
`<file>.layout.toml`. `reload()` captures the layout in memory and reopens.

**Wakers:** egui only redraws when asked. Background threads call a
`Fn() + Send + Sync` waker (egui's `request_repaint`). Pass the current
waker explicitly to anything that starts background work (`open_with_layout`,
`reload`, `check_file`) — storing an old one broke tests once.

## 4. Testing

Always before saying something is done (from `CLAUDE.md`):

```
cargo build --workspace
cargo test --workspace --no-fail-fast        # NVC_REQUIRED=1 to forbid skipping
cargo clippy --workspace --all-targets -- -D warnings
```

- Tests that need nvc skip without it unless `NVC_REQUIRED=1` (CI sets
  it). OSVVM test skips unless OSVVM is installed (`OSVVM_REQUIRED=1`).
- `cargo test -p nvc --test real_install -- --ignored` runs a real OSVVM
  install (downloads).
- Fixtures: `tests/fixtures/nvc/` (parser output) and
  `tests/fixtures/waves/` (FST/VCD). Regenerate with
  `bash scripts/capture-nvc-fixtures.sh`; never hand-edit.
- Test designs: `tests/vhdl/` (see its README). `waves/resolution_tb.vhd`
  is checked against the IEEE 1164 resolution table.
- Realistic waveforms: `bash scripts/real-waveforms.sh` (UVVM UART demo,
  OSVVM AXI4 tests → `target/real-waves/`). Benchmark:
  `cargo run --release -p wave --example bench [-- --file x.fst]`.
- GUI: verify visually with `scripts/gui-test/` (screenshots + UI
  Automation + mouse); see its README. Clippy sometimes finishes too fast
  to have rechecked — `touch` a changed file and run it again.
- CI (GitHub Actions, Linux + Windows) reports failing tests as an
  annotation ("Failed tests") readable without admin access:
  `https://api.github.com/repos/yassinewa8/vhdl_simulator/check-runs/<job id>/annotations`.
  The anonymous API allows 60 requests/hour — don't poll often.

### Reliability check (2026-12-23)

Done without Questa, comparing with Python and known answers: language
rules (delta cycles, resolution, inertial delay, configurations, force...),
262,500 arithmetic results, 429 random RTL designs cycle by cycle (simulated values
and what the wave crate reads back), 713 builds of randomly edited
projects, SHA-256, Intel `dcfifo`/`altsyncram`/`lpm_mult`, and the OSVVM
AXI4 and UVVM UART testbenches. It found six problems, five of them listed
in section 5, all fixed with tests. Known and left alone: nvc's
`math_real.arctan` is accurate to about 8 digits.

## 5. Gotchas already found (don't rediscover them)

**Windows / tools**
- Never edit files with Windows PowerShell 5 `Get-Content`/`Set-Content`:
  it reads UTF-8 as the ANSI code page and garbles `−`, `…`, `→`. Use the
  edit tools or Python (`newline=""` to keep line endings).
- Bash heredocs for Python: backslashes get mangled (`\\` → `\`); put
  longer scripts in a file instead.
- `rm -rf "$VAR/..."` is blocked by a safety check; use literal paths.
- Git for Windows has `core.autocrlf=true`. `tests/fixtures/**` is
  `-text` in `.gitattributes`; `.gitignore` ignores `*.fst`/`*.vcd` except
  `tests/fixtures/waves/*`.

**nvc**
- nvc doesn't create a library's parent folder; create it first.
- `--std` must match between analyse and elaborate.
- `--map` to a non-existent folder warns; only map existing libraries.
- nvc finds `~/.nvc/lib` only via `HOME`, which Windows GUI programs
  don't have: builds pass `-L <USERPROFILE>/.nvc/lib` explicitly.
- `nvc --install` doesn't quote the script path on Windows (fails under
  `C:\Program Files`): we run `libexec/nvc/install-PKG.sh` with bash
  ourselves (Git for Windows' `bin\bash.exe` launcher, or MSYS2), set
  `NVC`, `TCLLIBPATH` (Tcllib for OSVVM, kept in
  `~/.cache/nvc-studio/tcllib`; `install_package` returns `NoTcllib` if
  Tcl can't find it, and the app offers the download), and `core.autocrlf=false` via
  `GIT_CONFIG_*` (UVVM's scripts break on CRLF file names), and
  `QUARTUS_ROOTDIR` for Quartus (whose script splits paths at spaces, so
  those are refused up front).
- nvc writes the source path unquoted into waveforms: a space in it makes
  the **VCD** unreadable (FST is fine). OSVVM's `SetSaveWaves` also breaks
  on spaces in the output path.
- OSVVM's `EndOfTestReports` needs OSVVM's Tcl flow; use `ReportAlerts`.
- Enums, booleans and `time` arrive in waveforms as text (enum names
  lower case; time zero as `"0 HR"`).

**Rust / cross-platform**
- `join_paths` with `C:` fails on Linux (`:` is the PATH separator), and
  `bin/..` only resolves on Linux if `bin` exists — take parents directly.
  CI on Linux catches these; run with `--no-fail-fast`.

**egui 0.36**
- Panels: `egui::Panel::left/top/bottom(id).show(ui, …)`; app entry is
  `App::ui`. Ctrl+scroll arrives as `zoom_delta()`.
- The default font lacks some symbols (●, ✕, ▼): use other characters or
  paint shapes (group triangles are painted).
- `ui.dnd_drag_source` swallows clicks on its contents; for an item that
  is both double-clickable and draggable use
  `response.interact(Sense::click_and_drag())` + `dnd_set_drag_payload`.
- Menus: call `ui.close()` after an action.

- `toml_edit` stores the spaces/comments *before* an array item with that
  item, so a comment after `"a.vhd",` belongs to the next item. Removing an
  item must hand its prefix on (`edit.rs::remove_keeping_comments`).

- egui may run a frame's UI twice (multi-pass layout, up to 2 passes),
  and both passes see the same key presses. Anything a key press *does*
  (not just draws) must happen once per frame: Find checks
  `cumulative_frame_nr`.
- A key that moves focus is still in the input for the widget that gets
  focus. Enter in the find field selected a match in the editor, then the
  same Enter replaced it with a line break. Consume such keys
  (`consume_key`).
- Test VHDL files are checked out with CRLF on Windows (git autocrlf), so
  tests reading saved files must not assume `
`.

- egui's built-in text font has no `→ ← ●`; emoji (`➡ ⬅ ↔`) and `▶ •`
  work. Check new symbols with a screenshot.
- nvc simulations running at the same time share scratch files in the
  temporary folder and disturb each other: `fstWriterCreate failed`, a
  crash, or success with a damaged waveform. `Nvc::run` therefore gives
  each run a temporary folder of its own (`run_temp_dir.rs`).
- nvc merges ports with the signals connected to them, and then records
  the **whole bus** for an input port connected to part of it
  (`port map (data(0))`). We always elaborate with `--no-collapse`.
- nvc never removes a unit from a library, so code whose source is deleted
  or renamed would still run. `build-state.toml` lists what each library
  holds, and a library with leftovers is rebuilt (`outdated_libraries`).
- A library must exist before a file says `library x;`, so a build creates
  all project libraries first (`nvc --init`).
- nvc refuses `--map=work:...`; a project library called `work` is not
  mapped for the others (they can't refer to it anyway).
- nvc 1.23 `-i` (Tcl shell, commands on stdin): `run [T]`, `restart`,
  `examine /path`, `force`, `find`, `describe`, `exit` work; there is no
  `add wave` and `--wave` is rejected, so no waveform from the shell.

- Opening a waveform saves a `<file>.layout.toml` next to it once you add
  signals. GUI checks on fixtures must use copies (one slipped into a
  commit once); `.gitignore` now blocks them in `tests/fixtures`.

- Mouse and drawing behaviour can be tested without a window: see
  `Window` in the tests of `wave_ui.rs`, which feeds exact events to
  `Context::run_ui` and draws the real Waves tab. Clear
  `output.textures_delta` or egui panics when it's dropped.
- Mouse messages posted to the window (`PostMessage`) work for clicks if
  move, down and up are sent back to back, but not for the wheel: Windows
  says the pointer left the window, as the real mouse is elsewhere.

- egui screenshots (`ViewportCommand::Screenshot`) arrive as
  `Event::Screenshot` in a *later* frame; request repaints until then or an
  idle window never gets it.

### Installer (`scripts/installer/`)

- `build-installer.sh` collects everything in `target/installer/stage`
  (one folder per tick box) and runs Inno Setup on `nvc-studio.iss`;
  `check-installer.sh` tries the result with an empty PATH and home folder.
- Versions and checksums are in `versions.env`; `fetch-tools.sh` downloads
  the tools and unpacks nvc without installing it. `release.yml` runs the
  same scripts on GitHub.
- nvc's OSVVM script has the OSVVM version written into it;
  `compile_osvvm` puts our version where that script looks. Compiled libraries only suit the nvc
  that made them, so they are always recompiled.
- OSVVM stores the folder it was compiled in; `OsvvmScriptSettingsPkg_local.vhd`
  (an override OSVVM itself supports) keeps the packager's path out. nvc
  packs strings, so searching the library files for a path finds nothing
  even when it's there: print `OSVVM_HOME_DIRECTORY` instead.
- Rust programs contain source paths, so the script shortens them
  (`--remap-path-prefix`), and link the C runtime in (`crt-static`):
  otherwise they don't start on a PC without Microsoft's runtime.
- The Tcllib inside nvc's own folder is for Tcl 9 only; Git's `tclsh` is
  8.6, hence our separate copy.
- OSVVM's `EndOfTestReports` needs the folder `OsvvmTemp_NVC` where the
  simulation runs; `run_testbench` creates it if the testbench uses OSVVM.
- The setup file isn't signed, so Windows shows an "unknown publisher"
  warning.

## 6. Ideas and loose ends noted along the way

- Batch consecutive same-library files into one nvc analyse call (speed).
- CI could install Tcl/Tcllib and OSVVM to run the OSVVM test.
- The user may want the wave palette closer to Questa's.
- `actions/checkout@v4` warns about Node 20 retirement; bump to v5.
- Possible later: report nvc's unquoted-path issues upstream.

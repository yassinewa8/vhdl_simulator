# CLAUDE.md

A desktop GUI and waveform viewer for the NVC VHDL simulator, written in Rust
(eframe/egui). Read `docs/PLAN.md` and `docs/ARCHITECTURE.md` (code map,
testing, known gotchas) at the start of every session.

## About the user

An FPGA engineer who knows VHDL and simulators deeply but is not an
experienced software engineer. Explain architectural decisions in plain
terms (hardware analogies help) and ask before making big ones. Record
agreed decisions in the "Decisions" section of `docs/PLAN.md`.

## Rules

1. **NVC is GPLv3. Only ever run it as a subprocess.** Never link libnvc and
   never copy NVC source into this repo. Exchange data only through
   command-line arguments, stdout/stderr, and files NVC writes (waveforms,
   compiled libraries).
2. **Check the licence of every new crate dependency** before adding it. Tell
   the user before adding anything that isn't MIT, Apache-2.0, BSD or
   MPL-2.0 (flag GPL/LGPL/AGPL/EUPL especially). Note the licence next to the
   dependency in the root `Cargo.toml`.
3. **GUI code lives only in `crates/app`.** All other crates must be testable
   without a GUI and must not depend on egui/eframe. Keep logic out of the
   app crate where possible so it can be tested.
4. **Every feature gets tests.** Before saying a task is done, run all three
   and make sure they pass with no warnings:
   ```
   cargo build --workspace
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   ```
5. **Prefer simple, readable code over clever code.** The user needs to be
   able to follow it. Short functions, descriptive names, comments that
   explain *why*.

## Workspace layout

| Crate (folder)     | Package name  | Purpose |
|--------------------|---------------|---------|
| `crates/core`      | `studio-core` | Shared types: diagnostics, time values, signal values. Named `studio-core` because `core` clashes with Rust's built-in library. |
| `crates/nvc`       | `nvc`         | Runs `nvc` as a subprocess and parses its output. |
| `crates/project`   | `project`     | Project file loading/saving and build orchestration. |
| `crates/wave`      | `wave`        | Waveform loading and querying. No GUI code. |
| `crates/app`       | `app`         | Desktop GUI (eframe/egui). |
| `crates/cli`       | `cli`         | Headless command-line tool reusing `project` + `nvc`. |

Shared dependency versions go in `[workspace.dependencies]` in the root
`Cargo.toml`; crates refer to them with `name.workspace = true`.

Small VHDL test designs live in `tests/vhdl/`. Real NVC output used by the
parser tests lives in `tests/fixtures/nvc/`; regenerate it with
`bash scripts/capture-nvc-fixtures.sh` (never hand-edit fixtures). What NVC's
command line and output look like is recorded in `docs/nvc-cli-notes.md`.

## Notes

- The installer bundles the `nvc` binary: always ship its licence text and
  exact source alongside it, as a separate executable.
- Interactive debugging via a plugin loaded into the NVC process (VHPI) is a
  licensing grey area. Don't build it without the user's explicit go-ahead.

## Status and next steps (updated 2026-12-22)

The full decision log is in `docs/PLAN.md` ("Decisions"); the code map,
testing and gotchas are in `docs/ARCHITECTURE.md`. This is the summary.

### What works today

- **Projects:** `project.toml` with libraries (file patterns plus an
  `exclude` list) and testbenches; automatic compile order from our own
  VHDL scanner; incremental builds. In the GUI: New/Open project, add files
  (right-click a library), remove files (right-click a file), all edited in
  place with `toml_edit` so the user's comments survive. The testbench list
  follows the files (`*_tb`/`tb_*` entities are added and removed with
  them).
- **Build and run:** Build compiles everything; ▶ Run (toolbar, or
  right-click a testbench file / the top of the Hierarchy tree) compiles
  only what that testbench needs, so broken unrelated files don't block
  it. Live Output and a Problems list sit in a bottom panel.
- **Workflow:** click an error to open its line, a simulation message to
  show its time in that testbench's waves; Run all with a Test results
  table; testbench settings (generics read from the source, stop time,
  waves, nvc options) saved to project.toml keeping comments.
- **Libraries menu:** installs OSVVM, UVVM and Intel/Altera Quartus vendor
  libraries with nvc's own `install-*.sh` scripts (run with bash).
- **Left panel:** Files (by library) or Hierarchy (testbench on top, the
  instances it uses below, worked out from the sources).
- **Editor tabs:** double-click a file to edit it: VHDL highlighting,
  find, save, CRLF kept, warnings when the file changes on disk.
- **Waves tab:** signal tree with port arrows (➡ in, ⬅ out, ↔ inout),
  drag signals, several signals or whole instances onto the waves; zoom,
  pan, two cursors, markers, edge snapping, find value, radix, colour,
  rename, groups, dividers; expand buses into bits; analog display for
  buses and reals; go to declaration (right-click a signal); Save image
  (PNG); memories and other arrays (up to 1024 elements unless the
  testbench's settings say otherwise), added as a group; layouts saved per testbench and restored after re-runs.
- **CLI** (`cli`): `build` (with `--run TESTBENCH`), `run`, `install`.

### Decisions that shape future work

- nvc 1.23.0 is the minimum and the version the fixtures come from.
- Step-wise simulation (run 100 ns, continue, pause) was built and then
  removed (commit bbe0a50, reverted in 2a906ef). nvc 1.23's interactive
  shell (`nvc -i`) can step time but can't record waveforms, so "continue"
  meant re-simulating from 0, and the user only wants a genuine
  ModelSim-style continue/pause. Revisit if nvc's shell gains waveform
  output; the VHPI route needs the user's approval (see Notes).
- The Windows installer (`scripts/installer/`) contains nvc as a separate
  program with its licence and exact source, and OSVVM/UVVM ready-compiled
  as tick boxes. GitHub makes it when a `v*` tag is pushed, as a draft
  release (`release.yml`; steps in `README.md`); versions are in
  `scripts/installer/versions.env`. Tag only when the user asks.
- Highlighting and go-to-declaration read the source text (our scanner),
  not a full VHDL parser.

### GUI rebuild (done, merged into `main` 2026-12)

The window was rebuilt to match `mockup/index.html`; see the last
decisions in `docs/PLAN.md`. "Left panel", "Libraries menu" and
"Hierarchy" above are now the sidebar's Files, Libraries and Design views.

### Next steps (the user picks; suggested order)

1. `cli test` with JUnit XML (`project::run_tests` does the running).
2. Open in external editor; rebuild when files change; filter Problems.
3. Code coverage (nvc can collect it) and a memory table view.
4. Phase 6 (command layer, console, Tcl `.do` compatibility).
- The user's Questa licence has expired, so there is no Questa to compare
  with. Instead the simulator was checked against Python models on
  2026-12-23 (see "Reliability check" in `docs/ARCHITECTURE.md`).

### Setting up on a new machine

- Rust: install rustup; `rust-toolchain.toml` pins the version (1.99.0
  with clippy and rustfmt) and is picked up automatically.
- nvc 1.23.0: Windows installer from https://github.com/nickg/nvc/releases
  (the app finds it on PATH or in `C:\Program Files\NVC`). Tests that need
  nvc are skipped without it unless `NVC_REQUIRED=1` is set (CI sets it).
- Git for Windows: needed for the library installs (bash and git).
- OSVVM install only: Tcllib. The app offers to download it (or
  `cli install osvvm --get-tcllib`) into `~/.cache/nvc-studio/tcllib`.
- Quartus libraries: a Quartus install, e.g. `C:\altera_lite\25.1std`
  (path without spaces).
- Run the app: `cargo run -p app` (or `cargo run -p app -- path\to\project`).

### Working with the user

- Big requests become numbered steps: announce each step, build, test,
  clippy, try it in the running app, commit, then report. Push only when
  asked. Explain limitations before building, not after.
- Check GUI changes by driving the real app with `scripts/gui-test/`
  (screenshots, mouse, UI Automation). Warn before moving the mouse. Use
  copies of fixtures and test projects: the app writes
  `<waveform>.layout.toml` next to any waveform it opens. Don't take
  full-desktop screenshots (they show the user's own files).
- Never edit files with PowerShell `Get-Content`/`Set-Content` (they
  garble UTF-8); for multi-line edits write a Python script in the
  scratchpad.

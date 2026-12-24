# Plan

What NVC Studio does today, what may come next, and why things are the way
they are. Updated 2026-12-24, after version 0.1.0 (the base version: the
installer was tried on a second PC and worked).

- [What works today](#what-works-today)
- [Known limits](#known-limits)
- [Future work](#future-work)
- [The original phases](#the-original-phases)
- [Decisions](#decisions)

When a feature is finished, move it from "Future work" to "What works
today" and add any decision at the bottom.

## What works today

**Installing**
- One Windows installer with nvc inside; no administrator needed. OSVVM and
  UVVM are tick boxes and work straight away.
- Intel/Altera Quartus libraries, compiled from the user's own Quartus.
- GitHub tests everything and makes the installer when a version is tagged.

**Projects and building**
- Libraries, files and testbenches in a readable `project.toml`; files are
  added and removed in the app.
- Automatic compile order; only what changed is compiled again.
- Run compiles only what that testbench needs. Run all runs every testbench
  and shows a results table.
- Settings per testbench: generics, stop time, waves, array size, nvc options.

**Finding problems**
- Click an error to open its line; click a simulation message to go to its
  time in the waves.
- Editor tabs with VHDL highlighting, find and save.
- Design view: each testbench with the instances below it.

**Waves**
- Signals, ports with direction, buses, enums, integers, reals, arrays and
  memories.
- Records, with full names (`packet.header.id`); dragging one brings
  everything inside it as a group.
- Zoom, pan, two cursors, markers, edge snapping, find value.
- Radix, colours, renaming, groups, dividers, bus bits, analog display,
  undo/redo.
- Go to declaration, save as PNG, layouts kept for each testbench.

**Command line** (`cli`)
- `build` (with `--run TESTBENCH`), `run` and `install`.

## Known limits

- **The app handles VHDL only.** nvc itself has some Verilog support: a
  one-line Verilog module inside a VHDL testbench ran correctly
  (2026-12-24). How much real Verilog it accepts hasn't been tested, so
  vendor IP that comes only as Verilog may not work.
- **Encrypted vendor IP** hasn't been tried and isn't expected to work: the
  vendors encrypt it for the simulators they support.
- **Record ports have no direction arrow:** nvc doesn't record the
  direction for the fields of a record.
- **Arrays of records** are dragged in one element at a time (`queue(0)`,
  `queue(1)`), not as a whole.
- **Multidimensional arrays** (`array (0 to 1, 0 to 2) of ...`) simulate, but
  nvc can't record them. Arrays of arrays are fine.
- **Big memories** are recorded up to 1024 elements unless the testbench's
  settings say otherwise, because nvc gets slow beyond that.
- **No pause and continue** in the middle of a simulation: nvc can't do that
  while recording waves.
- **Not tried:** gate-level simulation with timing (SDF), and very large
  designs.
- The installer is for Windows only and isn't signed, so Windows shows an
  "unknown publisher" warning.

## Future work

Ideas, not promises: the user picks what comes next. The order within each
list is a suggestion. Size: S = small, M = a few steps, L = a project of its
own.

### Next: everyday use

| Feature | What it gives | Size |
|---------|---------------|------|
| Filter Problems | Show only errors, or only messages containing some text | S |
| Rebuild when files change | Notices a save in another editor and offers (or does) a rebuild and re-run | M |
| Open in external editor | Opens VS Code, Notepad++ etc. at the right line | S |

### More vendor libraries

| Feature | What it gives | Size |
|---------|---------------|------|
| AMD/Xilinx Vivado | `unisim`, `unimacro` and `unifast` primitives, compiled from the user's Vivado like Quartus is today | M |
| Xilinx XPM | The XPM FIFOs, memories and clock crossings, from the open-source VHDL version (`xpm_vhdl`) that nvc's script downloads. Check its licence first | S, after Vivado |
| Microchip Libero | nvc's script covers only the old Axcelerator family. PolarFire, SmartFusion 2 etc. need a script of our own, if Libero has readable VHDL models for them | Unknown until checked against a real Libero |
| VUnit | A third verification library; nvc has a script for it | S |

nvc already has install scripts for Vivado, XPM, Libero (partly), ISE,
iCEcube2, FMF and VUnit; none has been tried with the app yet. Each vendor needs a
PC with that vendor's tool for testing. The libraries are never shipped in
the installer: they belong to the vendors.

### Verification

| Feature | What it gives | Size |
|---------|---------------|------|
| Code coverage | Which lines and branches the tests reached, shown in the editor. nvc collects it already | M |
| `cli test` with JUnit XML | All testbenches from a script or GitHub, with a results file other tools read | S |
| Memory table | A memory's contents as a table at the cursor's time | M |

### Bigger or later

| Feature | What it gives | Size |
|---------|---------------|------|
| Console and Tcl `.do` scripts | Typed commands, and simple ModelSim/Questa scripts run as they are | L |
| Genuine pause and continue | ModelSim-style stepping. Needs nvc's shell to record waves, or a VHPI plugin (licensing question: only with the user's go-ahead) | L |
| Verilog / mixed language | Would open up more vendor IP. nvc runs a tiny Verilog module; first try it on real vendor files, then teach the app about `.v` files | Unknown |
| Settings window | Wave colours, shortcuts, external editor | M |
| Example project and first-run help | Something to run straight after installing | S |
| Linux installer | The app is already tested on Linux, but not packaged | M |
| Signed installer | No "unknown publisher" warning; needs a paid certificate | S |

### To decide

- The licence of our own code, before sharing or selling it.
- The final name ("NVC Studio" is a placeholder).

## The original phases

The plan the project started with; its prompts and checklists are in
[reference/prompt-plan.md](reference/prompt-plan.md) (kept as history).

| Phase | Goal | Status |
|-------|------|--------|
| 0 | Project setup | Done |
| 1 | Run nvc and read its output | Done |
| 2 | Projects, compile order, libraries | Done |
| 3 | Waveform engine | Done |
| 4 | Waveform viewer | Done. Checked against Python models instead of Questa (licence expired) |
| 5 | Source, problems, hierarchy | Done except: external editor, noticing changed files, filters |
| 6 | Command layer, console, Tcl, `cli test`, settings | Not started, except `cli build` |
| 7 | Installer and performance | Windows installer and releases done; first-run help, Linux and a speed review not started |
| Later | Interactive debugging, coverage | Not started |

## Decisions

Append new decisions at the bottom: date, what was decided, and why.

- **2026-10-08: Rust + eframe/egui.** Fast custom painting for the waveform
  canvas, a single self-contained binary, and memory safety. (From the plan.)
- **2026-10-08: The shared-types crate's package name is `studio-core`**
  (folder `crates/core`). Rust already has a built-in library called `core`,
  and reusing the name causes confusing errors.
- **2026-10-08: Licence for our own code is undecided.** Revisit before
  publishing or selling. Dependency licences are still checked per CLAUDE.md.
- **2026-10-08: eframe 0.36 with its default renderer (wgpu: DirectX 12 /
  Vulkan / Metal).** Using the default is the simplest option. The OpenGL
  renderer (glow) is the fallback if wgpu misbehaves on some machine.
- **2026-10-08: Rust edition 2024, toolchain pinned in
  `rust-toolchain.toml`** so local builds and CI use the same compiler.
- **2026-10-09: NVC message styles: full for analyse/elaborate, compact for
  run.** Full style keeps hints like "did you mean A?"; compact style points
  report/assert messages at the actual statement line rather than the
  process. Details in `docs/nvc-cli-notes.md`.
- **2026-10-09: Minimum NVC version 1.23.0**, the only version whose output
  format has been checked. Older versions get a clear "please upgrade" error.
- **2026-10-09: Each nvc step runs as its own process** (not one chained
  `-a ... -e ... -r` call), so each has its own exit code, timing and parser.
- **2026-10-09: `clap` for command-line parsing** (MIT OR Apache-2.0). Pays
  off when `cli build`, `cli test` and `cli do` arrive in Phase 6.
- **2026-10-09: CI installs real NVC** (from its GitHub releases) on Linux
  and Windows. End-to-end tests skip locally when nvc is missing, but fail
  in CI (`NVC_REQUIRED=1`) so they can't be skipped by accident.
- **2026-10-09: Parser fixtures are real captured output** in
  `tests/fixtures/nvc/`, regenerated with `scripts/capture-nvc-fixtures.sh`
  after an NVC upgrade; `git diff` then shows any format change.
- **2026-10-10: Compile order comes from our own small VHDL scanner**, not
  the `vhdl_lang` crate. `nvc --print-deps` only works on files that are
  already analysed, so it can't order a first build. The scanner still finds
  units in files with syntax errors (so NVC reports the real error), adds no
  dependency, and is easy to read. `vhdl_lang` (MPL-2.0) can still be
  adopted in Phase 5 for go-to-declaration. Details in
  `docs/phase2-design.md`.
- **2026-10-10: `project.toml` schema accepted as proposed** in
  `docs/phase2-design.md`: `[project]` (name, standard, output_dir,
  analyse_args), `[[library]]` with files/globs, `[external]` search paths
  and maps, `[[testbench]]` entries. Build state (content fingerprints)
  lives in `<output_dir>/build-state.toml`.
- **2026-10-10: OSVVM/UVVM are installed with `nvc --install`**, run as a
  subprocess like every other nvc call. Tested for real with
  `nvc --install osvvm` on the development machine.
- **2026-10-10: `cli build` added in Phase 2**, so compile order can be
  tried on real projects before the GUI exists. Phase 6 then only adds
  `cli test` and `cli do`.
- **2026-10-10: Builds analyse one file per nvc process.** Gives each file
  its own pass/fail and exact incremental tracking. nvc starts fast (~20
  files in about 0.2 s here); batching runs of same-library files into one
  call is a possible later speed-up for big projects.
- **2026-10-10: A failed file doesn't stop the whole build.** Files that
  need it (directly or indirectly) are skipped; independent files are still
  compiled, so every real error is reported in one build.
- **2026-10-10: Libraries are installed by running nvc's own install
  scripts with bash, not `nvc --install`.** nvc 1.23.0 doesn't quote the
  script path on Windows, so `--install` fails whenever nvc is in
  `C:\Program Files`. Running the same script ourselves (a subprocess, as
  with nvc itself; nothing copied) works around it. bash is found
  automatically: Git for Windows' launcher, then MSYS2, or `bash` on PATH
  outside Windows. Worth reporting upstream to nvc.
- **2026-10-10: Tcllib for the OSVVM install is supplied via `TCLLIBPATH`**
  from `~/.cache/nvc-studio/tcllib/modules` (Tcllib 2.0, BSD-style Tcl
  licence; downloaded by hand for now). How end users get it is a Phase 7
  first-run wizard question.
- **2026-10-10: Installed libraries stay in nvc's default `~/.nvc/lib`,**
  and builds pass `-L ~/.nvc/lib` explicitly, so projects need no extra
  settings to use OSVVM/UVVM. (nvc finds that folder by itself only via
  the `HOME` variable, which Windows programs started normally don't
  have; found in step 4 when the GUI couldn't see OSVVM.)
- **2026-10-10: GUI structure.** nvc work (build, run, install) runs on a
  background thread that sends messages to the window through a channel
  (a FIFO between two clock domains); the window never waits on nvc.
  Logic lives in egui-free modules (`state`, `worker`, `session`,
  `recent`) with tests, including real-nvc runs; `ui.rs` only draws.
  Output and Problems fill the main area until the source viewer arrives
  in Phase 5. `app path/to/project` opens a project from the command line.
- **2026-10-10: Waveforms are read with the `wellen` crate** (BSD-3-Clause,
  used by the Surfer viewer; FST, VCD and GHW). Only the `wave` crate
  depends on it, so it could be replaced without touching anything else.
  Details and timings in `docs/phase3-design.md`.
- **2026-10-10: Every run writes an FST waveform by default** to
  `<output_dir>/waves/<testbench>.fst`; `waves = false` on a testbench
  turns it off, and `wave_args` passes extra options (`--include`,
  `--exclude`, `--dump-arrays`). `--dump-arrays` stays off by default
  (nvc's default: smaller files).
- **2026-10-10: Zoomed-out views use a binary search per pixel column**,
  not a precomputed summary pyramid. A pyramid is only added if the
  benchmark shows it's needed.
- **2026-10-10: Benchmarks are an on-demand timing program**, not the
  `criterion` crate, to avoid a large set of extra dependencies.
- **2026-10-10: `cli build --run <testbench>`** builds, then runs one
  testbench and reports its waveform. Added early (rather than waiting for
  Phase 6's `cli test`) so realistic waveforms can be made headlessly by
  `scripts/real-waveforms.sh`.
- **2026-10-10: Stand-ins for "your largest real waveform"** until one is
  available: UVVM's UART demo (built through our project system) and
  OSVVM's AXI4 demo tests (through OSVVM's scripts), both made by
  `scripts/real-waveforms.sh`, plus the generated benchmark waveform.
- **2026-10-10: Phase 3 closed without the Questa comparison**; the user
  will compare against Questa once the viewer exists (Phase 4).
- **2026-10-10: The waveform viewer is a "Waves" tab** next to Output and
  Problems: signal tree | names + values | waves, ruler on top, cursor
  bar at the bottom. After a successful run its waveform opens and the
  Waves tab is shown. Other waveforms open with File → Open waveform… or
  by dropping a .fst/.vcd/.ghw file on the window.
- **2026-10-10: Wave view layouts are saved automatically** (about a
  second after changes stop, and on exit) as readable TOML: for project
  runs in `<project>/layouts/<testbench>.toml` (beside `project.toml`, so
  it can be kept in version control, unlike `build/`), for other files as
  `<waveform>.layout.toml` next to the file. Signals are stored by path;
  ones missing after a design change are skipped and reported. Nothing is
  written just for opening a file and looking.
- **2026-10-10: Re-running reloads the waveform keeping the whole setup**
  (signals, groups, names, radix, colours, zoom, cursors, markers). The
  app also reloads when the open waveform file changes on disk and then
  stays unchanged for a second (e.g. re-simulated from the command line).
  nvc rewriting a waveform the app has open works on Windows (tested).
- **2026-10-10: Wave view extras requested during Phase 4:** dragging
  cursors and markers, live edge snapping with a hover hint, and
  multi-row selection (Ctrl/Shift+click) to group, remove or move rows
  together.
- **2026-10-10: Intel/Altera Quartus vendor libraries can be installed**
  (Libraries menu, `cli install quartus [--quartus DIR]`) with nvc's
  `install-quartus.sh`. Quartus is found from `QUARTUS_ROOTDIR` or the
  newest version under `C:\intelFPGA_lite`, `C:\intelFPGA`,
  `C:\intelFPGA_pro`, `C:\altera*` (`~/` and `/opt/` on Linux); otherwise
  the user picks its folder (the `quartus` folder or the version folder
  above it). Folders with spaces are refused (nvc's script can't handle
  them).
- **2026-10-11: Run builds only what the testbench needs** (its file, the
  files those need, and the architectures/package bodies of the entities
  and packages involved), so broken files it doesn't use don't stop it.
  Build and Rebuild all still compile the whole project. `cli build --run`
  does the same.
- **2026-10-11: Files can be removed from the project** (right-click in the
  file list). The file stays on disk. A file listed by name is taken out of
  `files`; one matched by a pattern goes into the library's new `exclude`
  list, so the pattern still picks up new files. project.toml is edited
  with `toml_edit` so the user's comments and layout are kept.
- **2026-10-11: Phase 5 starts with editor tabs that allow quick edits**,
  not the read-only viewer the original plan suggested (the user wants to
  make small fixes without leaving the app). Double-click a file to open
  it in a tab next to Output/Problems/Waves; typing, undo, find, Ctrl+S.
  No autocomplete or refactoring: real editing stays in the user's editor
  (an "Open in external editor" button comes later in Phase 5).
- **2026-10-11: VHDL highlighting is our own small tokenizer**
  (`project::highlight`), not syntect: no dependency, and syntect ships no
  VHDL grammar anyway.
- **2026-10-19: Files can be added to the project** (right-click a library
  -> Add files..., or Project -> Add files to library). An excluded file is
  un-excluded; a file no pattern covers is added to `files` by name.
- **2026-10-19: The testbench list follows the files.** Adding a file with
  an entity named `*_tb`/`tb_*` adds a `[[testbench]]`; removing the file
  removes it (with its settings, e.g. generics). The dropdown only offers
  testbenches whose entity is in the project.
- **2026-10-19: The left panel has a Files / Hierarchy toggle.** Hierarchy
  shows each runnable testbench with the entities it instantiates below
  it, worked out from the sources by the scanner (no simulation needed):
  `label : entity (library)`. Things not defined in the project (vendor
  primitives, OSVVM) show as "not in project". Double-click opens the
  entity's file. (The Phase 5 "instance browser" from the waveform is
  still to come; this is the source-side view.)
- **2026-10-19: Ports are marked in the wave view** (tree and names
  column): ➡ input, ⬅ output, ↔ inout/buffer, · signal. nvc records the
  direction in the FST. Instances can be dragged onto the waves (all their
  ports and signals), and Ctrl/Shift+click selects several tree signals to
  drag together.
- **2026-10-19: Simulation controls will re-run from 0** (agreed, Step B):
  Load (build + zero-time run, so signals can be chosen first), Run
  [length], Run all, Restart, Stop. nvc 1.23's interactive shell (`-i`)
  can step time but can't record waveforms (no `add wave`, rejects
  `--wave`), so each step re-simulates from 0 to the new end time. No
  mid-run pause (would need a VHPI plugin: licensing grey area).
- **2026-10-25: Step-wise simulation controls removed again** (commit
  bbe0a50, reverted). Each step re-simulated from 0, and the user wants a
  genuine ModelSim-style continue/pause, which nvc 1.23 can't give
  without a VHPI plugin (licensing grey area, not approved). Back to the
  one-click Run; right-click a testbench file (or the top of a hierarchy
  tree) -> Run. Revisit if nvc's interactive shell gains waveform output.
- **2026-10-25: Output and Problems moved to a bottom panel** under the
  main area (which now holds Waves and the file tabs), so messages and
  waves are visible together. It can be resized or hidden down to its tab
  row, and opens by itself on news (e.g. a failed build shows Problems).
- **2026-10-25: Go to declaration** from a signal in the waves (right-click
  -> Go to declaration): opens the declaring file in an editor tab with
  the line selected. Found by following the source hierarchy and reading
  the entity/architecture files' text, not by full VHDL parsing.
- **2026-10-25: Buses expand into bits** (right-click -> Expand bits): the
  bits appear indented under the bus as rows of their own, named by VHDL
  index (`data(7)` ... `data(0)`), and are saved in layouts. In the wave
  crate a bit is a signal id of its own whose changes are worked out from
  the bus on first use, so drawing, cursor values and edge jumps work
  unchanged.
- **2026-10-25: Analog display** (right-click a bus or real -> Analog
  display): a 3x taller row with the value as a stepped line, scaled to the
  values in view, range labelled; U/X show as a red line. Signed radix
  plots two's complement. When zoomed out, each pixel column plots its
  last value (short peaks between can be missed).
- **2026-10-25: Save image... in the Waves toolbar** saves the wave view
  (names, values, ruler, waves) as a PNG: a window screenshot cut to the
  wave canvas, written with the `png` crate (MIT OR Apache-2.0, already
  used by eframe).
- **2026-12-22: The GUI is rebuilt on the existing engine, on branch
  `new-gui`**, following the clickable mockup in `mockup/index.html` that
  the user approved. A full rewrite was considered and rejected: the
  rough edges were nearly all in the drawing code. Steps: (1) window
  frame: theme, icons, one toolbar, switching sidebar (done); (2) waves (done):
  icon toolbar, resizable columns, undo/redo, editing several signals at
  once, shortcuts that don't fire while typing, plain wheel scrolls the
  signals (Ctrl zooms, Shift moves in time); (3) workflow (done): click an
  error to open its line, click a message to go to its time, testbench
  settings, Run all with results. Groups, dividers, markers, analog, bus bits and
  dragging all stay.
- **2026-12-22: The app uses the system's own fonts on Windows** (Segoe UI
  and Consolas, read from the Windows folder, not shipped), with egui's
  built-in fonts behind them for missing symbols and on other systems.
- **2026-12-22: The app offers to download Tcllib** when an OSVVM install
  finds it missing (replaces "downloaded by hand" above; CLI:
  `cli install osvvm --get-tcllib`). It always asks first. Fetched with the
  system's `curl` from core.tcl-lang.org, so no new crates; the version is
  fixed at 2.0 and the file must match the checksum published with it.
- **2026-12-22: Run all builds the project once, then runs the testbenches
  one at a time** (nvc runs started together can clash over waveform
  files). A file that doesn't compile only holds up the testbenches that
  need it ("Not built"). There is no time limit: an endless testbench needs
  a stop time, or Stop.
- **2026-12-22: A click on a simulation message goes to its time** in the
  waves of the testbench that printed it; in Problems the time is a link of
  its own and the rest of the row opens the source line. A failed run now
  shows its waves too.
- **2026-12-22: Removing a testbench's file keeps its settings**: an entry
  with settings of its own stays in project.toml and is offered again when
  the file is back. The VHDL standard is a project setting, so it isn't in
  the testbench settings (the mockup had it there).
- **2026-12-23: Arrays (memories) are recorded by default, up to 1024
  elements.** The user expected to see them. There is a limit because
  nvc's time grows steeply with size (65536 words: a minute instead of 0.2
  s); "Arrays up to" in the testbench's settings (`wave_arrays`) changes it.
  An array is one entry in the signal tree and becomes one group in the
  waves.
- **2026-12-23: One Windows installer with nvc inside** (Inno Setup;
  `scripts/installer/`). The user wanted one thing to install. Writing our
  own simulator engine was considered and rejected: nvc stays, as a
  separate program in the `nvc` folder next to ours, with its licence and
  exact source (GPLv3). The app prefers that nvc to one on PATH. Installs
  for the current user, without an administrator.
- **2026-12-23: OSVVM and UVVM are tick boxes in the installer, shipped
  already compiled** by the same nvc. Installing them then needs no Tcl,
  git, bash or internet. They go in the installation's `libraries` folder,
  used only with the nvc that compiled them; the user's own installs in
  `~/.nvc/lib` are looked at first. Tcllib is shipped too (the user's
  wish), so reinstalling OSVVM from the app no longer downloads it; that
  still needs Git for Windows. The Quartus libraries are not shipped:
  they are Intel's, and compiled from the user's own Quartus.
- **2026-12-24: GitHub makes the releases.** Pushing a tag such as
  `v0.2.0` runs all tests, makes the installer on a clean machine, tries it
  and puts it in a draft release, which the user publishes. Not on every
  push: each installer should have a version to go back to. A branch that
  changes `scripts/installer/` gets a trial installer. The versions of nvc,
  OSVVM, UVVM and the tools are all in `scripts/installer/versions.env`,
  also read by the ordinary checks.
- **2026-12-24: Record fields show their full name in the waves**
  (`packet.header.id`), the way VHDL writes it; the signal tree keeps the
  short one, since the record is right above it. A record dragged in
  becomes one group in declared order. Dragging an instance now brings its
  record ports and signals too, but still not its arrays or arrays of
  records, which can be thousands of rows. "Go to declaration" on a field
  goes to the record's declaration.

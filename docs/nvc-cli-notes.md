# NVC command-line notes

Findings from running NVC **1.23.0** on Windows 11 (2026-10-09). Real captured
output lives in `tests/fixtures/nvc/`; regenerate it with
`bash scripts/capture-nvc-fixtures.sh` after upgrading NVC.

## Command structure

```
nvc [GLOBAL OPTIONS] COMMAND [COMMAND OPTIONS] [COMMAND [COMMAND OPTIONS]]...
```

- **Global options go before the command**: `--std`, `--work`, `-L`, `--map`,
  `--messages`, `--stderr`, `--ieee-warnings`, `-H`, `-M`, `--seed`.
- Commands: `-a FILE...` (analyse), `-e TOP` (elaborate), `-r TOP` (run).
  Several can be chained in one call (`-a f.vhd -e tb -r tb`), but we run
  them as separate processes so each step has its own exit code and timing.
- Other commands of interest later: `--install PKG` (OSVVM/UVVM, Phase 2),
  `--list` (units in a library), `--print-deps` (Makefile-style dependencies,
  possibly useful for compile order in Phase 2), `--do`/`-i` (Tcl, Phase 6),
  `--cover-*` (coverage).

## Libraries

- `--work=NAME` or `--work=NAME:PATH`. Default is library `work` in `./work`.
- **NVC does not create parent folders.** `--work=lib:out/lib` fails with
  `** Fatal: mkdir: out/lib: The system cannot find the path specified.`
  if `out/` doesn't exist. We must create the parent folder first.
- Library folder contents: `_NVC_LIB`, `_index`, and one file per unit
  (`LIB.ENTITY`, `LIB.ENTITY-ARCH`, `LIB.TOP.elab`).
- `-L PATH` adds a search path; `--map=LIB:PATH` maps a single library.
  Built-in search path: `C:\Program Files\NVC\lib\nvc` (IEEE, STD etc.).
- `--map` to a folder that doesn't exist yet prints
  `** Warning: library b not found at out/b` (but carries on). `-L` to a
  missing folder is silent. So the build only maps project libraries
  whose folder already exists.
- `--std` must match between analysis and elaboration, otherwise:
  `** Fatal: ...: design unit was analysed using standard revision 2008 which
  is more recent that the currently selected standard 1993`.

## Waveforms

Checked 2026-10-10 (details and timings in `docs/phase3-design.md`).

- `-r --wave=FILE` writes FST (default) or VCD (`--format=vcd`). Arrays of
  composite types are left out unless `--dump-arrays` is given.
- Each signal carries its VHDL type name; all nine std_logic values are
  kept; enums, booleans and `time` are written as text (enum names in
  lower case, time zero as `"0 HR"`); integers as 32-bit vectors; records
  as scopes; timescale 1 fs.
- **nvc writes the source file's absolute path into the waveform,
  unquoted** (`$attrbegin misc 03 C:\some folder\tb.vhd 1 $end` in VCD).
  If that path contains a space, VCD readers (wellen, and likely others)
  can't open the file: `unexpected number of tokens for command
  attribute`. FST files are fine. Worth reporting to nvc. Our wave crate
  explains this in its error message.
- OSVVM's own scripts can write waveforms (`SetSaveWaves`: one FST per
  test in its reports folder), but they pass `--wave=<path>` unquoted, so
  that fails in a folder whose path has a space (`** Fatal: excess
  positional argument`). `scripts/real-waveforms.sh` runs them in a
  space-free temp folder.

- `--dump-arrays=N` leaves out arrays with more than N elements (counted
  per dimension of an array of arrays). Cost of one memory written on
  every clock, 100,000 clock edges, against 0.1 s without it: 1024 words
  0.14 s, 4096 words 0.4 s, 8192 words 1.4 s, 65536 words 59 s. We pass
  `--dump-arrays=1024` unless the testbench sets `wave_arrays`.
- Records checked 2026-12-24: ports, nested records, unconstrained fields,
  enum/time/real/boolean fields and arrays of records simulate and are all
  recorded (arrays of records only with `--dump-arrays`; element 1 is the
  scope `arr[1]`). The fields of a record port don't get the port's
  direction; ordinary ports do.
- Verilog, tried 2026-12-24: `nvc -a inv.v` (one `assign`) and a VHDL
  testbench using it as a component both work. Nothing bigger was tried.
- True multidimensional arrays (`array (0 to 1, 0 to 2) of ...`) can't be
  recorded at all: `cannot represent multidimensional arrays in FST format`.
  Arrays of arrays are fine.
- Element 3 of `mem` is a signal `[3]` in a scope `mem`; the wave crate
  shows it as `mem(3)` (`vhdl_path`).
- **By default an input port connected to part of a bus is recorded with
  the whole bus's value** (1.23.0, FST and VCD): `port map (data(0))` shows
  all of `data`. Elaborating with `--no-collapse` records it correctly, with
  no extra delta cycles and no measurable slowdown.

## Installing libraries (`--install`)

Checked 2026-10-10 with OSVVM 2025.06a on Windows 11.

- `nvc --install PKG` runs `bash <prefix>/libexec/nvc/install-PKG.sh`,
  finding `bash` on PATH. The package list is the `install-*.sh` file
  names (fmf, icecube2, ise, libero, osvvm, quartus, uvvm, vivado, vunit,
  xpm_vhdl); an unknown name prints that list.
- **Bug on Windows (1.23.0): the script path isn't quoted.** With nvc in
  `C:\Program Files\NVC`, bash gets `C:\Program` and fails with status
  127. Without bash on PATH it fails with status -1. So we run the script
  ourselves with bash (`nvc::install_package`), passing the path with `/`
  separators (the scripts use `dirname "$BASH_SOURCE"`, which doesn't
  understand `\`) and `NVC=<path to nvc>` so they use the same nvc.
- Needs bash and git; OSVVM also needs `tclsh` with Tcllib's `fileutil`.
  Git for Windows has all but Tcllib, but only through its launcher
  `Git\bin\bash.exe` (sets `MSYSTEM=UCRT64` and PATH); `Git\usr\bin\bash.exe`
  sees no git or tclsh. Tcllib can be supplied with `TCLLIBPATH`;
  without it the script only suggests `apt-get`, so we check first.
- **UVVM fails with Git for Windows' default `core.autocrlf=true`**: files
  are cloned with CRLF line endings, and `install-uvvm.sh` reads
  `compile_order.txt` without stripping `\r`, so nvc gets file names
  ending in a carriage return (`** Fatal: opening ../src/types_pkg.vhd`,
  then `: Invalid argument` on the next line). We set
  `GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.autocrlf GIT_CONFIG_VALUE_0=false`
  for the install process only. A download already cloned with CRLF must
  be checked out again (or deleted) because the script reuses it. With
  that, UVVM 2025.11.28 installs in ~20 s (48 library folders; one
  harmless warning about a non-protected shared variable in UVVM's code).
- Sources are cloned to `~/.cache/nvc/<repo>-<tag>` and reused next time.
  Libraries are compiled into `~/.nvc/lib` (`NVC_INSTALL_DEST` changes it).
- OSVVM is compiled for 2008 and 2019 into folders like `OSVVM.08`,
  `OSVVM.19`; UVVM likewise (`uvvm_util.08`). Install takes ~15 s.
- nvc searches `~/.nvc/lib` by default, and picks the `.08`/`.19` folder
  matching `--std` (a `.08`-only library is "not found" with
  `--std=2019`). **But it finds `~` through `HOME` only**, which Windows
  programs normally don't have (Git Bash and MSYS2 set it). Without it:
  `** Error: library OSVVM not found`. So we always pass
  `-L <USERPROFILE>/.nvc/lib`; the `.08`/`.19` choice works with `-L` too.
- OSVVM's `EndOfTestReports` fails outside OSVVM's own Tcl flow
  (`failed to open OsvvmTemp_NVC/OsvvmRun.yml`) unless the folder
  `OsvvmTemp_NVC` exists; the app creates it before a run.
  OSVVM's report lines go to **stdout**.

### Quartus (Intel/Altera vendor libraries)

Read from `install-quartus.sh` (nvc 1.23.0) on 2026-10-10; no Quartus on
the development PC, so only tested with a fake folder.

- Downloads nothing: compiles the simulation sources of an installed
  Quartus, found through the `QUARTUS_ROOTDIR` environment variable (the
  `quartus` folder, e.g. `C:\intelFPGA_lite\23.1std\quartus`). Under
  Windows bash the script converts it with `cygpath`, so `C:/...` works.
- Sources: `$QUARTUS_ROOTDIR/eda/sim_lib` (older versions) or
  `$QUARTUS_ROOTDIR/questa_fse/intel/vhdl/src/altera` (22.1+). Neither →
  the script stops.
- Compiles for 1993 and 2008 (override with `NVC_STD`), into `altera`,
  `altera_mf`, `lpm`, `sgate`, `altera_lnsim`, device families
  (`cyclonev`, `cycloneive`, `cyclone10lp`, `maxv`, `arriaii`, …), with
  `.08` suffixes for 2008. Uses `-M 128m --relaxed`.
- **A Quartus path with spaces breaks it**: `--relative=$QUARTUS_ROOTDIR`
  and the file names are passed to nvc unquoted, so bash splits them
  (`** Fatal: opening quartus/23.1std/quartus`). We refuse such paths
  before starting, with an explanation.

## Useful options

| Step | Option | Meaning |
|------|--------|---------|
| global | `--std={1993,2000,2002,2008,2019}` | VHDL revision |
| global | `--messages={full,compact}` | Message style (see below) |
| global | `--stderr=SEVERITY` | Minimum severity sent to stderr |
| analyse | `--relaxed` | Downgrade some errors to warnings |
| analyse | `--check-synthesis` | Extra warnings (e.g. sensitivity lists) |
| analyse | `-Werror` | Warnings become errors |
| analyse | `--error-limit=N` | Stop after N errors |
| analyse | `-f LIST` | Read file list from a file |
| elaborate | `-gNAME=VALUE` | Set a top-level generic |
| elaborate | `-O0..-O3`, `-j` | Optimisation level, JIT |
| run | `--stop-time=T` | Stop at simulation time T (e.g. `5ns`) |
| run | `--exit-severity=SEV` | Stop on first report/assert of SEV or worse |
| run | `-w[FILE]`, `--wave[=FILE]` | Write a waveform; default name `TOP.fst` in the current folder |
| run | `--format={fst,vcd}` | Waveform format (default FST) |
| run | `--include/--exclude=GLOB` | Filter dumped signals |
| run | `--dump-arrays[=N]` | Include nested arrays in the dump |
| run | `--stats` | Print time/memory at the end (as a Note) |

## Exit codes

| Situation | Exit code |
|-----------|-----------|
| Success, including warnings only | 0 |
| Analysis or elaboration error | 1 |
| Simulation reported any `error` or `failure` (even if it ran to the end) | 1 |
| `--stop-time` reached | 0 |
| Process killed | -1 / non-zero |

## Output streams

- **All diagnostics and report/assert messages go to stderr**, both styles.
  stdout was empty in every case tested (only `--list`/`--version` use it).
- Output **streams line by line** through a pipe (no buffering problem): a
  testbench reporting every ~35 ms produced lines ~35 ms apart.
- Lines end in `\r\n` on Windows. The parser must accept `\r\n` and `\n`.
- No colour codes when stderr is a pipe.
- File paths are printed as given on the command line, with forward slashes
  (`C:/claude/...` for absolute paths on Windows).

## Message format: full (default)

Analysis/elaboration diagnostic:

```
** Error: no visible declaration for B
    > tests/vhdl/broken/undeclared.vhd:11
    |
 11 |     a <= b;
    |          ^ did you mean A?
```

- Header: `** <Severity>: <message>`. Severities seen: `Note`, `Warning`,
  `Error`, `Failure`, `Fatal`.
- Location: `> FILE:LINE` (no column). Missing for some fatals
  (`** Fatal: cannot find unit WORK.NO_SUCH_TB in library WORK`).
- Then a source snippet with `^^^` markers and optional labels
  ("did you mean A?", "missing from sensitivity list", "read here").
  A snippet can show several source lines (see `analyse_warnings.full.txt`).
- Optional trailing notes: `   = Note: the --relaxed option downgrades this to a warning`.
- No column number: it would have to be worked out from the `^` position.

Simulation message:

```
** Warning: 10ns+0: a warning message
   Process :messages_tb:_p0 at tests/vhdl/sim/messages_tb.vhd:8
```

- The location given is the **line where the process starts**, not the
  `report`/`assert` statement.
- `assert false` without a message prints `Assertion violation.` and a
  source snippet instead of the `Process ... at` line.

## Message format: compact (`--messages=compact`)

```
tests/vhdl/broken/undeclared.vhd:11:10: error: no visible declaration for B
tests/vhdl/sim/messages_tb.vhd:12:9: warning: 10ns+0: a warning message
fatal: cannot find unit WORK.NO_SUCH_TB in library WORK
```

- One line per message: `FILE:LINE:COL: severity: message`, or just
  `severity: message` when there's no location.
- Severities in lower case: `note`, `warning`, `error`, `failure`, `fatal`.
- Has the **column**, and for simulation messages points at the actual
  `report`/`assert` statement (line 12 above vs. line 8 in full style).
- **Loses** the hint labels ("did you mean A?") and `= Note:` lines.
- Windows paths contain a drive colon (`C:/...`), so parse from the
  `:LINE:COL: severity:` part rather than splitting on the first colon.

## Simulation time format

`<number><unit>+<delta>`, e.g. `0ms+0`, `10ns+0`, `15001ps+0`, `3015001ps+0`.
NVC picks the largest unit that represents the time exactly (15.001 ns is
printed as `15001ps`). Units seen so far: `ps`, `ns`, `ms`. The parser
should also accept `fs`, `us`, `sec`, `min` and `hr` (the VHDL `time`
units), which haven't been observed yet. Time zero is printed as `0ms`.

## Cancelling

- `nvc -r` is a single process (no child processes). Killing it stops the
  simulation immediately; exit code -1 when force-killed on Windows.

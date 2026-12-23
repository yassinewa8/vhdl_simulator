//! End-to-end tests that build and run tests/vhdl/projects/three_libs with
//! the real nvc.
//!
//! Like the nvc crate's end-to-end tests, these skip when nvc isn't
//! installed, unless `NVC_REQUIRED` is set (as it is in CI).

use std::path::{Path, PathBuf};

use nvc::{CancelToken, NvcInstall, OutputItem, locate_nvc};
use project::{BuildEvent, BuildPlan, BuildSummary, Project, plan_build, run_build};

/// Simulations in these tests take turns. When several nvc runs started
/// at the same moment, one occasionally failed with "fstWriterCreate
/// failed" (seen twice in about 25 full test runs on Windows, never with
/// one test alone), most likely the FST writer's temporary files
/// colliding. Each run now has its own temporary folder, which should make
/// this unnecessary; it stays as a precaution.
static ONE_SIMULATION_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `run_testbench`, taking turns with the other tests.
fn run_testbench(
    project: &Project,
    plan: &BuildPlan,
    testbench: &project::TestbenchConfig,
    install: &NvcInstall,
    cancel: &CancelToken,
    on_event: &mut dyn FnMut(BuildEvent),
) -> Result<project::TestbenchOutcome, project::ProjectError> {
    let _turn = ONE_SIMULATION_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    project::run_testbench(project, plan, testbench, install, cancel, on_event)
}

fn find_nvc_or_skip() -> Option<NvcInstall> {
    match locate_nvc(None) {
        Ok(install) => Some(install),
        Err(error) if std::env::var_os("NVC_REQUIRED").is_some() => {
            panic!("NVC_REQUIRED is set but nvc wasn't found: {error}")
        }
        Err(error) => {
            eprintln!("skipping: {error}");
            None
        }
    }
}

/// A fresh copy of a test project from tests/vhdl/projects, so builds
/// don't write into the repo.
fn copy_of_project(name: &str, test_name: &str) -> Project {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/vhdl/projects").join(name);
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test_name);
    let _ = std::fs::remove_dir_all(&target);
    copy_folder(&source, &target);
    Project::load(&target).unwrap()
}

fn copy_of_three_libs(test_name: &str) -> Project {
    copy_of_project("three_libs", test_name)
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn version(install: &NvcInstall) -> String {
    install.version.to_string()
}

/// Plans and runs a build, returning the plan, summary and every event.
fn build(project: &Project, install: &NvcInstall) -> (BuildPlan, BuildSummary, Vec<BuildEvent>) {
    let plan = plan_build(project, &version(install), false).unwrap();
    let mut events = Vec::new();
    let summary = run_build(project, &plan, install, &CancelToken::new(), &mut |event| events.push(event)).unwrap();
    (plan, summary, events)
}

/// Paths of the files that were actually compiled, in order.
fn compiled_files(events: &[BuildEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            BuildEvent::FileStarted { path, .. } => Some(path.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

fn edit(project: &Project, file: &str, find: &str, replace: &str) {
    let path: PathBuf = project.root.join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(find), "{find:?} not in {file}");
    std::fs::write(&path, text.replace(find, replace)).unwrap();
}

#[test]
fn builds_in_dependency_order_and_runs_the_testbench() {
    let Some(install) = find_nvc_or_skip() else { return };
    let project = copy_of_three_libs("builds_in_dependency_order");

    let (plan, summary, events) = build(&project, &install);
    assert!(summary.succeeded(), "{summary:?}\n{events:#?}");
    assert_eq!(summary.compiled, 6);
    assert_eq!(
        compiled_files(&events),
        [
            "src/b_adder.vhd",
            "util/z_math_pkg.vhd",
            "src/design_ctx.vhd",
            "src/a_top.vhd",
            "tb/top_tb.vhd",
            "util/a_math_body.vhd",
        ]
    );
    assert!(project.state_file().is_file());

    let testbench = &project.config.testbenches[0];
    let mut messages = Vec::new();
    let outcome = run_testbench(&project, &plan, testbench, &install, &CancelToken::new(), &mut |event| {
        if let BuildEvent::Output(OutputItem::SimMessage(message)) = event {
            messages.push(message.message);
        }
    })
    .unwrap();
    assert!(outcome.passed(), "{outcome:?}");
    // OFFSET = 5 from project.toml: 2 * 10 + 5.
    assert_eq!(messages, ["y = 25"]);

    // Runs write an FST waveform by default.
    let wave_file = outcome.wave_file.expect("a waveform");
    assert_eq!(wave_file, project.root.join("build").join("waves").join("top_tb.fst"));
    assert!(std::fs::metadata(&wave_file).unwrap().len() > 0);

    // ...unless switched off.
    let mut quiet = testbench.clone();
    quiet.name = Some("quiet".to_string());
    quiet.waves = false;
    let outcome = run_testbench(&project, &plan, &quiet, &install, &CancelToken::new(), &mut |_| {}).unwrap();
    assert!(outcome.passed());
    assert_eq!(outcome.wave_file, None);
    assert!(!project.root.join("build/waves/quiet.fst").exists());
}

#[test]
fn rebuild_compiles_only_what_changed_and_its_dependents() {
    let Some(install) = find_nvc_or_skip() else { return };
    let project = copy_of_three_libs("rebuild_compiles_only_what_changed");
    assert!(build(&project, &install).1.succeeded());

    // Nothing changed: nothing compiled.
    let (_, summary, events) = build(&project, &install);
    assert!(compiled_files(&events).is_empty(), "{events:#?}");
    assert_eq!(summary.up_to_date, 6);

    // Change the adder: it, the top level using it, and the testbench
    // using that are recompiled. The util library is left alone.
    edit(&project, "src/b_adder.vhd", "sum <= a + b;", "sum <= b + a;");
    let (_, summary, events) = build(&project, &install);
    assert!(summary.succeeded(), "{events:#?}");
    assert_eq!(
        compiled_files(&events),
        ["src/b_adder.vhd", "src/a_top.vhd", "tb/top_tb.vhd"]
    );

    // Deleting the output folder rebuilds everything.
    std::fs::remove_dir_all(project.root.join("build")).unwrap();
    assert_eq!(compiled_files(&build(&project, &install).2).len(), 6);
}

#[test]
fn running_one_testbench_ignores_broken_files_it_does_not_need() {
    let Some(install) = find_nvc_or_skip() else { return };
    let project = copy_of_three_libs("running_one_testbench_ignores_broken_files");
    std::fs::write(
        project.root.join("src/broken.vhd"),
        "entity broken is end;\narchitecture a of broken is begin\n  this is not vhdl;\nend;\n",
    )
    .unwrap();

    let mut plan = plan_build(&project, &version(&install), false).unwrap();
    assert_eq!(plan.limit_to("top_tb"), Some(plan.files.len() - 1));
    let mut events = Vec::new();
    let summary = run_build(&project, &plan, &install, &CancelToken::new(), &mut |event| events.push(event)).unwrap();
    assert!(summary.succeeded(), "{summary}");
    assert_eq!(summary.not_needed, 1);
    assert!(!compiled_files(&events).iter().any(|path| path.contains("broken")));

    let testbench = project.config.testbenches[0].clone();
    let outcome = run_testbench(&project, &plan, &testbench, &install, &CancelToken::new(), &mut |_| {}).unwrap();
    assert!(outcome.passed(), "{:?}", outcome.reports);

    // A full build still reports the broken file.
    let (_, summary, _) = build(&project, &install);
    assert_eq!(summary.failed, [PathBuf::from("src/broken.vhd")]);
}

#[test]
fn error_skips_dependents_but_builds_independent_files() {
    let Some(install) = find_nvc_or_skip() else { return };
    let project = copy_of_three_libs("error_skips_dependents");
    edit(&project, "src/design_ctx.vhd", "use util_lib.math_pkg.all;", "use util_lib.no_such_pkg.all;");

    let (_, summary, events) = build(&project, &install);
    assert!(!summary.succeeded());
    assert_eq!(summary.failed, [PathBuf::from("src/design_ctx.vhd")]);
    assert_eq!(summary.skipped, 2, "a_top and top_tb need the context");
    assert_eq!(summary.compiled, 3, "b_adder, math_pkg and its body");

    let has_error_for_the_context = events.iter().any(|event| {
        matches!(event, BuildEvent::Output(OutputItem::Diagnostic(d))
            if d.location.as_ref().is_some_and(|l| l.file.ends_with("design_ctx.vhd")))
    });
    assert!(has_error_for_the_context, "{events:#?}");

    // After fixing it, only the failed and skipped files are compiled.
    edit(&project, "src/design_ctx.vhd", "no_such_pkg", "math_pkg");
    let (_, summary, events) = build(&project, &install);
    assert!(summary.succeeded(), "{events:#?}");
    assert_eq!(
        compiled_files(&events),
        ["src/design_ctx.vhd", "src/a_top.vhd", "tb/top_tb.vhd"]
    );
}

/// Needs OSVVM installed in ~/.nvc/lib (`cli install osvvm`). Skipped if
/// it isn't, unless `OSVVM_REQUIRED` is set.
#[test]
fn project_using_installed_osvvm_builds_and_passes() {
    let Some(install) = find_nvc_or_skip() else { return };
    let osvvm_installed = nvc::library_dirs(&install).iter().any(|dir| dir.join("OSVVM.08").is_dir());
    if !osvvm_installed {
        assert!(
            std::env::var_os("OSVVM_REQUIRED").is_none(),
            "OSVVM_REQUIRED is set but OSVVM isn't installed"
        );
        eprintln!("skipping: OSVVM is not installed (run `cli install osvvm`)");
        return;
    }
    let project = copy_of_project("osvvm_tb", "project_using_installed_osvvm");
    // OSVVM's usual ending, which writes report files as well as printing.
    edit(&project, "tb/parity_tb.vhd", "ReportAlerts", "EndOfTestReports");

    let (plan, summary, events) = build(&project, &install);
    assert!(summary.succeeded(), "{events:#?}");

    let mut text = Vec::new();
    let outcome = run_testbench(
        &project,
        &plan,
        &project.config.testbenches[0],
        &install,
        &CancelToken::new(),
        &mut |event| {
            if let BuildEvent::Output(OutputItem::Text(line)) = event {
                text.push(line);
            }
        },
    )
    .unwrap();
    assert!(outcome.passed(), "{outcome:?}");
    // OSVVM's ReportAlerts summary, printed to stdout.
    assert!(
        text.iter().any(|line| line.contains("DONE   PASSED") && line.contains("Affirmations Checked: 100")),
        "{text:#?}"
    );
    assert!(project.root.join("OsvvmTemp_NVC").join("OsvvmRun.yml").is_file());
}

/// Three testbenches that pass, fail and don't compile.
#[test]
fn run_tests_gives_every_testbench_a_result() {
    let Some(install) = find_nvc_or_skip() else { return };
    let project = copy_of_three_libs("run_tests_gives_every_testbench_a_result");
    let tb = |name: &str, body: &str| {
        let text = format!("entity {name} is end;\narchitecture sim of {name} is\nbegin\n{body}\nend;\n");
        std::fs::write(project.root.join("tb").join(format!("{name}.vhd")), text).unwrap();
    };
    tb("bad_tb", "process begin wait for 7 ns; report \"off by one\" severity error; wait; end process;");
    tb("typo_tb", "nonsense <= 1;");
    let mut testbenches = project.config.testbenches.clone();
    testbenches.extend(["bad_tb", "typo_tb", "missing_tb"].map(project::TestbenchConfig::new));

    let _turn = ONE_SIMULATION_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut started = Vec::new();
    let mut finished = Vec::new();
    let results = project::run_tests(&project, &testbenches, &install, &CancelToken::new(), &mut |event| match event {
        project::TestEvent::Started(name) => started.push(name),
        project::TestEvent::Finished(result) => finished.push(result),
        _ => {}
    })
    .unwrap();

    use project::TestStatus::{Failed, NotBuilt, Passed};
    let statuses: Vec<_> = results.iter().map(|r| (r.name.as_str(), r.status)).collect();
    let expected = [("top_tb", Passed), ("bad_tb", Failed), ("typo_tb", NotBuilt), ("missing_tb", Failed)];
    assert_eq!(statuses, expected, "{results:#?}");
    assert_eq!(results[1].details, "At 7 ns: off by one");
    assert!(results[1].wave_file.is_some(), "a failed run's waves are the ones worth looking at");
    assert!(results[3].details.contains("no entity called 'missing_tb'"), "{}", results[3].details);
    assert_eq!(started, ["top_tb", "bad_tb", "typo_tb", "missing_tb"]);
    assert_eq!(finished, results);

    // Stopped before it began: nothing ran.
    let cancel = CancelToken::new();
    cancel.cancel();
    let results = project::run_tests(&project, &testbenches, &install, &cancel, &mut |_| {}).unwrap();
    assert!(results.is_empty(), "{results:?}");
}

/// Writes a small project of its own (unlike `copy_of_project`).
fn small_project(test_name: &str, files: &[(&str, &str)]) -> Project {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test_name);
    let _ = std::fs::remove_dir_all(&root);
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    Project::load(&root).unwrap()
}

/// `library lib_b;` is legal in a file compiled before anything has gone
/// into lib_b, and even if nothing ever does.
#[test]
fn a_library_can_be_named_before_anything_is_compiled_into_it() {
    let Some(install) = find_nvc_or_skip() else { return };
    let project = small_project(
        "library_named_before_compiled",
        &[
            (
                "project.toml",
                r#"
                [project]
                name = "two"
                [[library]]
                name = "lib_a"
                files = ["a.vhd"]
                [[library]]
                name = "lib_b"
                files = ["b.vhd"]
                "#,
            ),
            ("a.vhd", "library lib_b; package a is constant one : integer := 1; end package;"),
            (
                "b.vhd",
                "library lib_a; package b is constant two : integer := lib_a.a.one + 1; end package;",
            ),
        ],
    );
    let (_, summary, events) = build(&project, &install);
    assert_eq!(compiled_files(&events), ["a.vhd", "b.vhd"]);
    assert!(summary.succeeded(), "{events:#?}");
}

/// Deleting or renaming a unit must not leave its compiled copy behind:
/// a testbench still using it would pass with code that no longer exists.
#[test]
fn a_unit_missing_from_the_sources_is_not_used_any_more() {
    let Some(install) = find_nvc_or_skip() else { return };
    let project = small_project(
        "unit_missing_from_the_sources",
        &[
            (
                "project.toml",
                r#"
                [project]
                name = "gone"
                [[library]]
                name = "work"
                files = ["*.vhd"]
                [[testbench]]
                top = "tb"
                "#,
            ),
            ("p.vhd", "package p is constant c : integer := 1; end package;"),
            ("other.vhd", "entity other is end;"),
            ("tb.vhd", "entity tb is end; architecture a of tb is begin assert work.p.c = 1; end;"),
        ],
    );
    assert!(build(&project, &install).1.succeeded());

    edit(&project, "p.vhd", "package p is", "package renamed is");
    let (_, summary, events) = build(&project, &install);
    assert_eq!(summary.failed, [PathBuf::from("tb.vhd")], "{events:#?}");
    assert_eq!(summary.compiled, 2, "the library starts again from nothing");

    edit(&project, "p.vhd", "package renamed is", "package p is");
    assert!(build(&project, &install).1.succeeded());
    std::fs::remove_file(project.root.join("p.vhd")).unwrap();
    assert!(!build(&project, &install).1.succeeded());
    std::fs::remove_file(project.root.join("tb.vhd")).unwrap();
    assert!(build(&project, &install).1.succeeded());
    let (_, summary, _) = build(&project, &install);
    assert_eq!((summary.compiled, summary.up_to_date), (0, 1), "and no rebuild after that");
}

/// A design library next to one called `work`, a common layout. The second
/// build used to fail: once `work` existed, nvc was told about it while
/// compiling `rtl`, which it refuses.
#[test]
fn a_library_called_work_can_sit_next_to_others() {
    let Some(install) = find_nvc_or_skip() else { return };
    let project = small_project(
        "library_called_work",
        &[
            (
                "project.toml",
                r#"
                [project]
                name = "layout"
                [[library]]
                name = "rtl"
                files = ["dut.vhd"]
                [[library]]
                name = "work"
                files = ["tb.vhd"]
                [[testbench]]
                top = "tb"
                "#,
            ),
            ("dut.vhd", "entity dut is end; architecture a of dut is begin end;"),
            (
                "tb.vhd",
                "library rtl; entity tb is end; architecture a of tb is begin u : entity rtl.dut; end;",
            ),
        ],
    );
    for change in ["first build", "changed"] {
        edit(&project, "dut.vhd", "entity dut", &format!("-- {change}\nentity dut"));
        let (plan, summary, events) = build(&project, &install);
        assert!(summary.succeeded(), "{change}: {events:#?}");
        let testbench = &project.config.testbenches[0];
        let outcome =
            run_testbench(&project, &plan, testbench, &install, &CancelToken::new(), &mut |_| {}).unwrap();
        assert!(outcome.passed(), "{change}: {outcome:?}");
    }
}

/// Running one testbench after a shared package changed recompiles the
/// package but not files only the other testbench needs. Those must still
/// be compiled when the other testbench's turn comes.
#[test]
fn files_left_out_of_a_run_are_not_forgotten() {
    let Some(install) = find_nvc_or_skip() else { return };
    let project = small_project(
        "files_left_out_of_a_run",
        &[
            (
                "project.toml",
                r#"
                [project]
                name = "shared"
                [[library]]
                name = "work"
                files = ["*.vhd"]
                [[testbench]]
                top = "tb1"
                [[testbench]]
                top = "tb2"
                "#,
            ),
            ("p.vhd", "package p is constant c : integer := 1; end package;"),
            (
                "dut.vhd",
                "entity dut is end; architecture a of dut is begin assert false report \"c=\" & integer'image(work.p.c) severity note; end;",
            ),
            (
                "tb1.vhd",
                "entity tb1 is end; architecture a of tb1 is begin assert work.p.c > 0; end;",
            ),
            (
                "tb2.vhd",
                "entity tb2 is end; architecture a of tb2 is begin u : entity work.dut; end;",
            ),
        ],
    );
    // Runs a testbench the way the Run button does, giving its messages.
    let run = |top: &str| {
        let mut plan = plan_build(&project, &version(&install), false).unwrap();
        plan.limit_to(top).unwrap();
        let cancel = CancelToken::new();
        let summary = run_build(&project, &plan, &install, &cancel, &mut |_| {}).unwrap();
        assert!(summary.succeeded(), "{summary:?}");
        let testbench = project.config.testbenches.iter().find(|testbench| testbench.top == top).unwrap();
        let mut messages = Vec::new();
        let outcome = run_testbench(&project, &plan, testbench, &install, &cancel, &mut |event| {
            if let BuildEvent::Output(OutputItem::SimMessage(message)) = event {
                messages.push(message.message);
            }
        })
        .unwrap();
        assert!(outcome.passed(), "{outcome:?}");
        messages
    };
    run("tb1");
    assert_eq!(run("tb2"), ["c=1"]);

    edit(&project, "p.vhd", ":= 1", ":= 2");
    run("tb1");
    assert_eq!(run("tb2"), ["c=2"]);
}

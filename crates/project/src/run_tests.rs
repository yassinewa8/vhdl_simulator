//! Running several testbenches in one go, and what came of each.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use nvc::{CancelToken, NvcInstall, OutputItem};
use studio_core::Severity;

use crate::build::{BuildEvent, BuildPlan, Project, plan_build, run_build, run_testbench};
use crate::config::{ProjectError, TestbenchConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestStatus {
    Passed,
    Failed,
    /// Not run, because a file it needs didn't compile.
    NotBuilt,
    /// The user stopped it.
    Stopped,
}

impl fmt::Display for TestStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TestStatus::Passed => "Passed",
            TestStatus::Failed => "Failed",
            TestStatus::NotBuilt => "Not built",
            TestStatus::Stopped => "Stopped",
        })
    }
}

/// How one testbench went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestResult {
    /// The testbench's display name, which is unique in a project.
    pub name: String,
    pub status: TestStatus,
    /// Real time spent elaborating and running.
    pub duration: Duration,
    pub warnings: usize,
    /// The first error nvc reported, which is usually the one to look at.
    pub first_error: Option<OutputItem>,
    /// One line for the user, e.g. the first error. Empty if all is well.
    pub details: String,
    /// The waveform written by the run, if any (full path).
    pub wave_file: Option<PathBuf>,
}

impl TestResult {
    fn without_run(testbench: &TestbenchConfig, status: TestStatus, details: &str) -> TestResult {
        TestResult {
            name: testbench.display_name().to_string(),
            status,
            duration: Duration::ZERO,
            warnings: 0,
            first_error: None,
            details: details.to_string(),
            wave_file: None,
        }
    }

    /// The result of a testbench whose files didn't compile.
    pub fn not_built(testbench: &TestbenchConfig) -> TestResult {
        TestResult::without_run(testbench, TestStatus::NotBuilt, "A file it needs didn't compile (see Problems)")
    }
}

/// Progress of [`run_tests`].
#[derive(Debug, Clone)]
pub enum TestEvent {
    /// A build or simulation event, belonging to the testbench last
    /// started (or to the build before the first one).
    Build(BuildEvent),
    /// Something about the project the user should know.
    Warning(String),
    /// About to run the testbench with this display name.
    Started(String),
    Finished(TestResult),
}

/// Elaborates and runs one testbench, whose files have been built.
pub fn run_test(
    project: &Project,
    plan: &BuildPlan,
    testbench: &TestbenchConfig,
    install: &NvcInstall,
    cancel: &CancelToken,
    on_event: &mut dyn FnMut(BuildEvent),
) -> TestResult {
    let outcome = match run_testbench(project, plan, testbench, install, cancel, on_event) {
        Ok(outcome) => outcome,
        Err(error) => return TestResult::without_run(testbench, TestStatus::Failed, &error.to_string()),
    };
    let items = || outcome.reports.iter().flat_map(|report| &report.items);
    let first_error = items().find(|item| item.is_error()).cloned();
    let warnings = items().filter(|item| item.severity() == Some(Severity::Warning)).count();
    let status = if outcome.reports.iter().any(|report| report.process.cancelled) {
        TestStatus::Stopped
    } else if outcome.passed() {
        TestStatus::Passed
    } else {
        TestStatus::Failed
    };
    let details = match (&first_error, status) {
        (Some(OutputItem::SimMessage(message)), _) => format!("At {}: {}", message.time, message.message),
        (Some(OutputItem::Diagnostic(diagnostic)), _) => diagnostic.message.clone(),
        (_, TestStatus::Failed) => "nvc stopped with an error (see Output)".to_string(),
        _ if warnings == 1 => "1 warning".to_string(),
        _ if warnings > 1 => format!("{warnings} warnings"),
        _ => String::new(),
    };
    TestResult {
        name: testbench.display_name().to_string(),
        status,
        duration: outcome.reports.iter().map(|report| report.process.duration).sum(),
        warnings,
        first_error,
        details,
        wave_file: outcome.wave_file,
    }
}

/// Builds the project once, then runs `testbenches` one after another.
///
/// A file that doesn't compile only holds up the testbenches that need it.
/// If the user stops it, testbenches not started yet have no result.
///
/// Returns an error only if the build couldn't be done at all.
pub fn run_tests(
    project: &Project,
    testbenches: &[TestbenchConfig],
    install: &NvcInstall,
    cancel: &CancelToken,
    on_event: &mut dyn FnMut(TestEvent),
) -> Result<Vec<TestResult>, ProjectError> {
    let version = install.version.to_string();
    let plan = plan_build(project, &version, false)?;
    for warning in &plan.warnings {
        on_event(TestEvent::Warning(warning.clone()));
    }
    run_build(project, &plan, install, cancel, &mut |event| on_event(TestEvent::Build(event)))?;

    // Planned again: what still needs compiling now is what failed.
    let built = plan_build(project, &version, false)?;
    let mut results = Vec::new();
    for testbench in testbenches {
        if cancel.is_cancelled() {
            break;
        }
        on_event(TestEvent::Started(testbench.display_name().to_string()));
        let mut needed = built.clone();
        let known = needed.limit_to(&testbench.top).is_some();
        let result = if known && needed.compile_count() > 0 {
            TestResult::not_built(testbench)
        } else {
            run_test(project, &built, testbench, install, cancel, &mut |event| on_event(TestEvent::Build(event)))
        };
        on_event(TestEvent::Finished(result.clone()));
        results.push(result);
    }
    Ok(results)
}

/// `2 passed, 1 failed`: how a set of results adds up. `planned` is how
/// many there would have been had nobody pressed Stop.
pub fn summarise(results: &[TestResult], planned: usize) -> String {
    let count = |status| results.iter().filter(|result| result.status == status).count();
    let mut parts = vec![format!("{} passed", count(TestStatus::Passed))];
    for (number, what) in [
        (count(TestStatus::Failed), "failed"),
        (count(TestStatus::NotBuilt), "not built"),
        (count(TestStatus::Stopped), "stopped"),
        (planned.saturating_sub(results.len()), "not run"),
    ] {
        if number > 0 {
            parts.push(format!("{number} {what}"));
        }
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_leaves_out_what_did_not_happen() {
        let result = |status| TestResult::without_run(&TestbenchConfig::new("a_tb"), status, "");
        assert_eq!(summarise(&[result(TestStatus::Passed), result(TestStatus::Passed)], 2), "2 passed");
        let mixed = [result(TestStatus::Failed), result(TestStatus::NotBuilt), result(TestStatus::Stopped)];
        assert_eq!(summarise(&mixed, 5), "0 passed, 1 failed, 1 not built, 1 stopped, 2 not run");
    }
}

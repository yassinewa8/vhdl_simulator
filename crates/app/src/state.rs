//! The application's state and the actions the window can trigger (open
//! a project, build, run, stop, install).
//!
//! No egui here: the window (`ui.rs`) reads this state to draw, and calls
//! these methods when buttons are clicked. That keeps the logic testable.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nvc::{NvcInstall, installed_libraries, library_dirs, locate_nvc};
use project::{
    BuildPlan, PlannedFile, Project, ProjectError, TestbenchConfig, UnitKind, create_project, entity_generics,
    looks_like_testbench, plan_build, scan, update_testbench,
};
use studio_core::{Location, SimTime};

use crate::recent::RecentProjects;
use crate::session::{Link, LogStyle, Session};
use crate::settings_form::SettingsForm;
use crate::editor::Editors;
use crate::wave_state::WaveState;
use crate::worker::{Job, JobContext, RunningJob, WorkerMessage};

/// Asks the window to redraw. Background work (builds, waveform loads)
/// calls it from other threads whenever it has news.
type Waker = Arc<dyn Fn() + Send + Sync>;

/// An open project and its latest build plan (file order, what's stale).
pub struct OpenProject {
    pub project: Project,
    /// `Err` holds a message, e.g. a circular dependency or a missing file.
    pub plan: Result<BuildPlan, String>,
}

/// Which view fills the main area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Waves,
    /// The source file in the active editor tab (`AppState::editors`).
    Source,
}

/// Which list the bottom panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageTab {
    /// Everything nvc printed, and our own notes.
    Output,
    /// Warnings and errors, one per line.
    Problems,
    /// How each testbench did.
    Tests,
}

/// Everything the window shows, and what it's doing.
pub struct AppState {
    /// The nvc we found at start-up, or why we couldn't use one.
    pub nvc: Result<NvcInstall, String>,
    pub open: Option<OpenProject>,
    pub recent: RecentProjects,
    pub session: Session,
    pub job: Option<RunningJob>,
    /// Index into the open project's testbenches.
    pub selected_testbench: usize,
    pub selected_file: Option<PathBuf>,
    pub selected_problem: Option<usize>,
    pub tab: MainTab,
    /// The bottom panel: which list, and whether it's open (shown below
    /// the main area whatever that shows).
    pub messages: MessageTab,
    pub messages_open: bool,
    /// Installed library folders (`~/.nvc/lib` and those that came with
    /// our installer), for the Libraries view.
    pub installed: Vec<String>,
    /// The package whose install stopped because Tcllib is missing, while
    /// the user is being asked whether to download it.
    pub tcllib_offer: Option<String>,
    /// The job running now is "Run all".
    running_all: bool,
    /// Where to put the cursor once this waveform has opened.
    pending_time: Option<(PathBuf, SimTime)>,
    /// The Waves tab.
    pub waves: WaveState,
    /// Source files open in editor tabs.
    pub editors: Editors,
    waker: Waker,
}

impl AppState {
    pub fn new(recent: RecentProjects) -> AppState {
        let nvc = locate_nvc(None).map_err(|error| error.to_string());
        let mut state = AppState {
            nvc,
            open: None,
            recent,
            session: Session::default(),
            job: None,
            selected_testbench: 0,
            selected_file: None,
            selected_problem: None,
            tab: MainTab::Waves,
            messages: MessageTab::Output,
            messages_open: true,
            installed: Vec::new(),
            tcllib_offer: None,
            running_all: false,
            pending_time: None,
            waves: WaveState::default(),
            editors: Editors::default(),
            waker: Arc::new(|| {}),
        };
        state.refresh_installed();
        // Why it's missing is shown in the window (see `StudioApp::nvc_banner`).
        state
    }

    /// Uses the nvc at `program` from now on, if it can be used. If not,
    /// says why in Output, keeps the nvc there was, and returns false.
    pub fn use_nvc(&mut self, program: &Path) -> bool {
        match locate_nvc(Some(program)) {
            Ok(install) => {
                self.nvc = Ok(install);
                self.refresh_installed();
                self.refresh_plan();
                true
            }
            Err(error) => {
                self.session.note(&format!("Can't use {}: {error}", program.display()), LogStyle::Error);
                self.show_messages(MessageTab::Output);
                false
            }
        }
    }

    /// Whether a build or run can start now.
    pub fn can_build(&self) -> bool {
        self.open.is_some() && self.nvc.is_ok() && !self.is_busy()
    }

    /// Sets how background work asks the window to redraw (the window
    /// passes egui's `request_repaint`).
    pub fn set_waker(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.waker = Arc::new(wake);
    }

    fn wake_fn(&self) -> impl Fn() + Send + Sync + 'static {
        let waker = self.waker.clone();
        move || waker()
    }

    /// Opens a waveform file in the Waves tab. Its layout is kept next to
    /// it, as `<file>.layout.toml`.
    pub fn open_waveform(&mut self, path: &Path) {
        let layout_file = PathBuf::from(format!("{}.layout.toml", path.display()));
        let wake = self.wake_fn();
        self.waves.open_with_layout(path, Some(layout_file), None, wake);
        self.tab = MainTab::Waves;
    }

    /// Shows the waveform a run just wrote. If it's the one already shown,
    /// it's reloaded keeping the whole setup; otherwise it opens with the
    /// testbench's layout from `<project>/layouts/`.
    fn open_run_waveform(&mut self, path: &Path) {
        if self.waves.wave.is_some() && self.waves.path().as_deref() == Some(path) {
            let wake = self.wake_fn();
            self.waves.reload(wake);
        } else {
            let layout_file = self.open.as_ref().map(|open| {
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                open.project.root.join("layouts").join(format!("{name}.toml"))
            });
            let wake = self.wake_fn();
            self.waves.open_with_layout(path, layout_file, None, wake);
        }
        self.tab = MainTab::Waves;
    }

    /// Takes in everything that has arrived from background work. Call
    /// once per frame.
    pub fn poll(&mut self) {
        self.poll_job();
        self.waves.poll();
        self.apply_pending_time();
        let now = std::time::Instant::now();
        self.waves.autosave(now);
        self.editors.check_disk(now);
        // While nvc runs it may be rewriting the file; the finished run
        // reloads it anyway.
        if !self.is_busy() {
            let wake = self.wake_fn();
            self.waves.check_file(now, wake);
        }
    }

    /// Opens a project from its `project.toml` (or the folder holding it).
    /// Problems are written to the log.
    pub fn open_project(&mut self, path: &Path) {
        match Project::load(path) {
            Ok(project) => {
                self.recent.add(&project.file);
                let message = format!("Opened {}", project.file.display());
                self.open = Some(OpenProject {
                    plan: Err("not planned yet".to_string()),
                    project,
                });
                self.selected_testbench = 0;
                self.selected_file = None;
                self.selected_problem = None;
                self.session.problems.clear();
                self.session.test_results.clear();
                self.refresh_plan();
                self.session.note(&message, LogStyle::Plain);
            }
            Err(error) => {
                // Forget projects that have gone, so the list stays useful.
                if !path.exists() {
                    self.recent.remove(path);
                }
                self.report_error(&error);
            }
        }
    }

    /// Creates a `project.toml` in `folder` and opens it. If there's one
    /// already, opens that instead.
    pub fn new_project(&mut self, folder: &Path) {
        let existing = folder.join(project::PROJECT_FILE_NAME);
        if existing.is_file() {
            self.session.note("This folder already has a project file; opening it.", LogStyle::Plain);
            self.open_project(&existing);
            return;
        }
        match create_project(folder) {
            Ok(project) => {
                let count = project.config.testbenches.len();
                self.session.note(
                    &format!("Created {} with {count} testbench(es) found automatically", project.file.display()),
                    LogStyle::Plain,
                );
                self.open_project(&project.file);
            }
            Err(error) => self.report_error(&error),
        }
    }

    pub fn close_project(&mut self) {
        self.open = None;
        self.selected_file = None;
        self.selected_problem = None;
        self.session.problems.clear();
        self.session.test_results.clear();
    }

    /// Works out the build plan again, e.g. after a build or an edit.
    pub fn refresh_plan(&mut self) {
        let version = match &self.nvc {
            Ok(install) => install.version.to_string(),
            // Without nvc we can still show files and compile order.
            Err(_) => String::new(),
        };
        if let Some(open) = &mut self.open {
            // Pick up edits to project.toml too.
            if let Ok(reloaded) = Project::load(&open.project.file) {
                open.project = reloaded;
            }
            open.plan = plan_build(&open.project, &version, false).map_err(|error| error.to_string());
        }
        // Keep a testbench that can still run selected, else the first.
        let runnable = self.runnable_testbenches();
        if !runnable.contains(&self.selected_testbench) {
            self.selected_testbench = runnable.first().copied().unwrap_or(0);
        }
    }

    /// The testbenches (indexes into the project's list) whose entity is
    /// in the project's files, so they can be run. Without a plan (e.g. a
    /// circular dependency) all are offered and the build explains.
    pub fn runnable_testbenches(&self) -> Vec<usize> {
        let Some(open) = &self.open else { return Vec::new() };
        let testbenches = &open.project.config.testbenches;
        match &open.plan {
            Ok(plan) => (0..testbenches.len())
                .filter(|&index| plan.library_of(&testbenches[index].top).is_some())
                .collect(),
            Err(_) => (0..testbenches.len()).collect(),
        }
    }

    /// Adds files to a library of the open project, keeping the comments
    /// in project.toml. Entities in them named like testbenches (`*_tb`,
    /// `tb_*`) are added to the testbench list.
    pub fn add_files(&mut self, library: &str, paths: &[PathBuf]) {
        let Some(open) = &self.open else { return };
        let root = open.project.root.clone();
        let project_file = open.project.file.clone();
        let known_testbenches: Vec<String> =
            open.project.config.testbenches.iter().map(|tb| tb.top.to_lowercase()).collect();

        let mut entries = Vec::new();
        let mut testbenches = Vec::new();
        for path in paths {
            let entry = project_entry(&root, path);
            if let Some(existing) = self.planned_file(Path::new(&entry)) {
                let message = if existing.source.library == library {
                    format!("{entry} is already in library {library}")
                } else {
                    format!("{entry} is already in library {}; a file can only be in one", existing.source.library)
                };
                self.session.note(&message, LogStyle::Warning);
                continue;
            }
            // An unreadable file is still added; the build will say why.
            if let Ok(bytes) = std::fs::read(path) {
                for unit in scan(&String::from_utf8_lossy(&bytes)).units {
                    let new = !known_testbenches.contains(&unit.name) && !testbenches.contains(&unit.name);
                    if unit.kind == UnitKind::Entity && looks_like_testbench(&unit.name) && new {
                        testbenches.push(unit.name);
                    }
                }
            }
            entries.push(entry);
        }
        if entries.is_empty() {
            self.show_messages(MessageTab::Output);
            return;
        }

        let result = project::add_files(&project_file, library, &entries)
            .and_then(|()| {
                if testbenches.is_empty() {
                    Ok(())
                } else {
                    project::add_testbenches(&project_file, &testbenches)
                }
            });
        match result {
            Ok(()) => {
                let mut message = format!("Added {} file(s) to library {library}", entries.len());
                if !testbenches.is_empty() {
                    message.push_str(&format!(", and testbench(es) {}", testbenches.join(", ")));
                }
                self.session.note(&message, LogStyle::Note);
                self.refresh_plan();
            }
            Err(error) => self.report_error(&error),
        }
    }

    /// Opens the bottom panel at `tab` (e.g. after a failed build).
    pub fn show_messages(&mut self, tab: MessageTab) {
        self.messages = tab;
        self.messages_open = true;
    }

    /// Takes a file out of the project (it stays on disk), keeping the
    /// comments in project.toml, and works out the plan again.
    pub fn remove_file(&mut self, library: &str, path: &Path) {
        let Some(open) = &self.open else { return };
        let project_file = open.project.file.clone();
        // Testbenches defined in this file go from the testbench list too,
        // unless they have settings, which would be lost: those stay in
        // project.toml, not offered until the file is back.
        let testbenches: Vec<String> = self
            .planned_file(path)
            .map(|file| {
                file.units
                    .iter()
                    .filter(|unit| unit.kind == UnitKind::Entity)
                    .filter(|unit| open.project.config.testbenches.iter().any(|tb| tb.top.eq_ignore_ascii_case(&unit.name)))
                    .filter(|unit| {
                        let mut entries = open.project.config.testbenches.iter().filter(|tb| tb.top.eq_ignore_ascii_case(&unit.name));
                        entries.all(|tb| *tb == TestbenchConfig::new(&tb.top))
                    })
                    .map(|unit| unit.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        let result = project::remove_file(&project_file, library, path).and_then(|()| {
            if testbenches.is_empty() {
                Ok(())
            } else {
                project::remove_testbenches(&project_file, &testbenches)
            }
        });
        match result {
            Ok(()) => {
                let mut message = format!("Removed {} from library {library} (the file is still on disk)", path.display());
                if !testbenches.is_empty() {
                    message.push_str(&format!(", and testbench(es) {}", testbenches.join(", ")));
                }
                self.session.note(&message, LogStyle::Note);
                if self.selected_file.as_deref().is_some_and(|selected| same_file(selected, path)) {
                    self.selected_file = None;
                }
                self.refresh_plan();
            }
            Err(error) => self.report_error(&error),
        }
    }

    /// Opens a source file in an editor tab and shows it. `path` may be
    /// relative to the project folder, as in the file list.
    pub fn open_source(&mut self, path: &Path) {
        self.open_source_at(path, None);
    }

    /// The same, at `line` (from 1) if given.
    pub fn open_source_at(&mut self, path: &Path, line: Option<usize>) {
        let full_path = match &self.open {
            Some(open) if path.is_relative() => open.project.root.join(path),
            _ => path.to_path_buf(),
        };
        let opened = match line {
            Some(line) => self.editors.open_at(&full_path, line),
            None => self.editors.open(&full_path),
        };
        match opened {
            Ok(()) => self.tab = MainTab::Source,
            Err(error) => {
                self.session
                    .note(&format!("Can't open {}: {error}", full_path.display()), LogStyle::Error);
                self.show_messages(MessageTab::Output);
            }
        }
    }

    /// Shows a source line that a message is about.
    pub fn open_location(&mut self, location: &Location) {
        self.open_source_at(&location.file, Some(location.line as usize));
    }

    /// Puts cursor A at the time a message was printed, in the waves of
    /// the testbench that printed it (opening them if need be).
    pub fn show_time(&mut self, link: &Link) {
        let Some(time) = link.time else { return };
        let path = match self.waves_of(link.testbench.as_deref()) {
            Ok(path) => path,
            Err(problem) => {
                self.session.note(&problem, LogStyle::Warning);
                self.show_messages(MessageTab::Output);
                return;
            }
        };
        if self.waves.path().as_ref() != Some(&path) {
            self.open_run_waveform(&path);
        }
        self.tab = MainTab::Waves;
        self.pending_time = Some((path, time));
        self.apply_pending_time();
    }

    /// The waveform file of a testbench's latest run, or why there's none.
    fn waves_of(&self, testbench: Option<&str>) -> Result<PathBuf, String> {
        let found = self.open.as_ref().and_then(|open| {
            let testbenches = &open.project.config.testbenches;
            let testbench = testbenches.iter().find(|tb| Some(tb.display_name()) == testbench)?;
            Some((testbench, open.project.root.join(open.project.wave_file(testbench))))
        });
        let Some((testbench, path)) = found else {
            return Err("The testbench this message came from isn't in the project any more".to_string());
        };
        let name = testbench.display_name();
        if self.session.current_test.as_deref() == Some(name) {
            Err(format!("{name} is still running; its waves can be shown when it has finished"))
        } else if !testbench.waves {
            Err(format!("{name} doesn't record waves. Turn on \"Record on every run\" in its settings and run it again"))
        } else if !path.is_file() {
            Err(format!("There are no waves for {name} yet: run it first"))
        } else {
            Ok(path)
        }
    }

    /// Moves the cursor once the waveform it's meant for has opened.
    fn apply_pending_time(&mut self) {
        let Some((path, time)) = &self.pending_time else { return };
        if self.waves.path().as_ref() != Some(path) || self.waves.error.is_some() {
            self.pending_time = None; // the user opened something else
        } else if self.waves.wave.is_some() {
            self.waves.cursors.primary = Some(*time);
            self.waves.centre_request = Some(*time);
            self.pending_time = None;
        }
    }

    /// Opens the settings of testbench `index` for editing.
    pub fn settings_form(&self, index: usize) -> Option<SettingsForm> {
        let open = self.open.as_ref()?;
        let testbench = open.project.config.testbenches.get(index)?;
        let is_top = |file: &&PlannedFile| {
            file.units.iter().any(|unit| unit.kind == UnitKind::Entity && unit.name.eq_ignore_ascii_case(&testbench.top))
        };
        // Without the source (say, it was removed) only the generics set
        // in the project file are listed.
        let source = open
            .plan
            .as_ref()
            .ok()
            .and_then(|plan| plan.files.iter().find(is_top))
            .and_then(|file| std::fs::read(open.project.root.join(&file.source.path)).ok())
            .unwrap_or_default();
        let generics = entity_generics(&String::from_utf8_lossy(&source), &testbench.top);
        Some(SettingsForm::new(testbench, generics))
    }

    pub fn save_testbench_settings(&mut self, settings: &TestbenchConfig) -> Result<(), String> {
        let open = self.open.as_ref().ok_or("No project is open")?;
        update_testbench(&open.project.file, settings).map_err(|error| error.to_string())?;
        self.refresh_plan();
        Ok(())
    }

    /// Opens the file declaring the signal at `path` (as in a waveform,
    /// e.g. `top_tb.dut.doubled`) at the declaring line.
    pub fn go_to_declaration(&mut self, path: &str) {
        let found = match &self.open {
            Some(open) => match &open.plan {
                Ok(plan) => project::find_declaration(&open.project, plan, path)
                    .map(|declaration| (open.project.root.join(&declaration.file), declaration.line)),
                Err(_) => None,
            },
            None => None,
        };
        let Some((file, line)) = found else {
            let message = format!(
                "Couldn't find where {path} is declared in this project's files (it may be in a library outside the project)"
            );
            self.session.note(&message, LogStyle::Warning);
            self.show_messages(MessageTab::Output);
            return;
        };
        self.open_source_at(&file, Some(line));
    }

    /// Saves the file in editor tab `index`. The file list then shows it
    /// needs compiling. If saving fails, the tab shows why; returns false.
    pub fn save_source(&mut self, index: usize) -> bool {
        let Some(file) = self.editors.files.get_mut(index) else { return false };
        match file.save() {
            Ok(()) => {
                self.refresh_plan();
                true
            }
            Err(error) => {
                file.save_error = Some(error.to_string());
                false
            }
        }
    }

    /// Saves every editor tab with changes. False if any couldn't be saved.
    pub fn save_all_sources(&mut self) -> bool {
        let mut all_saved = true;
        for index in 0..self.editors.files.len() {
            if self.editors.files[index].is_modified() {
                all_saved &= self.save_source(index);
            }
        }
        all_saved
    }

    pub fn refresh_installed(&mut self) {
        let dirs = self.nvc.as_ref().map(library_dirs).unwrap_or_default();
        self.installed = dirs.iter().flat_map(|dir| installed_libraries(dir)).collect();
        self.installed.sort();
        self.installed.dedup();
    }

    /// Whether a library called `name` is installed, for any VHDL standard:
    /// `osvvm` finds the folder `OSVVM.08`.
    pub fn is_installed(&self, name: &str) -> bool {
        self.installed.iter().any(|folder| {
            let library = folder.split('.').next().unwrap_or(folder);
            library.eq_ignore_ascii_case(name)
        })
    }

    /// Runs every testbench that can run, one after another.
    pub fn run_all_testbenches(&mut self) {
        let Some(open) = &self.open else { return };
        let testbenches: Vec<TestbenchConfig> = self
            .runnable_testbenches()
            .into_iter()
            .map(|index| open.project.config.testbenches[index].clone())
            .collect();
        if testbenches.is_empty() || !self.can_build() {
            return;
        }
        self.session.test_results.clear();
        self.start_job(Job::RunAll { testbenches });
        self.running_all = true;
        self.show_messages(MessageTab::Tests);
    }

    /// Chooses the testbench called `name` and shows the waves of its
    /// latest run (a click in the results table).
    pub fn show_test(&mut self, name: &str) {
        let Some(open) = &self.open else { return };
        let Some(index) = open.project.config.testbenches.iter().position(|tb| tb.display_name() == name) else { return };
        if !self.is_busy() {
            self.selected_testbench = index;
        }
        if let Some(file) = self.session.result_of(name).and_then(|result| result.wave_file.clone()) {
            if self.waves.path().as_ref() != Some(&file) {
                self.open_run_waveform(&file);
            }
            self.tab = MainTab::Waves;
        }
    }

    /// Selects testbench `top` and runs it (right-click → Run).
    pub fn run_testbench_named(&mut self, top: &str) {
        let Some(open) = &self.open else { return };
        let found = open.project.config.testbenches.iter().position(|tb| tb.top.eq_ignore_ascii_case(top));
        if let Some(index) = found {
            self.selected_testbench = index;
            if let Some(testbench) = self.selected_testbench().cloned() {
                self.start_job(Job::Run { testbench });
            }
        }
    }

    /// The testbench chosen in the toolbar, if there is one that can run.
    pub fn selected_testbench(&self) -> Option<&TestbenchConfig> {
        if !self.runnable_testbenches().contains(&self.selected_testbench) {
            return None;
        }
        let open = self.open.as_ref()?;
        open.project.config.testbenches.get(self.selected_testbench)
    }

    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    /// Starts a job in the background. `wake` asks the window to redraw;
    /// it's called from the worker thread whenever there's news.
    pub fn start_job(&mut self, job: Job) {
        if self.is_busy() {
            return; // the buttons are disabled; this is just a safeguard
        }
        let nvc = match &self.nvc {
            Ok(nvc) => nvc.clone(),
            Err(message) => {
                self.session.note(&format!("Can't start: nvc not found. {message}"), LogStyle::Error);
                return;
            }
        };
        let context = JobContext {
            project: self.open.as_ref().map(|open| open.project.clone()),
            nvc,
        };
        self.session.begin_job(&job.description());
        self.selected_problem = None;
        self.show_messages(MessageTab::Output);
        self.job = Some(RunningJob::start(job, context, self.wake_fn()));
    }

    /// The user's answer to `tcllib_offer`: download Tcllib and carry on
    /// with the install, or leave it.
    pub fn answer_tcllib_offer(&mut self, download: bool) {
        let Some(package) = self.tcllib_offer.take() else { return };
        if download {
            self.start_job(Job::Install {
                package,
                quartus_root: None,
                download_tcllib: true,
            });
        }
    }

    pub fn stop_job(&self) {
        if let Some(job) = &self.job {
            job.stop();
        }
    }

    /// Takes in whatever the worker has sent. Call once per frame.
    fn poll_job(&mut self) {
        let Some(job) = &self.job else { return };
        let mut finished = None;
        for message in job.take_messages() {
            match &message {
                WorkerMessage::Finished(outcome) => finished = Some(outcome.clone()),
                WorkerMessage::TcllibMissing { package } => self.tcllib_offer = Some(package.clone()),
                _ => {}
            }
            self.session.handle(message);
        }
        let Some(outcome) = finished else { return };
        self.job = None;
        self.refresh_plan();
        self.refresh_installed();
        if std::mem::take(&mut self.running_all) {
            self.show_messages(MessageTab::Tests);
        } else if self.session.error_count() > 0 {
            // After a failed build or run, show the errors straight away.
            self.show_messages(MessageTab::Problems);
        }
        // Also after a failed run: that's when waves are needed most.
        if let (false, Some(wave_file)) = (outcome.cancelled, &outcome.wave_file) {
            self.open_run_waveform(wave_file);
        }
    }

    /// Selects a problem and opens the line it's about.
    pub fn select_problem(&mut self, index: usize) {
        self.selected_problem = Some(index);
        let file = self.session.problems.get(index).and_then(|p| p.location.as_ref()).map(|l| l.file.clone());
        if let Some(file) = file
            && self.planned_file(&file).is_some()
        {
            self.selected_file = Some(file);
        }
        let link = self.session.problems.get(index).and_then(|problem| problem.link.clone());
        match link {
            Some(Link { location: Some(location), .. }) => self.open_location(&location),
            Some(link) => self.show_time(&link),
            None => {}
        }
    }

    /// The project file at `path` (as nvc printed it), if there is one.
    pub fn planned_file(&self, path: &Path) -> Option<&PlannedFile> {
        let plan = self.open.as_ref()?.plan.as_ref().ok()?;
        plan.files.iter().find(|file| same_file(&file.source.path, path))
    }

    fn report_error(&mut self, error: &ProjectError) {
        for line in error.to_string().lines() {
            self.session.note(line, LogStyle::Error);
        }
        self.show_messages(MessageTab::Output);
    }
}

/// Project files grouped by library, in the order the project file lists
/// the libraries. Each group's files are in compile order.
pub fn files_by_library<'a>(project: &'a Project, plan: &'a BuildPlan) -> Vec<(&'a str, Vec<&'a PlannedFile>)> {
    project
        .config
        .libraries
        .iter()
        .map(|library| {
            let files = plan.files.iter().filter(|f| f.source.library == library.name).collect();
            (library.name.as_str(), files)
        })
        .collect()
}

/// How a file is written in project.toml: relative to the project folder
/// if it's inside it, with `/` separators either way.
fn project_entry(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.to_string_lossy().replace('\\', "/")
}

/// True if two paths name the same project file, ignoring `/` vs `\`
/// (nvc prints `/`; Windows paths may use either).
pub fn same_file(a: &Path, b: &Path) -> bool {
    let normalise = |path: &Path| path.to_string_lossy().replace('\\', "/");
    normalise(a) == normalise(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// A copy of a test project from tests/vhdl/projects in a scratch folder.
    fn copy_of_project(name: &str, test_name: &str) -> PathBuf {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/vhdl/projects").join(name);
        let target = std::env::temp_dir().join("nvc-studio-tests").join(test_name);
        let _ = std::fs::remove_dir_all(&target);
        copy_folder(&source, &target);
        target
    }

    fn copy_folder(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                copy_folder(&entry.path(), &to.join(entry.file_name()));
            } else {
                std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }

    /// nvc runs started at the same moment can fail with "fstWriterCreate
    /// failed" (see project's real_build tests), so they take turns.
    static ONE_SIMULATION_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Runs a job the way the window does: start it, then poll whenever
    /// woken until it's done.
    fn run_to_completion(state: &mut AppState, job: Job) {
        let _turn = ONE_SIMULATION_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        run_until_done(state, |state| state.start_job(job));
    }

    /// Does `action`, then polls until the work it started is done.
    fn run_until_done(state: &mut AppState, action: impl FnOnce(&mut AppState)) {
        let (wake_sender, woken) = mpsc::channel();
        state.set_waker(move || {
            let _ = wake_sender.send(());
        });
        action(state);
        while state.is_busy() || state.waves.is_opening() {
            woken.recv_timeout(Duration::from_secs(60)).expect("job took too long");
            state.poll();
        }
    }

    fn nvc_available(state: &AppState) -> bool {
        match &state.nvc {
            Ok(_) => true,
            Err(_) if std::env::var_os("NVC_REQUIRED").is_some() => panic!("NVC_REQUIRED but nvc not found"),
            Err(message) => {
                eprintln!("skipping: {message}");
                false
            }
        }
    }

    #[test]
    fn same_file_ignores_slash_direction() {
        assert!(same_file(Path::new("src/a.vhd"), Path::new("src\\a.vhd")));
        assert!(!same_file(Path::new("src/a.vhd"), Path::new("src/b.vhd")));
    }

    #[test]
    fn opening_a_project_plans_it_and_remembers_it() {
        let folder = copy_of_project("three_libs", "app_opening_a_project");
        let mut state = AppState::new(RecentProjects::default());
        state.open_project(&folder);

        let open = state.open.as_ref().expect("project should open");
        let plan = open.plan.as_ref().expect("plan should work");
        assert_eq!(plan.files.len(), 6);
        assert_eq!(state.recent.paths(), std::slice::from_ref(&open.project.file));
        assert_eq!(state.selected_testbench().unwrap().top, "top_tb");

        let groups = files_by_library(&open.project, plan);
        let names: Vec<(&str, usize)> = groups.iter().map(|(name, files)| (*name, files.len())).collect();
        assert_eq!(names, [("tb_lib", 1), ("design_lib", 3), ("util_lib", 2)]);
    }

    #[test]
    fn editing_a_file_and_saving_marks_it_for_compiling() {
        let folder = copy_of_project("three_libs", "app_editing_a_file");
        let mut state = AppState::new(RecentProjects::default());
        state.open_project(&folder);
        // Compile everything first, so nothing needs compiling.
        let built = nvc_available(&state);
        if built {
            run_to_completion(&mut state, Job::Build { force: false });
        }
        let needs = |state: &AppState| state.planned_file(Path::new("src/b_adder.vhd")).unwrap().needs_compile;
        if built {
            assert!(!needs(&state));
        }

        state.open_source(Path::new("src/b_adder.vhd"));
        assert_eq!(state.tab, MainTab::Source);
        let file = state.editors.active_file().unwrap();
        assert!(file.text.contains("entity"));
        file.text.push_str("\n-- edited\n");
        assert_eq!(state.editors.modified_count(), 1);

        assert!(state.save_all_sources());
        assert_eq!(state.editors.modified_count(), 0);
        // (Saved with the file's own line ends, which depend on how git
        // checked it out.)
        let saved = std::fs::read_to_string(folder.join("src/b_adder.vhd")).unwrap();
        assert!(saved.replace("\r\n", "\n").ends_with("-- edited\n"), "{saved:?}");
        assert!(needs(&state), "the file list shows it needs compiling");

        state.open_source(Path::new("src/no_such_file.vhd"));
        assert_eq!(state.messages, MessageTab::Output);
        assert_eq!(state.session.log.last().unwrap().style, LogStyle::Error);
    }

    #[test]
    fn testbenches_follow_their_files_out_and_back_in() {
        let folder = copy_of_project("three_libs", "app_testbenches_follow_files");
        // A testbench without settings of its own (see the next test).
        let file = folder.join("project.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        let (plain, _) = text.split_once("generics = ").unwrap();
        std::fs::write(&file, plain).unwrap();
        let mut state = AppState::new(RecentProjects::default());
        state.open_project(&folder);
        assert_eq!(state.runnable_testbenches(), [0]);

        state.remove_file("tb_lib", Path::new("tb/top_tb.vhd"));
        let open = state.open.as_ref().unwrap();
        assert!(open.project.config.testbenches.is_empty(), "removed with its file");
        assert!(state.selected_testbench().is_none());
        assert!(state.runnable_testbenches().is_empty());

        state.add_files("tb_lib", &[folder.join("tb").join("top_tb.vhd")]);
        let open = state.open.as_ref().unwrap();
        let plan = open.plan.as_ref().unwrap();
        assert_eq!(plan.files.len(), 6, "back in the project");
        assert_eq!(open.project.config.testbenches[0].top, "top_tb", "and its testbench too");
        assert_eq!(state.selected_testbench().unwrap().top, "top_tb");
        let text = std::fs::read_to_string(folder.join("project.toml")).unwrap();
        assert!(!text.contains("exclude"), "un-excluded, not listed twice:\n{text}");

        // A new file in a folder no pattern covers is listed by name.
        std::fs::create_dir_all(folder.join("extra")).unwrap();
        std::fs::write(folder.join("extra").join("tb_extra.vhd"), "entity tb_extra is end;\n").unwrap();
        state.add_files("tb_lib", &[folder.join("extra").join("tb_extra.vhd")]);
        let open = state.open.as_ref().unwrap();
        assert!(open.plan.as_ref().unwrap().files.iter().any(|f| same_file(&f.source.path, Path::new("extra/tb_extra.vhd"))));
        assert_eq!(state.runnable_testbenches().len(), 2);

        // A file can't be in two libraries.
        state.add_files("design_lib", &[folder.join("extra").join("tb_extra.vhd")]);
        assert_eq!(state.session.log.last().unwrap().style, LogStyle::Warning);
    }

    #[test]
    fn a_testbench_whose_entity_is_gone_is_not_offered() {
        let folder = copy_of_project("three_libs", "app_testbench_entity_gone");
        let toml = std::fs::read_to_string(folder.join("project.toml")).unwrap();
        std::fs::write(folder.join("project.toml"), format!("{toml}\n[[testbench]]\ntop = \"gone_tb\"\n")).unwrap();
        let mut state = AppState::new(RecentProjects::default());
        state.open_project(&folder);
        assert_eq!(state.open.as_ref().unwrap().project.config.testbenches.len(), 2);
        assert_eq!(state.runnable_testbenches(), [0]);
        state.selected_testbench = 1;
        assert!(state.selected_testbench().is_none(), "Run is not offered for it");
    }

    #[test]
    fn right_click_run_selects_and_runs_the_testbench() {
        let folder = copy_of_project("three_libs", "app_right_click_run");
        let toml = std::fs::read_to_string(folder.join("project.toml")).unwrap();
        std::fs::write(folder.join("tb").join("other_tb.vhd"), "entity other_tb is end;\n").unwrap();
        std::fs::write(folder.join("project.toml"), format!("{toml}\n[[testbench]]\ntop = \"other_tb\"\n")).unwrap();
        let mut state = AppState::new(RecentProjects::default());
        state.open_project(&folder);
        state.selected_testbench = 1;
        if !nvc_available(&state) {
            return;
        }
        state.run_testbench_named("TOP_TB");
        assert_eq!(state.selected_testbench().unwrap().top, "top_tb");
        assert_eq!(state.job.as_ref().unwrap().description, "Run top_tb");
        state.stop_job();
    }

    #[test]
    fn go_to_declaration_opens_the_file_at_the_line() {
        let folder = copy_of_project("three_libs", "app_go_to_declaration");
        let mut state = AppState::new(RecentProjects::default());
        state.open_project(&folder);

        state.go_to_declaration("top_tb.dut.doubled");
        assert_eq!(state.tab, MainTab::Source);
        let file = state.editors.active_file().unwrap();
        assert!(file.path.ends_with("a_top.vhd"), "{}", file.path.display());
        let line = file.go_to_line.unwrap();
        assert!(file.text.lines().nth(line - 1).unwrap().contains("signal doubled"));

        state.go_to_declaration("top_tb.dut.u_adder.nothing");
        assert_eq!(state.session.log.last().unwrap().style, LogStyle::Warning);
    }

    #[test]
    fn removing_a_file_takes_it_out_of_the_project_only() {
        let folder = copy_of_project("three_libs", "app_removing_a_file");
        let mut state = AppState::new(RecentProjects::default());
        state.open_project(&folder);
        state.selected_file = Some(PathBuf::from("src/b_adder.vhd"));

        state.remove_file("design_lib", Path::new("src/b_adder.vhd"));
        let plan = state.open.as_ref().unwrap().plan.as_ref().unwrap();
        assert_eq!(plan.files.len(), 5);
        assert!(!plan.files.iter().any(|f| same_file(&f.source.path, Path::new("src/b_adder.vhd"))));
        assert!(folder.join("src/b_adder.vhd").is_file(), "the file stays on disk");
        assert_eq!(state.selected_file, None);
        let text = std::fs::read_to_string(folder.join("project.toml")).unwrap();
        assert!(text.contains("exclude = [\"src/b_adder.vhd\"]"), "{text}");
        assert!(text.starts_with("# A three-library design"), "comments kept");

        state.remove_file("no_such_lib", Path::new("x.vhd"));
        assert_eq!(state.session.log.last().unwrap().style, LogStyle::Error);
    }

    #[test]
    fn opening_a_missing_project_logs_an_error_and_forgets_it() {
        let mut state = AppState::new(RecentProjects::from_paths(vec!["no/such/project.toml".into()]));
        state.open_project(Path::new("no/such/project.toml"));
        assert!(state.open.is_none());
        assert!(state.recent.paths().is_empty());
        assert_eq!(state.session.log.last().unwrap().style, LogStyle::Error);
    }

    #[test]
    fn new_project_in_a_folder_finds_the_testbench() {
        let folder = copy_of_project("three_libs", "app_new_project");
        std::fs::remove_file(folder.join("project.toml")).unwrap();
        let mut state = AppState::new(RecentProjects::default());
        state.new_project(&folder);
        let open = state.open.as_ref().expect("project should be created and opened");
        assert_eq!(open.project.config.testbenches[0].top, "top_tb");
    }

    #[test]
    fn run_builds_then_simulates_in_the_background() {
        let mut state = AppState::new(RecentProjects::default());
        if !nvc_available(&state) {
            return;
        }
        let folder = copy_of_project("three_libs", "app_run_builds_then_simulates");
        state.open_project(&folder);

        let testbench = state.selected_testbench().unwrap().clone();
        run_to_completion(&mut state, Job::Run { testbench });

        let outcome = state.session.last_outcome.clone().unwrap();
        assert!(outcome.succeeded, "{:#?}", state.session.log);
        assert_eq!(outcome.summary, "top_tb PASSED");
        assert!(state.session.log.iter().any(|line| line.text.contains("y = 25")));
        let wave_line = state.session.log.iter().find(|line| line.text.starts_with("Waveform: "));
        assert!(wave_line.unwrap().text.ends_with("top_tb.fst"), "{:#?}", state.session.log);
        // The waveform opened in the Waves tab.
        assert_eq!(state.tab, MainTab::Waves);
        assert!(state.waves.wave.is_some(), "{:?}", state.waves.error);

        // nvc marks ports with their direction (shown as arrows).
        let wave = state.waves.wave.as_ref().unwrap();
        let direction = |path: &str| wave.direction(wave.find_signal(path).unwrap());
        assert_eq!(direction("top_tb.dut.x"), wave::PortDirection::In);
        assert_eq!(direction("top_tb.dut.y"), wave::PortDirection::Out);
        assert_eq!(direction("top_tb.x"), wave::PortDirection::Signal);

        // Set up the view, then run again: nvc rewrites the waveform the
        // app has open (which must not be locked), and the setup stays.
        let x = state.waves.wave.as_ref().unwrap().find_signal("top_tb.x").unwrap();
        state.waves.add(&[x], || {});
        state.waves.cursors.primary = Some(studio_core::SimTime::parse("5 ns").unwrap());
        let testbench = state.selected_testbench().unwrap().clone();
        run_to_completion(&mut state, Job::Run { testbench });
        assert!(state.session.last_outcome.as_ref().unwrap().succeeded, "{:#?}", state.session.log);
        assert!(state.waves.wave.is_some(), "{:?}", state.waves.error);
        assert_eq!(state.waves.list.signals().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["x"]);
        assert_eq!(state.waves.cursors.primary, studio_core::SimTime::parse("5 ns"));
        state.waves.save_layout_now();
        assert!(folder.join("layouts").join("top_tb.toml").is_file(), "layout saved in the project");
        // The plan was refreshed after the build: nothing left to compile.
        let plan = state.open.as_ref().unwrap().plan.as_ref().unwrap();
        assert_eq!(plan.compile_count(), 0);
    }

    #[test]
    fn failed_build_shows_problems_and_selects_the_file() {
        let mut state = AppState::new(RecentProjects::default());
        if !nvc_available(&state) {
            return;
        }
        let folder = copy_of_project("three_libs", "app_failed_build_shows_problems");
        let adder = folder.join("src/b_adder.vhd");
        let text = std::fs::read_to_string(&adder).unwrap().replace("sum <= a + b;", "sum <= a + c;");
        std::fs::write(&adder, text).unwrap();
        state.open_project(&folder);

        run_to_completion(&mut state, Job::Build { force: false });

        assert!(!state.session.last_outcome.as_ref().unwrap().succeeded);
        assert_eq!(state.messages, MessageTab::Problems);
        assert!(state.session.error_count() >= 1);
        state.select_problem(0);
        assert_eq!(state.selected_file.as_deref(), Some(Path::new("src/b_adder.vhd")));
    }

    #[test]
    fn testbench_settings_survive_removing_the_file() {
        let folder = copy_of_project("three_libs", "app_testbench_settings_survive");
        let mut state = AppState::new(RecentProjects::default());
        state.open_project(&folder);
        state.remove_file("tb_lib", Path::new("tb/top_tb.vhd"));
        assert!(state.runnable_testbenches().is_empty(), "not offered without its file");
        state.add_files("tb_lib", &[folder.join("tb").join("top_tb.vhd")]);
        assert_eq!(state.runnable_testbenches().len(), 1);
        assert_eq!(state.selected_testbench().unwrap().generics["OFFSET"], "5");
    }

    #[test]
    fn testbench_settings_are_read_and_saved() {
        let folder = copy_of_project("three_libs", "app_testbench_settings");
        let mut state = AppState::new(RecentProjects::default());
        state.open_project(&folder);

        let mut form = state.settings_form(0).unwrap();
        assert_eq!(form.testbench_name(), "top_tb");
        let offset = &mut form.generics[0];
        let declared = offset.declared.as_ref().expect("found in the source");
        assert_eq!((declared.vhdl_type.as_str(), declared.default.as_deref()), ("integer", Some("0")));
        assert_eq!(offset.value, "5");
        offset.value = "-3".to_string();
        form.stop_time = "500 ns".to_string();
        state.save_testbench_settings(&form.settings().unwrap()).unwrap();

        let testbench = state.selected_testbench().unwrap();
        assert_eq!(testbench.generics["OFFSET"], "-3");
        assert_eq!(testbench.stop_time, SimTime::parse("500 ns"));
        let text = std::fs::read_to_string(folder.join("project.toml")).unwrap();
        assert!(text.starts_with("# A three-library design"), "comments stay:\n{text}");
        assert!(state.settings_form(7).is_none());
    }

    #[test]
    fn run_all_then_follow_the_failure() {
        let mut state = AppState::new(RecentProjects::default());
        if !nvc_available(&state) {
            return;
        }
        let folder = copy_of_project("three_libs", "app_run_all");
        let bad = "entity bad_tb is end;\narchitecture sim of bad_tb is\n  signal s : bit;\nbegin\n  process begin\n    \
                   s <= '1'; wait for 7 ns;\n    report \"off by one\" severity error;\n    wait for 5 ns;\n    wait;\n  \
                   end process;\nend;\n";
        std::fs::write(folder.join("tb/bad_tb.vhd"), bad).unwrap();
        state.open_project(&folder);
        state.add_files("tb_lib", &[folder.join("tb").join("bad_tb.vhd")]);
        project::add_testbenches(&folder.join("project.toml"), &["bad_tb".to_string()]).unwrap();
        state.refresh_plan();
        assert_eq!(state.runnable_testbenches().len(), 2);

        let _turn = ONE_SIMULATION_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        run_until_done(&mut state, AppState::run_all_testbenches);
        assert_eq!(state.messages, MessageTab::Tests);
        assert_eq!(state.session.last_outcome.as_ref().unwrap().summary, "1 passed, 1 failed");
        assert_eq!(state.session.result_of("top_tb").unwrap().status, project::TestStatus::Passed);
        assert_eq!(state.session.result_of("bad_tb").unwrap().details, "At 7 ns: off by one");

        // Its time, in its own waves, which have to be opened first.
        let problem = state.session.problems[0].clone();
        assert_eq!(problem.message, "off by one");
        run_until_done(&mut state, |state| state.show_time(problem.link.as_ref().unwrap()));
        assert_eq!(state.waves.path(), state.session.result_of("bad_tb").unwrap().wave_file);
        assert_eq!(state.waves.cursors.primary, SimTime::parse("7 ns"));
        assert_eq!(state.tab, MainTab::Waves);

        // Its line, in the source.
        state.select_problem(0);
        assert_eq!(state.tab, MainTab::Source);
        let file = state.editors.active_file().unwrap();
        assert!(file.path.ends_with("bad_tb.vhd"));
        assert_eq!(file.go_to_line, Some(7));

        // The other testbench's waves, from the results table.
        run_until_done(&mut state, |state| state.show_test("top_tb"));
        assert_eq!(state.selected_testbench().unwrap().top, "top_tb");
        assert_eq!(state.waves.path(), state.session.result_of("top_tb").unwrap().wave_file);

        // Running one again replaces only its own result, and a failed
        // run opens its waves too.
        run_until_done(&mut state, |state| state.run_testbench_named("bad_tb"));
        assert_eq!(state.session.test_results.len(), 2);
        assert_eq!(state.messages, MessageTab::Problems);
        assert_eq!(state.waves.path(), state.session.result_of("bad_tb").unwrap().wave_file);

        // Without recorded waves it says so rather than showing old ones.
        let mut settings = state.selected_testbench().unwrap().clone();
        settings.waves = false;
        state.save_testbench_settings(&settings).unwrap();
        state.show_time(problem.link.as_ref().unwrap());
        assert!(state.session.log.last().unwrap().text.contains("doesn't record waves"));
    }

    #[test]
    fn an_installed_library_is_found_whatever_its_standard() {
        let mut state = AppState::new(RecentProjects::default());
        state.installed = vec!["OSVVM.08".to_string(), "lpm".to_string()];
        assert!(state.is_installed("osvvm"));
        assert!(state.is_installed("lpm"));
        assert!(!state.is_installed("uvvm_util"));
    }

    #[test]
    fn a_wrong_nvc_program_is_reported_and_not_used() {
        let mut state = AppState::new(RecentProjects::default());
        let before = state.nvc.clone();
        assert!(!state.use_nvc(Path::new("no/such/nvc")));
        assert_eq!(state.nvc.is_ok(), before.is_ok());
        assert_eq!(state.session.log.last().unwrap().style, LogStyle::Error);
        assert_eq!(state.messages, MessageTab::Output);
        assert!(!state.can_build(), "nothing to build without a project");
    }
}

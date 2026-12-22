//! The window's frame: toolbar, sidebar, tabs, bottom panel and status
//! bar. The parts are drawn in `menus.rs`, `sidebar.rs`, `messages.rs`,
//! `wave_ui.rs` and `editor_ui.rs`. All decisions live in `state.rs`;
//! drawing code only lays out widgets and calls `AppState` methods when
//! they're clicked.
//!
//! egui is "immediate mode": the whole window is redrawn from the current
//! state every frame, a bit like a combinational block re-evaluating its
//! outputs whenever an input changes. There are no widget objects to keep
//! in sync.

use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::{self, Frame, Margin, RichText};

use crate::editor_ui::{CloseRequest, FindBar};
use crate::icons::{Icon, IconButton, TabAction, tab};
use crate::recent::RecentProjects;
use crate::settings_form::SettingsForm;
use crate::sidebar::{Sidebar, SidebarView};
use crate::state::{AppState, MainTab};
use crate::theme;
use crate::worker::Job;

/// Key under which the recent projects list is saved between runs.
const RECENT_PROJECTS_KEY: &str = "recent_projects";
/// Key for the nvc program the user pointed us at, if they did.
const NVC_PROGRAM_KEY: &str = "nvc_program";
/// Key for the widths of the wave view's columns.
const COLUMNS_KEY: &str = "wave_columns";
const NVC_DOWNLOAD_PAGE: &str = "https://github.com/nickg/nvc/releases";

pub struct StudioApp {
    pub state: AppState,
    /// Last title sent to the window, so it's only updated on change.
    title: String,
    /// A tab or the window waiting for "save your changes?".
    close_request: Option<CloseRequest>,
    /// The user answered that question for the window: let it close.
    allow_close: bool,
    find: FindBar,
    /// The testbench settings dialog, while it's open.
    pub settings: Option<SettingsForm>,
    pub sidebar: Sidebar,
    /// A waveform was open last frame (see `offer_signals`).
    had_waveform: bool,
    /// The last frame whose shortcuts were acted on.
    keys_handled_in_frame: Option<u64>,
    /// nvc chosen with "Locate nvc…", remembered between runs.
    nvc_program: Option<PathBuf>,
}

impl StudioApp {
    /// `project_to_open` comes from the command line; without one, the
    /// most recent project is reopened.
    pub fn new(creation_context: &eframe::CreationContext<'_>, project_to_open: Option<PathBuf>) -> StudioApp {
        let mut saved: Vec<PathBuf> = creation_context
            .storage
            .and_then(|storage| eframe::get_value(storage, RECENT_PROJECTS_KEY))
            .unwrap_or_default();
        // Drop projects that have been deleted or moved since last time.
        saved.retain(|path| path.is_file());
        let mut state = AppState::new(RecentProjects::from_paths(saved));
        let nvc_program: Option<PathBuf> =
            creation_context.storage.and_then(|storage| eframe::get_value(storage, NVC_PROGRAM_KEY).flatten());
        if let Some(program) = &nvc_program {
            // If it has gone, the nvc found the usual way (if any) stays.
            state.use_nvc(program);
        }
        state.waves.columns =
            creation_context.storage.and_then(|storage| eframe::get_value(storage, COLUMNS_KEY)).unwrap_or_default();
        theme::apply(&creation_context.egui_ctx);
        // Background work asks egui to redraw when it has news.
        let ctx = creation_context.egui_ctx.clone();
        state.set_waker(move || ctx.request_repaint());

        if let Some(path) = project_to_open {
            // A waveform file opens in the Waves tab; anything else is
            // taken to be a project file or folder.
            if is_waveform_file(&path) {
                state.open_waveform(&path);
            } else {
                state.open_project(&path);
            }
        } else if let Some(last) = state.recent.paths().first().cloned()
            && last.is_file()
        {
            // Reopen the last project, like most IDEs do.
            state.open_project(&last);
        }
        StudioApp {
            state,
            title: String::new(),
            close_request: None,
            allow_close: false,
            find: FindBar::default(),
            settings: None,
            sidebar: Sidebar::new(),
            had_waveform: false,
            keys_handled_in_frame: None,
            nvc_program,
        }
    }

    /// Opens a waveform file dropped onto the window.
    fn open_dropped_waveforms(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if let Some(path) = dropped.iter().find(|p| is_waveform_file(p)) {
            self.state.open_waveform(path);
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match &self.state.open {
            Some(open) => format!("{} — {}", open.project.config.project.name, studio_core::PRODUCT_NAME),
            None => studio_core::PRODUCT_NAME.to_string(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            let menu = ui.add(IconButton::new(Icon::Menu, "Menu").icon_only()).on_hover_text("Projects, waveforms and files");
            egui::Popup::menu(&menu).show(|ui| self.main_menu(ui));
            if let Some(open) = &self.state.open {
                ui.strong(&open.project.config.project.name).on_hover_text(open.project.root.display().to_string());
            }
            ui.separator();
            self.testbench_picker(ui);
            let choice = self.state.selected_testbench().is_some().then_some(self.state.selected_testbench);
            let button = IconButton::new(Icon::Settings, "Testbench settings").icon_only();
            if ui
                .add_enabled(choice.is_some() && !self.state.is_busy(), button)
                .on_hover_text("This testbench's generics, stop time and options")
                .clicked()
            {
                self.settings = choice.and_then(|index| self.state.settings_form(index));
            }
            self.run_or_stop_button(ui);
            let build = ui.add_enabled(self.state.can_build(), IconButton::new(Icon::Build, "Build"));
            if build.on_hover_text("Compile what changed, in dependency order (F7)").clicked() {
                self.state.start_job(Job::Build { force: false });
            }
            let can_run = self.state.can_build() && !self.state.runnable_testbenches().is_empty();
            let run_all = ui.add_enabled(can_run, IconButton::new(Icon::RunAll, "Run all"));
            if run_all.on_hover_text("Build, then run every testbench and list the results").clicked() {
                self.state.run_all_testbenches();
            }
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let theme = ui.add(IconButton::new(Icon::Theme, "Theme").icon_only());
                if theme.on_hover_text("Switch between dark and light").clicked() {
                    theme::toggle(ui.ctx());
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| self.status(ui));
            });
        });
    }

    /// Run; while a job is running the same place holds Stop.
    fn run_or_stop_button(&mut self, ui: &mut egui::Ui) {
        if let Some(job) = &self.state.job {
            let hint = format!("Stop: {}", job.description);
            let button = IconButton::new(Icon::Stop, "Stop").primary();
            if ui.add_enabled(!job.is_stopping(), button).on_hover_text(hint).clicked() {
                self.state.stop_job();
            }
            return;
        }
        let testbench = self.state.selected_testbench().cloned();
        let enabled = testbench.is_some() && self.state.can_build();
        if ui
            .add_enabled(enabled, IconButton::new(Icon::Run, "Run").primary())
            .on_hover_text("Build, then elaborate and run the testbench (F5)")
            .clicked()
            && let Some(testbench) = testbench
        {
            self.state.start_job(Job::Run { testbench });
        }
    }

    fn testbench_picker(&mut self, ui: &mut egui::Ui) {
        // Only testbenches whose entity is in the project (see
        // `runnable_testbenches`), as (index, name).
        let choices: Vec<(usize, String)> = match &self.state.open {
            Some(open) => self
                .state
                .runnable_testbenches()
                .into_iter()
                .map(|index| (index, open.project.config.testbenches[index].display_name().to_string()))
                .collect(),
            None => Vec::new(),
        };
        let selected_text = self
            .state
            .selected_testbench()
            .map(|tb| tb.display_name().to_string())
            .unwrap_or_else(|| "(no testbenches)".to_string());
        ui.add_enabled_ui(!choices.is_empty() && !self.state.is_busy(), |ui| {
            egui::ComboBox::from_id_salt("testbench")
                .selected_text(selected_text)
                .width(180.0)
                .show_ui(ui, |ui| {
                    for (index, name) in &choices {
                        ui.selectable_value(&mut self.state.selected_testbench, *index, name);
                    }
                });
        });
    }

    /// What's happening now, or how the last job ended.
    fn status(&self, ui: &mut egui::Ui) {
        let session = &self.state.session;
        if let Some(progress) = &session.progress {
            ui.spinner();
            ui.add(egui::Label::new(progress).truncate());
        } else if let Some(outcome) = &session.last_outcome {
            let colour = if outcome.succeeded {
                theme::success(ui.visuals())
            } else if outcome.cancelled {
                ui.visuals().warn_fg_color
            } else {
                ui.visuals().error_fg_color
            };
            // Cut off if it's too long, so it never covers the theme button.
            let summary = RichText::new(&outcome.summary).color(colour).strong();
            ui.add(egui::Label::new(summary).truncate()).on_hover_text(&outcome.summary);
        }
    }

    /// Shown under the toolbar while there's no usable nvc.
    fn nvc_banner(&mut self, ui: &mut egui::Ui) {
        let Err(message) = &self.state.nvc else { return };
        let message = message.clone();
        ui.horizontal_centered(|ui| {
            let warning = RichText::new("nvc isn't installed, or couldn't be used").color(ui.visuals().warn_fg_color).strong();
            ui.label(warning).on_hover_text(message);
            ui.weak("You can still edit files and open waveforms.");
            if ui.button("Locate nvc…").on_hover_text("Choose the nvc program on this computer").clicked()
                && let Some(program) = rfd::FileDialog::new().set_title("Choose the nvc program").pick_file()
                && self.state.use_nvc(&program)
            {
                self.nvc_program = Some(program);
            }
            if ui.button("Download page").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(NVC_DOWNLOAD_PAGE));
            }
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            match &self.state.nvc {
                Ok(install) => {
                    ui.weak(format!("nvc {}", install.version)).on_hover_text(install.program.display().to_string());
                }
                Err(message) => {
                    ui.colored_label(ui.visuals().warn_fg_color, "nvc not found").on_hover_text(message);
                }
            }
            if self.state.tab == MainTab::Waves && self.state.waves.wave.is_some() {
                ui.separator();
                crate::wave_ui::cursor_bar(ui, &mut self.state.waves);
            }
        });
    }

    /// The first tab is always the waves; source files follow it.
    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.x = 0.0;
        // Many open files scroll sideways rather than widening the window.
        egui::ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let path = self.state.waves.path();
                let name = path.as_ref().and_then(|path| path.file_stem()).map(|name| name.to_string_lossy());
                let title = name.map_or("Waves".to_string(), |name| format!("{name} waves"));
                let hover = path.as_ref().map_or("The waveform view".to_string(), |path| path.display().to_string());
                let selected = self.state.tab == MainTab::Waves;
                if tab(ui, &title, &hover, selected, false) == Some(TabAction::Show) {
                    self.state.tab = MainTab::Waves;
                }
                crate::editor_ui::tab_buttons(ui, &mut self.state, &mut self.close_request);
            });
        });
    }

    /// When a waveform with nothing shown yet opens, brings up its signal
    /// list, since picking signals is the next thing to do.
    fn offer_signals(&mut self) {
        let has_waveform = self.state.waves.wave.is_some();
        if has_waveform && !self.had_waveform && self.state.waves.list.is_empty() {
            self.sidebar.show(SidebarView::Signals);
        }
        self.had_waveform = has_waveform;
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.state.poll();
        // Closing the window with unsaved edits: ask first.
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.state.editors.modified_count() > 0
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_request = Some(CloseRequest::Window);
        }
        self.open_dropped_waveforms(&ctx);
        self.update_title(&ctx);
        // While a job runs, keep the spinner turning even between messages.
        if self.state.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        self.offer_signals();
        // egui may draw a frame twice to settle its layout, and both
        // passes see the same keys; act on them only once.
        let frame_number = ctx.cumulative_frame_nr();
        let dialog_open = self.close_request.is_some() || self.state.tcllib_offer.is_some() || self.settings.is_some();
        if self.keys_handled_in_frame != Some(frame_number) && !dialog_open {
            self.keys_handled_in_frame = Some(frame_number);
            crate::shortcuts::handle(&ctx, &mut self.state);
        }

        let fill = ui.visuals().panel_fill;
        let frame = |x: i8, y: i8| Frame::new().fill(fill).inner_margin(Margin::symmetric(x, y));
        egui::Panel::top("toolbar").exact_size(46.0).frame(frame(8, 0)).show(ui, |ui| self.toolbar(ui));
        if self.state.nvc.is_err() {
            let banner = Frame::new().fill(ui.visuals().faint_bg_color).inner_margin(Margin::symmetric(12, 0));
            egui::Panel::top("nvc_banner").exact_size(40.0).frame(banner).show(ui, |ui| self.nvc_banner(ui));
        }
        egui::Panel::bottom("status").exact_size(30.0).frame(frame(10, 0)).show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("rail").exact_size(60.0).frame(frame(5, 6)).show(ui, |ui| self.rail(ui));
        // Sizes chosen in a big window mustn't fill a small one.
        let window = ctx.content_rect().size();
        if self.sidebar.open {
            egui::Panel::left("sidebar")
                .resizable(true)
                .default_size(244.0)
                .min_size(150.0)
                .max_size(window.x * 0.45)
                .frame(frame(8, 6))
                .show(ui, |ui| self.sidebar_panel(ui));
        }
        // Open and hidden are separate panels, so reopening brings back
        // the height it had, not the hidden one.
        let messages_id = if self.state.messages_open { "messages" } else { "messages_hidden" };
        egui::Panel::bottom(messages_id)
            .resizable(self.state.messages_open)
            .default_size(220.0)
            .min_size(if self.state.messages_open { 120.0 } else { 0.0 })
            .max_size(window.y * 0.5)
            .show(ui, |ui| self.messages_panel(ui));
        egui::Panel::top("tabs").exact_size(34.0).frame(frame(0, 0)).show(ui, |ui| self.tab_strip(ui));
        let main_frame = Frame::new().fill(ui.visuals().faint_bg_color).inner_margin(Margin::symmetric(6, 5));
        egui::CentralPanel::default().frame(main_frame).show(ui, |ui| match self.state.tab {
            MainTab::Waves => crate::wave_ui::waves_tab(ui, &mut self.state),
            MainTab::Source => crate::editor_ui::editor_view(ui, &mut self.state, &mut self.find),
        });
        crate::tcllib_dialog::show(&ctx, &mut self.state);
        crate::settings_dialog::show(&ctx, &mut self.state, &mut self.settings);
        crate::editor_ui::unsaved_changes_dialog(&ctx, &mut self.state, &mut self.close_request, &mut self.allow_close);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, RECENT_PROJECTS_KEY, &self.state.recent.paths().to_vec());
        eframe::set_value(storage, NVC_PROGRAM_KEY, &self.nvc_program);
        eframe::set_value(storage, COLUMNS_KEY, &self.state.waves.columns);
    }

    fn on_exit(&mut self) {
        self.state.waves.save_layout_now();
        // Don't leave nvc running after the window closes.
        if let Some(job) = &self.state.job {
            job.stop_and_wait(Duration::from_secs(3));
        }
    }
}

/// True for files with a waveform extension (.fst, .vcd, .ghw).
fn is_waveform_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| wave::SUPPORTED_EXTENSIONS.contains(&e.to_lowercase().as_str()))
}

//! The left side of the window: a strip of icons, and the panel they
//! switch between (Files, Design, Signals, Tests, Libraries).

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use project::{HierarchyNode, PlannedFile, design_hierarchy};

use crate::icons::{Icon, IconButton, rail_button};
use crate::session::LogStyle;
use crate::state::{MessageTab, files_by_library, same_file};
use crate::ui::StudioApp;
use crate::worker::Job;

/// Packages offered under Libraries. nvc can install more (see
/// `cli install`); these are the common verification libraries.
/// Package, name to show, and one of its libraries (to tell if it's there).
const LIBRARY_PACKAGES: [(&str, &str, &str); 2] = [("osvvm", "OSVVM", "osvvm"), ("uvvm", "UVVM", "uvvm_util")];

/// What the sidebar can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarView {
    /// Files grouped by library, in compile order.
    Files,
    /// Each testbench with the entities it instantiates below it.
    Design,
    /// The open waveform's signals, to add to the waves.
    Signals,
    /// The project's testbenches.
    Tests,
    /// Verification and vendor libraries.
    Libraries,
}

impl SidebarView {
    const ALL: [(SidebarView, Icon, &'static str, &'static str); 5] = [
        (SidebarView::Files, Icon::Files, "Files", "Files by library, in compile order"),
        (SidebarView::Design, Icon::Design, "Design", "Each testbench, and the entities it instantiates below it"),
        (SidebarView::Signals, Icon::Signals, "Signals", "Signals in the open waveform"),
        (SidebarView::Tests, Icon::Tests, "Tests", "The project's testbenches"),
        (SidebarView::Libraries, Icon::Libraries, "Libraries", "Install OSVVM, UVVM or Quartus libraries"),
    ];
}

/// Which view the sidebar shows, and whether it's open at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sidebar {
    pub view: SidebarView,
    pub open: bool,
}

impl Sidebar {
    pub fn new() -> Sidebar {
        Sidebar { view: SidebarView::Files, open: true }
    }

    /// An icon was clicked: show its view, or hide the sidebar if that
    /// view is already showing.
    fn click(&mut self, view: SidebarView) {
        self.open = !(self.open && self.view == view);
        self.view = view;
    }

    pub fn show(&mut self, view: SidebarView) {
        *self = Sidebar { view, open: true };
    }
}

impl StudioApp {
    /// The strip of icons at the far left.
    pub fn rail(&mut self, ui: &mut egui::Ui) {
        for (view, icon, name, hint) in SidebarView::ALL {
            let selected = self.sidebar.open && self.sidebar.view == view;
            let hint = if selected { format!("{hint} (click to hide)") } else { hint.to_string() };
            if rail_button(ui, icon, name, selected).on_hover_text(hint).clicked() {
                self.sidebar.click(view);
            }
        }
    }

    pub fn sidebar_panel(&mut self, ui: &mut egui::Ui) {
        // Keep the width the user gave it, however little there is to show.
        ui.set_min_width(ui.available_width());
        // Lists sit closer together than buttons do.
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().interact_size.y = 22.0;
        match self.sidebar.view {
            SidebarView::Files => self.files_view(ui),
            SidebarView::Design => self.design_view(ui),
            SidebarView::Signals => {
                title(ui, "Signals");
                crate::wave_ui::signals_panel(ui, &mut self.state);
            }
            SidebarView::Tests => self.tests_view(ui),
            SidebarView::Libraries => self.libraries_view(ui),
        }
    }

    /// Without a project or a build plan the project views have nothing
    /// to list: says why, and returns false.
    fn has_plan(&self, ui: &mut egui::Ui) -> bool {
        match self.state.open.as_ref().map(|open| &open.plan) {
            None => {
                ui.weak("No project open");
                false
            }
            Some(Err(message)) => {
                ui.colored_label(ui.visuals().error_fg_color, message);
                false
            }
            Some(Ok(_)) => true,
        }
    }

    fn files_view(&mut self, ui: &mut egui::Ui) {
        title(ui, "Files");
        if !self.has_plan(ui) {
            return;
        }
        let Some(open) = &self.state.open else { return };
        let Ok(plan) = &open.plan else { return };
        let stale = plan.compile_count();
        if stale > 0 {
            ui.weak(format!("• {stale} file(s) need compiling"));
        }
        let busy = self.state.is_busy();
        let mut clicked: Option<PathBuf> = None;
        let mut double_clicked: Option<PathBuf> = None;
        let mut remove: Option<(String, PathBuf)> = None;
        let mut add_to: Option<String> = None;
        let mut run: Option<String> = None;
        let testbench_tops: Vec<String> = self
            .state
            .runnable_testbenches()
            .into_iter()
            .map(|index| open.project.config.testbenches[index].top.to_lowercase())
            .collect();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (library, files) in files_by_library(&open.project, plan) {
                let header = egui::CollapsingHeader::new(RichText::new(library).strong())
                    .id_salt(library)
                    .default_open(true)
                    .show(ui, |ui| {
                        if files.is_empty() {
                            ui.weak("(no files)");
                        }
                        for file in files {
                            let selected = self
                                .state
                                .selected_file
                                .as_deref()
                                .is_some_and(|path| same_file(path, &file.source.path));
                            let row = file_row(ui, file, selected);
                            if row.clicked() {
                                clicked = Some(file.source.path.clone());
                            }
                            if row.double_clicked() {
                                double_clicked = Some(file.source.path.clone());
                            }
                            row.context_menu(|ui| {
                                // The testbenches this file defines.
                                for unit in &file.units {
                                    if unit.kind == project::UnitKind::Entity && testbench_tops.contains(&unit.name) {
                                        let button = egui::Button::new(format!("▶ Run {}", unit.name));
                                        if ui
                                            .add_enabled(!busy, button)
                                            .on_hover_text("Build, then elaborate and run this testbench")
                                            .clicked()
                                        {
                                            run = Some(unit.name.clone());
                                            ui.close();
                                        }
                                    }
                                }
                                // Not while building: the build is using the file list.
                                if ui
                                    .add_enabled(!busy, egui::Button::new("Remove from project"))
                                    .on_hover_text("Takes it out of project.toml. The file stays on disk.")
                                    .clicked()
                                {
                                    remove = Some((file.source.library.clone(), file.source.path.clone()));
                                    ui.close();
                                }
                            });
                        }
                    });
                header.header_response.context_menu(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new("Add files…")).clicked() {
                        add_to = Some(library.to_string());
                        ui.close();
                    }
                });
            }
        });
        if clicked.is_some() {
            self.state.selected_file = clicked;
        }
        if let Some(path) = double_clicked {
            self.state.open_source(&path);
        }
        if let Some((library, path)) = remove {
            self.state.remove_file(&library, &path);
        }
        if let Some(library) = add_to {
            self.add_files_to(&library);
        }
        if let Some(top) = run {
            self.state.run_testbench_named(&top);
        }
    }

    fn design_view(&mut self, ui: &mut egui::Ui) {
        title(ui, "Design");
        if !self.has_plan(ui) {
            return;
        }
        let Some(open) = &self.state.open else { return };
        let Ok(plan) = &open.plan else { return };
        let trees: Vec<HierarchyNode> = self
            .state
            .runnable_testbenches()
            .into_iter()
            .filter_map(|index| design_hierarchy(plan, &open.project.config.testbenches[index].top))
            .collect();
        let mut picked = PickedFile::default();
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            if trees.is_empty() {
                ui.weak("No testbenches. Entities named *_tb or tb_* become testbenches when their file is added.");
            }
            for tree in &trees {
                hierarchy_node(ui, tree, egui::Id::new("hierarchy"), self.state.selected_file.as_deref(), &mut picked);
            }
        });
        if picked.clicked.is_some() {
            self.state.selected_file = picked.clicked;
        }
        if let Some(path) = picked.double_clicked {
            self.state.open_source(&path);
        }
        if let Some(top) = picked.run {
            self.state.run_testbench_named(&top);
        }
    }

    /// The testbenches: click to choose one for the toolbar, or run it.
    fn tests_view(&mut self, ui: &mut egui::Ui) {
        title(ui, "Tests");
        if !self.has_plan(ui) {
            return;
        }
        let Some(open) = &self.state.open else { return };
        let testbenches: Vec<(usize, String, String)> = self
            .state
            .runnable_testbenches()
            .into_iter()
            .map(|index| {
                let testbench = &open.project.config.testbenches[index];
                (index, testbench.display_name().to_string(), testbench.top.clone())
            })
            .collect();
        if testbenches.is_empty() {
            ui.weak("No testbenches. Entities named *_tb or tb_* become testbenches when their file is added.");
        }
        let can_build = self.state.can_build();
        let mut run = None;
        let mut settings = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (index, name, top) in &testbenches {
                ui.horizontal(|ui| {
                    let run_name = format!("Run {name}");
                    let button = IconButton::new(Icon::Run, &run_name).icon_only();
                    if ui.add_enabled(can_build, button).on_hover_text("Build, then run this testbench").clicked() {
                        run = Some(top.clone());
                    }
                    let selected = self.state.selected_testbench == *index;
                    let (result, colour) = crate::messages::result_text(ui.visuals(), &self.state.session, name);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.colored_label(colour, result);
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let button = egui::Button::selectable(selected, name).truncate();
                            let row = ui.add_enabled(!self.state.is_busy(), button);
                            if row.clicked() {
                                self.state.selected_testbench = *index;
                            }
                            row.context_menu(|ui| {
                                if ui.button("Settings…").clicked() {
                                    settings = Some(*index);
                                }
                            });
                        });
                    });
                });
            }
        });
        if let Some(top) = run {
            self.state.run_testbench_named(&top);
        }
        if let Some(index) = settings {
            self.settings = self.state.settings_form(index);
        }
    }

    fn libraries_view(&mut self, ui: &mut egui::Ui) {
        title(ui, "Libraries");
        ui.spacing_mut().item_spacing.y = 5.0;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (package, label, library) in LIBRARY_PACKAGES {
                let action = if self.state.is_installed(library) { "Reinstall" } else { "Install" };
                let button = egui::Button::new(format!("{action} {label}"));
                if ui
                    .add_enabled(!self.state.is_busy(), button)
                    .on_hover_text("Downloads and compiles it into ~/.nvc/lib (can take a minute)")
                    .clicked()
                {
                    self.state.start_job(Job::Install {
                        package: package.to_string(),
                        quartus_root: None,
                        download_tcllib: false,
                    });
                }
            }
            ui.separator();
            self.quartus_items(ui);
            ui.separator();
            ui.weak(format!("Installed ({})", self.state.installed.len()));
            for library in &self.state.installed {
                ui.label(library);
            }
        });
    }

    /// Intel/Altera Quartus vendor libraries. Nothing is downloaded: nvc's
    /// script compiles the simulation sources of an installed Quartus, so
    /// we need its folder, found automatically or chosen by the user.
    fn quartus_items(&mut self, ui: &mut egui::Ui) {
        let idle = !self.state.is_busy();
        let mut clicked = false;
        let mut chosen = None;
        if ui
            .add_enabled(idle, egui::Button::new("Install Intel Quartus libraries"))
            .on_hover_text(
                "Compiles altera_mf, lpm, cyclonev etc. from your Quartus installation into ~/.nvc/lib. \
                 Quartus is found by itself, or you're asked for its folder. Takes several minutes.",
            )
            .clicked()
        {
            clicked = true;
            chosen = nvc::find_quartus().or_else(pick_quartus_folder);
        }
        if ui
            .add_enabled(idle, egui::Button::new("Install Quartus libraries from folder…"))
            .on_hover_text("The same, choosing which Quartus installation to use")
            .clicked()
        {
            clicked = true;
            chosen = pick_quartus_folder();
        }
        match chosen {
            Some(quartus_root) => self.state.start_job(Job::Install {
                package: "quartus".to_string(),
                quartus_root: Some(quartus_root),
                download_tcllib: false,
            }),
            // No Quartus found and the folder picker was closed: say so,
            // rather than leaving the click looking like it did nothing.
            None if clicked => {
                let message = nvc::InstallError::NoQuartus { given: None }.to_string();
                self.state.session.note(&format!("Quartus libraries not installed: {message}"), LogStyle::Warning);
                self.state.show_messages(MessageTab::Output);
            }
            None => {}
        }
    }
}

/// The heading at the top of a sidebar view.
fn title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(2.0);
    ui.strong(text);
    ui.add_space(4.0);
}

/// A file clicked or double-clicked in the hierarchy view.
#[derive(Default)]
struct PickedFile {
    clicked: Option<PathBuf>,
    double_clicked: Option<PathBuf>,
    /// A testbench to run (right-click on the top of a tree).
    run: Option<String>,
}

/// One block of the design hierarchy and, folded under it, its instances.
/// Click selects the entity's file; double-click opens it.
fn hierarchy_node(
    ui: &mut egui::Ui,
    node: &HierarchyNode,
    parent_id: egui::Id,
    selected_file: Option<&Path>,
    picked: &mut PickedFile,
) {
    // Instance labels are unique within their parent, so this is too.
    let id = parent_id.with((&node.label, &node.entity));
    let name = if node.label.is_empty() {
        node.entity.clone()
    } else {
        format!("{} : {}", node.label, node.entity)
    };
    let place = match (&node.found, &node.other_library) {
        (Some((library, _)), _) => library.clone(),
        (None, Some(library)) => format!("{library}, not in project"),
        (None, None) => "not in project".to_string(),
    };
    let file = node.found.as_ref().map(|(_, file)| file);
    let selected = file.is_some_and(|file| selected_file.is_some_and(|selected| same_file(selected, file)));

    let mut header = |ui: &mut egui::Ui| {
        let text = if node.found.is_some() { RichText::new(name.as_str()) } else { RichText::new(name.as_str()).weak() };
        let hover = match file {
            Some(file) => format!("{}  (double-click to edit)", file.display()),
            None => "Not defined in this project's files (e.g. a vendor or OSVVM library), so there's no file to open"
                .to_string(),
        };
        let row = ui.selectable_label(selected, text).on_hover_text(hover);
        ui.weak(format!("({place})"));
        if node.recursive {
            ui.weak("(recursive)").on_hover_text("This entity is also above here, so its contents aren't repeated");
        }
        if node.label.is_empty() {
            row.context_menu(|ui| {
                if ui.button(format!("▶ Run {}", node.entity)).clicked() {
                    picked.run = Some(node.entity.clone());
                    ui.close();
                }
            });
        }
        if let Some(file) = file {
            if row.clicked() {
                picked.clicked = Some(file.clone());
            }
            if row.double_clicked() {
                picked.double_clicked = Some(file.clone());
            }
        }
    };

    if node.children.is_empty() {
        // Line up with the names of nodes that have a fold arrow.
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().icon_width + ui.spacing().item_spacing.x);
            header(ui);
        });
    } else {
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
            .show_header(ui, |ui| header(ui))
            .body(|ui| {
                for child in &node.children {
                    hierarchy_node(ui, child, id, selected_file, picked);
                }
            });
    }
}

/// One file in the tree: a dot if it needs compiling, the file name, and
/// the units it defines on hover.
fn file_row(ui: &mut egui::Ui, file: &PlannedFile, selected: bool) -> egui::Response {
    let name = file_name(&file.source.path);
    // "•" rather than "●": egui's built-in font has no "●".
    let text = if file.needs_compile { format!("• {name}") } else { format!("   {name}") };
    let units: Vec<String> = file.units.iter().map(|unit| format!("{:?} {}", unit.kind, unit.name)).collect();
    let hover = format!(
        "{}  (double-click to edit)\n{}{}",
        file.source.path.display(),
        if file.needs_compile { "Needs compiling\n" } else { "" },
        units.join("\n")
    );
    ui.selectable_label(selected, text).on_hover_text(hover)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Asks the user for their Quartus folder. Either the `quartus` folder or
/// the one above it (e.g. `C:\\intelFPGA_lite\\23.1std`) will do; a folder
/// that's neither is passed on as it is, so the install explains the problem.
fn pick_quartus_folder() -> Option<PathBuf> {
    let picked = rfd::FileDialog::new()
        .set_title("Quartus installation folder (e.g. C:\\intelFPGA_lite\\23.1std)")
        .pick_folder()?;
    Some(nvc::quartus_root_from(&picked).unwrap_or(picked))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicking_the_shown_view_hides_the_sidebar() {
        let mut sidebar = Sidebar::new();
        sidebar.click(SidebarView::Signals);
        assert_eq!(sidebar, Sidebar { view: SidebarView::Signals, open: true });
        sidebar.click(SidebarView::Signals);
        assert!(!sidebar.open);
        // Hidden, any icon (the same one too) opens it again.
        sidebar.click(SidebarView::Signals);
        assert!(sidebar.open);
    }
}

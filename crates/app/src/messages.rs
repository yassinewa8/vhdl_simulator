//! The bottom panel: Output (everything nvc printed), Problems (warnings
//! and errors, one per line) and Test results. Clicking a message goes to
//! the source line or the simulation time it's about.

use eframe::egui::{self, RichText};

use project::TestStatus;
use studio_core::Location;

use crate::session::{Link, LogStyle, Problem, Session};
use crate::state::MessageTab;
use crate::theme;
use crate::ui::StudioApp;

impl StudioApp {
    /// The bottom panel, which can be hidden.
    pub fn messages_panel(&mut self, ui: &mut egui::Ui) {
        if self.state.messages_open {
            // Keep the height the user gave it, however little there is to show.
            ui.set_min_height(ui.available_height());
        }
        ui.horizontal(|ui| {
            let state = &mut self.state;
            let problems = state.session.problems.len();
            let label = if problems == 0 { "Problems".to_string() } else { format!("Problems ({problems})") };
            for (tab, label) in [
                (MessageTab::Output, "Output".to_string()),
                (MessageTab::Problems, label),
                (MessageTab::Tests, "Test results".to_string()),
            ] {
                if ui.selectable_label(state.messages_open && state.messages == tab, label).clicked() {
                    state.show_messages(tab);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (text, hint) = if state.messages_open { ("Hide", "Hide this panel") } else { ("Show", "Show this panel") };
                if ui.small_button(text).on_hover_text(hint).clicked() {
                    state.messages_open = !state.messages_open;
                }
                if state.messages_open && state.messages == MessageTab::Output && ui.small_button("Clear").clicked() {
                    state.session.clear_log();
                }
            });
        });
        if !self.state.messages_open {
            return;
        }
        ui.separator();
        match self.state.messages {
            MessageTab::Output => self.output_view(ui),
            MessageTab::Problems => self.problems_view(ui),
            MessageTab::Tests => self.tests_table(ui),
        }
    }

    fn output_view(&mut self, ui: &mut egui::Ui) {
        let log = &self.state.session.log;
        if log.is_empty() && self.state.open.is_none() {
            ui.label("Open a project, or create one from a folder of VHDL files, from the menu at the top left.");
            return;
        }
        let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
        let mut go = None;
        // Only the visible rows are laid out, so a huge log stays fast.
        egui::ScrollArea::both()
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show_rows(ui, row_height, log.len(), |ui, rows| {
                for line in &log[rows] {
                    let text = RichText::new(&line.text).monospace();
                    let text = match line.style {
                        LogStyle::Plain => text,
                        LogStyle::Heading => text.strong(),
                        LogStyle::Note => text.color(ui.visuals().weak_text_color()),
                        LogStyle::Warning => text.color(ui.visuals().warn_fg_color),
                        LogStyle::Error => text.color(ui.visuals().error_fg_color),
                        LogStyle::Success => text.color(theme::success(ui.visuals())).strong(),
                    };
                    let label = egui::Label::new(text).extend();
                    match &line.link {
                        // Its text can still be selected and copied.
                        Some(link) => {
                            let row = ui.add(label.sense(egui::Sense::click()));
                            go = clicked_link(row, link).or(go.take());
                        }
                        None => {
                            ui.add(label);
                        }
                    }
                }
            });
        self.follow(go);
    }

    /// Goes where a click on a message leads.
    fn follow(&mut self, go: Option<Go>) {
        match go {
            Some(Go::Time(link)) => self.state.show_time(&link),
            Some(Go::Line(location)) => self.state.open_location(&location),
            None => {}
        }
    }

    /// Every testbench with its latest result.
    fn tests_table(&mut self, ui: &mut egui::Ui) {
        let Some(open) = &self.state.open else {
            ui.label("No project open.");
            return;
        };
        let names: Vec<String> = self
            .state
            .runnable_testbenches()
            .into_iter()
            .map(|index| open.project.config.testbenches[index].display_name().to_string())
            .collect();
        if names.is_empty() {
            ui.label("No testbenches.");
            return;
        }
        let mut show = None;
        let mut go = None;
        egui::ScrollArea::vertical().id_salt("test_results").auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("test_results").num_columns(4).spacing([24.0, 3.0]).striped(true).show(ui, |ui| {
                for heading in ["Testbench", "Result", "Time", "Details"] {
                    ui.weak(heading);
                }
                ui.end_row();
                for name in &names {
                    let result = self.state.session.result_of(name);
                    let has_waves = result.is_some_and(|result| result.wave_file.is_some());
                    let hint = if has_waves { "Show its waves" } else { "Choose this testbench" };
                    if ui.link(name).on_hover_text(hint).clicked() {
                        show = Some(name.clone());
                    }
                    let (text, colour) = result_text(ui.visuals(), &self.state.session, name);
                    ui.colored_label(colour, text);
                    if let Some(result) = result {
                        let ran = !result.duration.is_zero();
                        ui.label(if ran { format!("{:.2} s", result.duration.as_secs_f64()) } else { String::new() });
                        let details = egui::Label::new(&result.details).truncate();
                        let link = result.first_error.as_ref().and_then(|error| Link::from_item(error, Some(name)));
                        match link {
                            Some(link) => {
                                let row = ui.add(details.sense(egui::Sense::click()));
                                go = clicked_link(row, &link).or(go.take());
                            }
                            None => {
                                ui.add(details);
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(name) = show {
            self.state.show_test(&name);
        }
        self.follow(go);
    }

    fn problems_view(&mut self, ui: &mut egui::Ui) {
        if self.state.session.problems.is_empty() {
            ui.label("No problems.");
            return;
        }
        let mut clicked = None;
        let mut go = None;
        egui::ScrollArea::vertical()
            .id_salt("problem_list")
            .max_height(ui.available_height() * 0.45)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (index, problem) in self.state.session.problems.iter().enumerate() {
                    let selected = self.state.selected_problem == Some(index);
                    ui.horizontal(|ui| {
                        // The time leads to the waves, the rest of the row
                        // to the source.
                        if let Some(link) = &problem.link
                            && let Some(time) = link.time
                            && ui.link(time.to_string()).on_hover_text("Show this time in the waves").clicked()
                        {
                            go = Some(Go::Time(link.clone()));
                        }
                        let row = problem_row(ui, problem, selected);
                        if row.clicked() {
                            clicked = Some(index);
                        }
                        if let Some(link) = &problem.link {
                            go = link_menu(&row, link).or(go.take());
                        }
                    });
                }
            });
        self.follow(go);
        if let Some(index) = clicked {
            self.state.select_problem(index);
        }

        ui.separator();
        let problem = self.state.selected_problem.and_then(|i| self.state.session.problems.get(i));
        match problem {
            Some(problem) => {
                egui::ScrollArea::both().id_salt("problem_details").auto_shrink(false).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&problem.details).monospace()).extend());
                });
            }
            None => {
                ui.weak("Click a problem to open its line and see nvc's full message.");
            }
        }
    }
}

fn problem_row(ui: &mut egui::Ui, problem: &Problem, selected: bool) -> egui::Response {
    // Coloured text is hard to read on the selection highlight.
    let colour = if selected {
        ui.visuals().strong_text_color()
    } else if problem.severity.is_error() {
        ui.visuals().error_fg_color
    } else {
        ui.visuals().warn_fg_color
    };
    let location = problem
        .location
        .as_ref()
        .map(|location| format!("{location}  "))
        .unwrap_or_default();
    let text = RichText::new(format!("{}: {location}{}", problem.severity, problem.message)).color(colour);
    ui.add(egui::Button::selectable(selected, text).truncate())
}

/// Where a click on a message goes.
enum Go {
    Time(Link),
    Line(Location),
}

/// A clickable message was drawn as `row`: where to go, if it was clicked.
/// A simulation message leads to its time, anything else to its line; the
/// right-click menu has both.
fn clicked_link(row: egui::Response, link: &Link) -> Option<Go> {
    let hint = match (&link.time, &link.location) {
        (Some(time), Some(_)) => format!("Click: show {time} in the waves. Right-click: more"),
        (Some(time), None) => format!("Click: show {time} in the waves"),
        (None, Some(location)) => format!("Click: open {location}"),
        (None, None) => return None,
    };
    let row = row.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text_at_pointer(hint);
    let from_menu = link_menu(&row, link);
    if row.clicked() {
        return match &link.location {
            Some(location) if link.time.is_none() => Some(Go::Line(location.clone())),
            _ => Some(Go::Time(link.clone())),
        };
    }
    from_menu
}

/// The right-click menu of a message.
fn link_menu(row: &egui::Response, link: &Link) -> Option<Go> {
    let mut go = None;
    row.context_menu(|ui| {
        if let Some(time) = link.time
            && ui.button(format!("Show {time} in the waves")).clicked()
        {
            go = Some(Go::Time(link.clone()));
        }
        if let Some(location) = &link.location
            && ui.button(format!("Open {location}")).clicked()
        {
            go = Some(Go::Line(location.clone()));
        }
    });
    go
}

/// A testbench's latest result in a word, and its colour.
pub fn result_text(visuals: &egui::Visuals, session: &Session, name: &str) -> (String, egui::Color32) {
    if session.current_test.as_deref() == Some(name) {
        return ("Running…".to_string(), visuals.text_color());
    }
    let Some(result) = session.result_of(name) else {
        return ("Not run".to_string(), visuals.weak_text_color());
    };
    let colour = match result.status {
        TestStatus::Passed => theme::success(visuals),
        TestStatus::Failed | TestStatus::NotBuilt => visuals.error_fg_color,
        TestStatus::Stopped => visuals.warn_fg_color,
    };
    (result.status.to_string(), colour)
}

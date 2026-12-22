//! The bottom panel: Output (everything nvc printed) and Problems
//! (warnings and errors, one per line).

use eframe::egui::{self, RichText};

use crate::session::{LogStyle, Problem};
use crate::state::MessageTab;
use crate::theme;
use crate::ui::StudioApp;

impl StudioApp {
    /// The bottom panel: Output or Problems, which can be hidden.
    pub fn messages_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let state = &mut self.state;
            let problems = state.session.problems.len();
            let label = if problems == 0 { "Problems".to_string() } else { format!("Problems ({problems})") };
            for (tab, label) in [(MessageTab::Output, "Output".to_string()), (MessageTab::Problems, label)] {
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
        }
    }

    fn output_view(&self, ui: &mut egui::Ui) {
        let log = &self.state.session.log;
        if log.is_empty() && self.state.open.is_none() {
            ui.label("Open a project, or create one from a folder of VHDL files, from the menu at the top left.");
            return;
        }
        let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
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
                    ui.add(egui::Label::new(text).extend());
                }
            });
    }

    fn problems_view(&mut self, ui: &mut egui::Ui) {
        if self.state.session.problems.is_empty() {
            ui.label("No problems.");
            return;
        }
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .id_salt("problem_list")
            .max_height(ui.available_height() * 0.45)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (index, problem) in self.state.session.problems.iter().enumerate() {
                    let selected = self.state.selected_problem == Some(index);
                    if problem_row(ui, problem, selected).clicked() {
                        clicked = Some(index);
                    }
                }
            });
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
                ui.weak("Click a problem to see nvc's full message.");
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
    ui.selectable_label(selected, text)
}

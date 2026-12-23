//! The testbench settings dialog: generics, stop time, waves, nvc options.

use eframe::egui::{self, RichText, TextEdit};

use crate::settings_form::{GenericField, SettingsForm};
use crate::state::AppState;

const FIELD_WIDTH: f32 = 210.0;
const ARRAY_LIMIT_WIDTH: f32 = 70.0;

/// Shows the dialog while `open` holds a form.
pub fn show(ctx: &egui::Context, state: &mut AppState, open: &mut Option<SettingsForm>) {
    let Some(form) = open else { return };
    let mut save = false;
    let mut close = false;
    egui::Modal::new(egui::Id::new("testbench settings")).show(ctx, |ui| {
        ui.set_width(520.0);
        ui.heading(format!("{} settings", form.testbench_name()));
        ui.add_space(8.0);
        // A long list of generics scrolls; the buttons stay in view.
        let height = (ctx.content_rect().height() - 180.0).max(120.0);
        egui::ScrollArea::vertical().max_height(height).show(ui, |ui| fields(ui, form));

        let checked = form.settings();
        if let Some(problem) = checked.as_ref().err().or(form.save_error.as_ref()) {
            ui.add_space(6.0);
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            save = ui.add_enabled(checked.is_ok(), egui::Button::new("Save")).clicked();
            close = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            ui.weak("Saved in project.toml, used from the next run");
        });
    });
    if save && let Ok(settings) = form.settings() {
        match state.save_testbench_settings(&settings) {
            Ok(()) => close = true,
            Err(error) => form.save_error = Some(error),
        }
    }
    if close {
        *open = None;
    }
}

fn fields(ui: &mut egui::Ui, form: &mut SettingsForm) {
    ui.strong("Generics");
    if form.generics.is_empty() {
        ui.weak("This testbench has no generics.");
    } else {
        egui::Grid::new("generics").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
            for field in &mut form.generics {
                generic_row(ui, field);
                ui.end_row();
            }
        });
    }
    ui.add_space(10.0);
    ui.strong("Simulation");
    egui::Grid::new("simulation").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let label = ui.label("Stop time");
        ui.add(TextEdit::singleline(&mut form.stop_time).hint_text("until it ends by itself").desired_width(FIELD_WIDTH))
            .labelled_by(label.id)
            .on_hover_text("For example 10 us. Empty: run until nothing happens any more, or the testbench stops itself.");
        ui.end_row();
        ui.label("Waveform");
        ui.checkbox(&mut form.record_waves, "Record on every run")
            .on_hover_text("Without it runs are faster, but there are no waves to look at");
        ui.end_row();
        let label = ui.label("Arrays up to");
        ui.horizontal(|ui| {
            ui.add_enabled(
                form.record_waves,
                TextEdit::singleline(&mut form.array_limit)
                    .hint_text(nvc::DEFAULT_ARRAY_LIMIT.to_string())
                    .desired_width(ARRAY_LIMIT_WIDTH),
            )
            .labelled_by(label.id)
            .on_hover_text(
                "Memories and other arrays with more elements than this aren't recorded; 0 records none.\n\
                 Big ones that change a lot slow the simulation down: 4096 words a little, 65536 words \
                 can take a minute instead of a moment.",
            );
            ui.weak("elements");
        });
        ui.end_row();
        for (name, text) in [
            ("nvc options, elaborate", &mut form.elaborate_options),
            ("nvc options, run", &mut form.run_options),
        ] {
            let label = ui.label(name);
            ui.add(TextEdit::singleline(text).hint_text("none").desired_width(FIELD_WIDTH))
                .labelled_by(label.id)
                .on_hover_text("Extra command-line options, separated by spaces");
            ui.end_row();
        }
    });
}

fn generic_row(ui: &mut egui::Ui, field: &mut GenericField) {
    let label = ui.label(&field.name);
    let hint = match &field.declared {
        Some(generic) => generic.default.clone().unwrap_or_else(|| "needs a value".to_string()),
        None => "removed".to_string(),
    };
    // A minimum too: a table squeezes every column but the last.
    ui.add(TextEdit::singleline(&mut field.value).hint_text(hint).min_size(egui::vec2(FIELD_WIDTH, 0.0)))
        .labelled_by(label.id)
        .on_hover_text("Empty: use the default from the source");
    match &field.declared {
        Some(generic) => ui.add(egui::Label::new(RichText::new(&generic.vhdl_type).weak()).truncate()),
        None => ui.colored_label(ui.visuals().warn_fg_color, "not in the entity: clear it to remove"),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recent::RecentProjects;
    use eframe::egui::{Event, Key, Modifiers, Pos2, Rect, Vec2};
    use project::TestbenchConfig;

    fn frame(ctx: &egui::Context, open: &mut Option<SettingsForm>, events: Vec<Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
            events,
            ..Default::default()
        };
        let mut state = AppState::new(RecentProjects::default());
        let mut output = ctx.run_ui(input, |ui| show(ui.ctx(), &mut state, open));
        output.textures_delta.clear();
    }

    #[test]
    fn stays_open_until_escape() {
        let ctx = egui::Context::default();
        let generics = project::entity_generics("entity a is generic (N : integer); end;", "a");
        let mut open = Some(SettingsForm::new(&TestbenchConfig::new("a"), generics));
        for _ in 0..3 {
            frame(&ctx, &mut open, vec![]);
        }
        assert!(open.is_some());
        let escape = Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(&ctx, &mut open, vec![escape]);
        assert!(open.is_none());
    }
}

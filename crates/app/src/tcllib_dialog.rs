//! The question shown when an OSVVM install finds that Tcllib is missing:
//! download it? (See `AppState::tcllib_offer`.)

use eframe::egui;
use nvc::{TCLLIB_DOWNLOAD_MB, TCLLIB_SITE, TCLLIB_VERSION};

use crate::state::AppState;

pub fn show(ctx: &egui::Context, state: &mut AppState) {
    let Some(package) = &state.tcllib_offer else { return };
    let package = package.to_uppercase();
    let mut answer = None;
    egui::Modal::new(egui::Id::new("tcllib offer")).show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.heading(format!("{package} needs Tcllib"));
        ui.add_space(6.0);
        ui.label(format!(
            "Installing {package} uses Tcllib, a free set of scripts that isn't on this computer. \
             Download Tcllib {TCLLIB_VERSION} from {TCLLIB_SITE} (about {TCLLIB_DOWNLOAD_MB} MB) \
             and continue the install?"
        ));
        ui.add_space(4.0);
        ui.weak("It goes into a folder in your user profile. No system settings are changed.");
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button("Download and install").clicked() {
                answer = Some(true);
            }
            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(false);
            }
        });
    });
    if let Some(download) = answer {
        state.answer_tcllib_offer(download);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recent::RecentProjects;
    use eframe::egui::{Event, Key, Pos2, Rect, Vec2};

    fn frame(ctx: &egui::Context, state: &mut AppState, events: Vec<Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| show(ui.ctx(), state));
        output.textures_delta.clear();
        output
    }

    /// Where `text` was drawn, if it was.
    fn find_text(output: &egui::FullOutput, text: &str) -> Option<Pos2> {
        output.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => Some(shape.visual_bounding_rect().center()),
            _ => None,
        })
    }

    fn state_with_offer() -> AppState {
        let mut state = AppState::new(RecentProjects::default());
        // No nvc: agreeing can't start a real download from this test.
        state.nvc = Err("none in this test".to_string());
        state.tcllib_offer = Some("osvvm".to_string());
        state
    }

    fn click(ctx: &egui::Context, state: &mut AppState, text: &str) {
        frame(ctx, state, vec![]);
        let output = frame(ctx, state, vec![]);
        let pos = find_text(&output, text).unwrap_or_else(|| panic!("no '{text}' button"));
        let button = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, state, vec![Event::PointerMoved(pos)]);
        frame(ctx, state, vec![button(true)]);
        frame(ctx, state, vec![button(false)]);
    }

    #[test]
    fn nothing_is_shown_without_an_offer() {
        let mut state = AppState::new(RecentProjects::default());
        let output = frame(&egui::Context::default(), &mut state, vec![]);
        assert!(find_text(&output, "Cancel").is_none());
    }

    #[test]
    fn cancel_and_escape_download_nothing() {
        let mut state = state_with_offer();
        click(&egui::Context::default(), &mut state, "Cancel");
        assert_eq!(state.tcllib_offer, None);
        assert!(state.session.log.is_empty(), "no job was asked for");

        let mut state = state_with_offer();
        let escape = Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&egui::Context::default(), &mut state, vec![escape]);
        assert_eq!(state.tcllib_offer, None);
        assert!(state.session.log.is_empty());
    }

    #[test]
    fn agreeing_starts_the_install() {
        let mut state = state_with_offer();
        click(&egui::Context::default(), &mut state, "Download and install");
        assert_eq!(state.tcllib_offer, None);
        // With no nvc the job is refused, which shows it was asked for.
        assert!(state.session.log.last().unwrap().text.contains("nvc not found"));
    }
}

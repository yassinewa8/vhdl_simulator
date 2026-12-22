//! Every keyboard shortcut outside the source editor, in one place.
//!
//! The rule that matters: while the user types in a text field, or a menu
//! is open, keys belong to that and not to the waves. F5 and F7 always
//! work, as they never mean anything while typing.
//!
//! (The editor's own keys, Ctrl+S, Ctrl+F and F3, are in `editor_ui.rs`.)

use eframe::egui::{self, Key, Modifiers};

use crate::state::{AppState, MainTab};
use crate::worker::Job;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WaveAction {
    Undo,
    Redo,
    Group,
    Remove,
    ClearSelection,
    Fit,
    ZoomIn,
    ZoomOut,
    AddMarker,
    PreviousEdge,
    NextEdge,
}

/// Longer combinations first: Ctrl+Z would otherwise also match
/// Ctrl+Shift+Z.
const WAVE_KEYS: [(Modifiers, Key, WaveAction); 14] = [
    (Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z, WaveAction::Redo),
    (Modifiers::COMMAND, Key::Z, WaveAction::Undo),
    (Modifiers::COMMAND, Key::Y, WaveAction::Redo),
    (Modifiers::COMMAND, Key::G, WaveAction::Group),
    (Modifiers::NONE, Key::Delete, WaveAction::Remove),
    (Modifiers::NONE, Key::Escape, WaveAction::ClearSelection),
    (Modifiers::NONE, Key::F, WaveAction::Fit),
    (Modifiers::NONE, Key::Plus, WaveAction::ZoomIn),
    (Modifiers::NONE, Key::Equals, WaveAction::ZoomIn),
    (Modifiers::NONE, Key::Minus, WaveAction::ZoomOut),
    (Modifiers::NONE, Key::M, WaveAction::AddMarker),
    (Modifiers::NONE, Key::ArrowLeft, WaveAction::PreviousEdge),
    (Modifiers::NONE, Key::ArrowRight, WaveAction::NextEdge),
    (Modifiers::NONE, Key::Home, WaveAction::Fit),
];

/// Acts on this frame's shortcuts. Call exactly once per frame (egui may
/// draw a frame twice, and both passes see the same keys).
pub fn handle(ctx: &egui::Context, state: &mut AppState) {
    if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F5))
        && state.can_build()
        && let Some(testbench) = state.selected_testbench().cloned()
    {
        state.start_job(Job::Run { testbench });
    }
    if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F7)) && state.can_build() {
        state.start_job(Job::Build { force: false });
    }

    let typing = ctx.text_edit_focused() || egui::Popup::is_any_open(ctx);
    if typing || state.tab != MainTab::Waves || state.waves.wave.is_none() {
        return;
    }
    for (modifiers, key, action) in WAVE_KEYS {
        // `count` so quick repeats within one frame aren't lost.
        for _ in 0..ctx.input_mut(|input| input.count_and_consume_key(modifiers, key)) {
            act(state, action);
        }
    }
}

fn act(state: &mut AppState, action: WaveAction) {
    let waves = &mut state.waves;
    match action {
        WaveAction::Undo => waves.undo(),
        WaveAction::Redo => waves.redo(),
        WaveAction::Group => waves.group_selection(),
        WaveAction::Remove => waves.remove_selection(),
        WaveAction::ClearSelection => waves.select_only(None),
        WaveAction::Fit => waves.needs_fit = true,
        WaveAction::ZoomIn => waves.zoom_request = Some(2.0),
        WaveAction::ZoomOut => waves.zoom_request = Some(0.5),
        WaveAction::AddMarker => {
            if let Some(time) = waves.cursors.primary {
                waves.cursors.add_marker(time);
            }
        }
        // If there's no further edge, the toolbar shows the reason.
        WaveAction::PreviousEdge => {
            let _ = waves.step_edge(false);
        }
        WaveAction::NextEdge => {
            let _ = waves.step_edge(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::state_with_waves;

    /// One frame in which `key` is pressed, with a text field that has the
    /// keyboard focus if `typing`.
    fn press(state: &mut AppState, modifiers: Modifiers, key: Key, typing: bool) {
        let ctx = egui::Context::default();
        let mut text = "some text".to_string();
        let mut frame = |input: egui::RawInput, press: bool| {
            let mut output = ctx.run_ui(input, |ui| {
                if press {
                    handle(ui.ctx(), state);
                }
                let field = ui.text_edit_singleline(&mut text);
                if typing {
                    field.request_focus();
                }
            });
            // Nothing is drawn; egui insists this isn't just dropped.
            output.textures_delta.clear();
        };
        frame(egui::RawInput::default(), false); // gives the field its focus
        let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let held = egui::Event::ModifiersChanged(modifiers);
        frame(egui::RawInput { events: vec![held, event], ..Default::default() }, true);
    }

    #[test]
    fn delete_and_undo_work_on_the_waves() {
        let mut state = state_with_waves(2);
        press(&mut state, Modifiers::NONE, Key::Delete, false);
        assert_eq!(state.waves.list.rows().len(), 1);
        press(&mut state, Modifiers::COMMAND, Key::Z, false);
        assert_eq!(state.waves.list.rows().len(), 2);
        press(&mut state, Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z, false);
        assert_eq!(state.waves.list.rows().len(), 1, "Ctrl+Shift+Z is redo, not undo");
    }

    #[test]
    fn typing_in_a_field_leaves_the_waves_alone() {
        let mut state = state_with_waves(2);
        state.waves.needs_fit = false;
        press(&mut state, Modifiers::NONE, Key::Delete, true);
        press(&mut state, Modifiers::NONE, Key::F, true);
        press(&mut state, Modifiers::COMMAND, Key::Z, true);
        assert_eq!(state.waves.list.rows().len(), 2);
        assert!(!state.waves.needs_fit);
    }

    #[test]
    fn wave_keys_do_nothing_while_source_code_is_showing() {
        let mut state = state_with_waves(2);
        state.tab = MainTab::Source;
        press(&mut state, Modifiers::NONE, Key::Delete, false);
        assert_eq!(state.waves.list.rows().len(), 2);
    }
}

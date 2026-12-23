//! Desktop GUI entry point.
//!
//! Modules:
//! - `state`: what the app knows and the actions buttons trigger (no egui)
//! - `worker`: runs builds, simulations and installs on a background thread
//! - `session`: the output log, Problems list and progress line
//! - `recent`: the recent projects list
//! - `shortcuts`: the keyboard shortcuts; `history`: undo in the wave view
//! - `ui`: the window's frame; `menus`, `sidebar` and `messages` draw its parts
//! - `settings_form`, `settings_dialog`: a testbench's settings (logic, drawing)
//! - `tcllib_dialog`: offers to download Tcllib when an OSVVM install needs it
//! - `theme`, `icons`: colours, fonts, and the icon buttons and tabs

// Without this, Windows opens a console window next to the app. Debug
// builds keep it, because error messages are printed there.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analog;
mod cursors;
mod editor;
mod editor_ui;
mod history;
mod icons;
mod layout;
mod menus;
mod messages;
mod png_export;
mod recent;
mod row_layout;
mod session;
mod settings_dialog;
mod settings_form;
mod shortcuts;
mod sidebar;
mod state;
mod tcllib_dialog;
#[cfg(test)]
mod test_support;
mod theme;
mod timeline;
mod wave_list;
mod wave_state;
mod wave_style;
mod wave_ui;
mod ui;
mod worker;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    // `app path/to/project.toml` (or a folder) opens that project;
    // `app some.fst` opens a waveform.
    let project_to_open = std::env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(window_title())
            .with_icon(window_icon())
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([800.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        &window_title(),
        options,
        Box::new(|creation_context| Ok(Box::new(ui::StudioApp::new(creation_context, project_to_open)))),
    )
}

/// The picture in the taskbar and title bar (drawn by `scripts/installer/make-icon.py`).
fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../icon.png")).expect("icon.png is a valid PNG")
}

/// Text shown in the window's title bar before a project is opened.
fn window_title() -> String {
    studio_core::PRODUCT_NAME.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_title_is_nvc_studio() {
        assert_eq!(window_title(), "NVC Studio");
    }

    #[test]
    fn the_icon_can_be_read() {
        assert_eq!(window_icon().width, 256);
    }
}

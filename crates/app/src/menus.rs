//! The menu behind the toolbar's menu button: File and Project.

use eframe::egui;

use crate::ui::StudioApp;
use crate::worker::Job;

impl StudioApp {
    /// Everything in the menu, as submenus.
    pub fn main_menu(&mut self, ui: &mut egui::Ui) {
        self.file_menu(ui);
        ui.separator();
        self.project_menu(ui);
        ui.separator();
        if ui.button("Quit").clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("New project…").on_hover_text("Choose a folder of VHDL files").clicked()
            && let Some(folder) = rfd::FileDialog::new().set_title("Folder for the new project").pick_folder()
        {
            ui.close();
            self.state.new_project(&folder);
        }
        if ui.button("Open project…").clicked()
            && let Some(file) = rfd::FileDialog::new()
                .set_title("Open project")
                .add_filter("Project file", &["toml"])
                .pick_file()
        {
            ui.close();
            self.state.open_project(&file);
        }
        if ui
            .button("Open waveform…")
            .on_hover_text("An FST, VCD or GHW file, e.g. from OSVVM or another simulator")
            .clicked()
            && let Some(file) = rfd::FileDialog::new()
                .set_title("Open waveform")
                .add_filter("Waveform", wave::SUPPORTED_EXTENSIONS)
                .pick_file()
        {
            ui.close();
            self.state.open_waveform(&file);
        }
        ui.menu_button("Recent projects", |ui| {
            if self.state.recent.paths().is_empty() {
                ui.label("(none yet)");
            }
            for path in self.state.recent.paths().to_vec() {
                if ui.button(path.display().to_string()).clicked() {
                    ui.close();
                    self.state.open_project(&path);
                }
            }
        });
        if ui.add_enabled(self.state.open.is_some(), egui::Button::new("Close project")).clicked() {
            ui.close();
            self.state.close_project();
        }
    }

    fn project_menu(&mut self, ui: &mut egui::Ui) {
        let can_build = self.state.can_build();
        if ui.add_enabled(can_build, egui::Button::new("Build")).clicked() {
            ui.close();
            self.state.start_job(Job::Build { force: false });
        }
        if ui
            .add_enabled(can_build, egui::Button::new("Rebuild all"))
            .on_hover_text("Compile every file, ignoring what was compiled before")
            .clicked()
        {
            ui.close();
            self.state.start_job(Job::Build { force: true });
        }
        if ui.add_enabled(self.state.open.is_some(), egui::Button::new("Reload project file")).clicked() {
            ui.close();
            self.state.refresh_plan();
        }
        ui.separator();
        let libraries: Vec<String> = match &self.state.open {
            Some(open) => open.project.config.libraries.iter().map(|library| library.name.clone()).collect(),
            None => Vec::new(),
        };
        ui.add_enabled_ui(!libraries.is_empty() && !self.state.is_busy(), |ui| {
            ui.menu_button("Add files to library", |ui| {
                for library in &libraries {
                    if ui.button(library).clicked() {
                        ui.close();
                        self.add_files_to(library);
                    }
                }
            });
        });
    }

    /// Asks for VHDL files and adds them to `library`.
    pub fn add_files_to(&mut self, library: &str) {
        let mut dialog = rfd::FileDialog::new()
            .set_title(format!("Add files to library {library}"))
            .add_filter("VHDL", &["vhd", "vhdl"])
            .add_filter("All files", &["*"]);
        if let Some(open) = &self.state.open {
            dialog = dialog.set_directory(&open.project.root);
        }
        if let Some(files) = dialog.pick_files() {
            self.state.add_files(library, &files);
        }
    }
}

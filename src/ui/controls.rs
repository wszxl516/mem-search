use super::MemSearchApp;
use eframe::egui::{Frame, Key, RichText, TextEdit, Ui};
impl MemSearchApp {
    pub fn draw_controls(&mut self, ui: &mut Ui) {
        Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("Target");
            ui.label(RichText::new("Attach to a process by PID.").weak());
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label("PID");
                let response =
                    ui.add(TextEdit::singleline(&mut self.pid_input).hint_text("e.g. 1234"));
                if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                    self.run_action(Self::set_pid);
                }
                if ui.button("Set PID").clicked() {
                    self.run_action(Self::set_pid);
                }
                if ui.button("Choose...").clicked() {
                    self.open_process_picker();
                }
            });

            if let Some(pid) = self.pid {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Attached:").strong());
                    ui.monospace(format!("{}  ({})", pid, self.process_name));
                });
            }
        });

        ui.add_space(10.0);
    }
}

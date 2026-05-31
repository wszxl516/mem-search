use super::MemSearchApp;
use crate::memory::MAX_RESULTS;
use eframe::egui::{Color32, Frame, RichText, Ui};

impl MemSearchApp {
    pub fn draw_details(&self, ui: &mut Ui) {
        Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading("Details");
            ui.horizontal(|ui| {
                ui.label("Current PID:");
                ui.monospace(
                    self.pid
                        .map_or_else(|| "<unset>".to_string(), |pid| pid.to_string()),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Results:");
                ui.monospace(self.results.len().to_string());
            });
            if !self.last_search_value_str.is_empty() {
                ui.horizontal(|ui| {
                    ui.label("Last value:");
                    ui.monospace(&self.last_search_value_str);
                });
            }
            if let Some(addr) = self.selected_address() {
                ui.horizontal(|ui| {
                    ui.label("Selected:");
                    ui.monospace(format!("0x{addr:016x}"));
                });
            }
            if self.results.len() >= MAX_RESULTS {
                ui.colored_label(
                    Color32::YELLOW,
                    format!("Result limit reached: {MAX_RESULTS}"),
                );
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new("Tip: values accept decimal, 0x-prefixed hex, or plain string.")
                    .small()
                    .weak(),
            );
        });
    }
}


use super::MemSearchApp;
use eframe::egui::{Align, Color32, Key, Label, Layout, RichText, ScrollArea, Sense, TextEdit, Ui};
use egui_toast::{Toast, ToastKind, ToastOptions};

impl MemSearchApp {
    pub fn draw_results(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Results");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{} addresses", self.results.len())).weak());
            });
        });
        ui.separator();

        if self.results.is_empty() {
            ui.vertical_centered_justified(|ui| {
                ui.add_space(80.0);
                ui.label(RichText::new("No results yet").size(18.0).weak());
                ui.label("Set a PID and run Search to populate this table.");
            });
            return;
        }

        let w_idx = 90.0;
        let w_addr = 180.0;
        let w_val = (ui.available_width() - w_idx - w_addr - 10.0).max(60.0);

        ui.horizontal(|ui| {
            ui.add_sized([w_idx, 20.0], Label::new(RichText::new("Index").strong()));
            ui.add_sized(
                [w_addr, 20.0],
                Label::new(RichText::new("Address").strong()),
            );
            ui.add_sized([w_val, 20.0], Label::new(RichText::new("Value").strong()));
        });
        ui.separator();

        let results = self.results.clone();
        let mut dbl_click_idx: Option<usize> = None;
        ScrollArea::vertical().show(ui, |ui| {
            for (idx, addr) in results.iter().copied().enumerate() {
                let selected = self.selected == Some(idx);
                let is_editing = self.editing_idx == Some(idx);

                let response = ui
                    .horizontal(|ui| {
                        ui.set_min_width(ui.available_width());

                        let sel = ui.add_sized(
                            [w_idx, 20.0],
                            Label::new(RichText::new(format!("{idx:03}")).monospace()),
                        );
                        if sel.clicked() {
                            self.selected = Some(idx);
                        }
                        ui.add_sized(
                            [w_addr, 20.0],
                            Label::new(RichText::new(format!("0x{addr:016x}")).monospace()),
                        );
                        if is_editing {
                            let edit_response = ui.add_sized(
                                [w_val, 20.0],
                                TextEdit::singleline(&mut self.edit_buffer)
                                    .hint_text("enter value"),
                            );
                            if self.edit_just_started {
                                edit_response.request_focus();
                                self.edit_just_started = false;
                            }
                            if edit_response.lost_focus() {
                                let result = self.commit_edit();
                                if let Err(err) = result {
                                    self.add_log(format!("{err:#}"));
                                    self.toasts.add(Toast {
                                        text: format!("{err:#}").into(),
                                        kind: ToastKind::Error,
                                        options: ToastOptions::default()
                                            .duration_in_seconds(5.0)
                                            .show_progress(true)
                                            .show_icon(true),
                                        ..Default::default()
                                    });
                                }
                            }
                            if ui.input(|i| i.key_pressed(Key::Escape)) {
                                self.editing_idx = None;
                                self.edit_buffer.clear();
                            }
                        } else {
                            let value_text = self
                                .current_values
                                .get(idx)
                                .and_then(|v| v.as_deref())
                                .unwrap_or("...");
                            let val = ui.add_sized(
                                [w_val, 20.0],
                                Label::new(RichText::new(value_text).monospace())
                                    .sense(Sense::click()),
                            );
                            if val.double_clicked() {
                                dbl_click_idx = Some(idx);
                            }
                        }
                    })
                    .response
                    .interact(Sense::click());

                if response.hovered() || selected {
                    ui.painter().rect_filled(
                        response.rect,
                        3.0,
                        if selected {
                            Color32::from_rgba_unmultiplied(80, 120, 200, 28)
                        } else {
                            Color32::from_black_alpha(8)
                        },
                    );
                }

                if response.clicked() {
                    self.selected = Some(idx);
                }
            }
        });
        if let Some(idx) = dbl_click_idx
            && let Some(addr) = self.results.get(idx).copied()
        {
            self.start_editing(idx, addr);
        }
        self.read_more_values();
        if self.pid.is_some() && !self.results.is_empty() {
            ui.ctx().request_repaint();
        }
    }
}

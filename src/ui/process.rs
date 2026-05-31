use super::MemSearchApp;
use crate::process::ProcessInfo;
use eframe::egui::{
    Button, Color32, Key, Label, RichText, ScrollArea, Sense, TextEdit, Ui, Window, vec2,
};

pub fn process_matches_filter(process: &ProcessInfo, filter: &str) -> bool {
    filter.is_empty()
        || process.pid.to_string().contains(filter)
        || process.name.to_ascii_lowercase().contains(filter)
        || process.args.to_ascii_lowercase().contains(filter)
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }

    let mut truncated: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    truncated.push('…');
    truncated
}

impl MemSearchApp {
    pub fn draw_process_picker(&mut self, ui: &mut Ui) {
        if !self.process_picker_open {
            return;
        }

        let size = ui.available_size();
        let mut open = self.process_picker_open;
        let mut selected_pid = None;
        let mut close_picker = false;

        Window::new("Choose process")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .max_width(size.x * 0.95)
            .max_height(size.y * 0.95)
            .default_size(vec2(600.0, 450.0))
            .show(ui.ctx(), |ui| {
                if ui.input(|input| input.key_pressed(Key::Escape)) {
                    close_picker = true;
                }
                if ui.input(|input| input.key_pressed(Key::Enter)) {
                    selected_pid = self.picked_process;
                }

                ui.horizontal(|ui| {
                    ui.label("Filter");
                    let filter_width = (ui.available_width() - 200.0).max(150.0);
                    let filter_response = ui.add(
                        TextEdit::singleline(&mut self.process_filter)
                            .hint_text("pid, name, or args")
                            .desired_width(filter_width),
                    );
                    if filter_response.changed() && self.picked_process.is_some() {
                        self.ensure_picked_process_visible();
                    }
                    if ui.button("Clear").clicked() {
                        self.process_filter.clear();
                    }
                    if ui.button("Refresh").clicked() {
                        self.refresh_processes();
                    }
                    if ui
                        .add_enabled(self.picked_process.is_some(), Button::new("Use Selected"))
                        .clicked()
                    {
                        selected_pid = self.picked_process;
                    }
                });

                ui.add_space(8.0);
                let filter = self.process_filter.trim().to_ascii_lowercase();
                let visible_processes: Vec<ProcessInfo> = self
                    .processes
                    .iter()
                    .filter(|process| process_matches_filter(process, &filter))
                    .cloned()
                    .collect();

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Showing {} of {} processes",
                            visible_processes.len(),
                            self.processes.len()
                        ))
                        .weak(),
                    );
                    if let Some(process) = self.picked_process_info() {
                        ui.separator();
                        ui.label("Selected:");
                        ui.monospace(format!("{} {}", process.pid, process.name));
                    }
                });

                ui.add_space(8.0);

                let current_avail_w = ui.available_width() - 20.0;
                let w_pid = (current_avail_w * 0.15).max(60.0);
                let w_name = (current_avail_w * 0.30).max(120.0);
                let w_args = current_avail_w - w_pid - w_name;

                ui.horizontal(|ui| {
                    ui.add_sized([w_pid, 18.0], Label::new(RichText::new("PID").strong()));
                    ui.add_sized([w_name, 18.0], Label::new(RichText::new("Name").strong()));
                    ui.add_sized(
                        [w_args, 18.0],
                        Label::new(RichText::new("Arguments").strong()),
                    );
                });
                ui.separator();

                let list_height = (ui.available_height() - 120.0).max(180.0);
                ScrollArea::vertical()
                    .max_height(list_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for process in &visible_processes {
                            let row_selected = self.picked_process == Some(process.pid);

                            let response = ui
                                .horizontal(|ui| {
                                    ui.set_min_width(ui.available_width());
                                    if ui
                                        .add_sized(
                                            [w_pid, 20.0],
                                            Button::new(format!("{}", process.pid)),
                                        )
                                        .clicked()
                                    {
                                        self.picked_process = Some(process.pid);
                                    }

                                    ui.add_sized(
                                        [w_name, 20.0],
                                        Label::new(RichText::new(&process.name).strong())
                                            .truncate(),
                                    );

                                    ui.add_sized(
                                        [w_args, 20.0],
                                        Label::new(
                                            RichText::new(truncate_text(&process.args, 140)).weak(),
                                        )
                                        .truncate(),
                                    );
                                })
                                .response
                                .interact(Sense::click());

                            if row_selected {
                                ui.painter().rect_filled(
                                    response.rect,
                                    3.0,
                                    Color32::from_rgba_unmultiplied(80, 120, 200, 28),
                                );
                            }

                            if response.clicked() {
                                self.picked_process = Some(process.pid);
                            }
                            if response.double_clicked() {
                                selected_pid = Some(process.pid);
                            }
                        }
                    });
                ui.separator();
                if let Some(process) = self.picked_process_info() {
                    ui.label(RichText::new("Selected process").strong());
                    ui.horizontal(|ui| {
                        ui.label("PID:");
                        ui.monospace(process.pid.to_string());
                        ui.separator();
                        ui.label("Name:");
                        ui.monospace(&process.name);
                    });
                    ui.label(RichText::new(&process.args).weak());
                    ui.label(
                        RichText::new(
                            "Double-click a row or press Enter to use the selected process.",
                        )
                        .small()
                        .weak(),
                    );
                } else {
                    ui.label(RichText::new("Select a process to preview details.").weak());
                }
            });

        self.process_picker_open = open && !close_picker;
        if let Some(pid) = selected_pid {
            self.pid_input = pid.to_string();
            self.process_picker_open = false;
            self.run_action(Self::set_pid);
        }
    }
}

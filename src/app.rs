use std::{
    cmp::min,
    sync::mpsc::{self, Receiver},
    thread,
};

use anyhow::{Context, Result, anyhow, bail};
use chrono::Local;
use eframe::egui;
use egui_toast::{Toast, ToastKind, ToastOptions, Toasts};

use crate::{
    memory::{MAX_RESULTS, SearchProgress, read_exact, search_process_with_progress, write_exact},
    parse::{
        parse_f32, parse_f64, parse_i8, parse_i16, parse_i32, parse_i64, parse_u8, parse_u16,
        parse_u32, parse_u64,
    },
    proc_maps::proc_maps,
    process::{ProcessInfo, list_processes},
    ptrace::TraceGuard,
};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum SearchType {
    U8,
    U16,
    U32,
    #[default]
    U64,
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    Ascii,
}

impl SearchType {
    fn parse_to_bytes(self, input: &str) -> Result<Vec<u8>> {
        Ok(match self {
            SearchType::U8 => parse_u8(input)?.to_ne_bytes().to_vec(),
            SearchType::U16 => parse_u16(input)?.to_ne_bytes().to_vec(),
            SearchType::U32 => parse_u32(input)?.to_ne_bytes().to_vec(),
            SearchType::U64 => parse_u64(input)?.to_ne_bytes().to_vec(),
            SearchType::I8 => parse_i8(input)?.to_ne_bytes().to_vec(),
            SearchType::I16 => parse_i16(input)?.to_ne_bytes().to_vec(),
            SearchType::I32 => parse_i32(input)?.to_ne_bytes().to_vec(),
            SearchType::I64 => parse_i64(input)?.to_ne_bytes().to_vec(),
            SearchType::F32 => parse_f32(input)?.to_le_bytes().to_vec(),
            SearchType::F64 => parse_f64(input)?.to_le_bytes().to_vec(),
            SearchType::Ascii => input.trim().as_bytes().to_vec(),
        })
    }

    fn format_value(self, input: &str) -> String {
        match self {
            SearchType::Ascii => input.trim().to_string(),
            _ => {
                let v = input.trim();
                if v.starts_with("0x") || v.starts_with("0X") {
                    v.to_string()
                } else if let Ok(n) = v.parse::<u64>() {
                    format!("{n} / 0x{n:x}")
                } else {
                    v.to_string()
                }
            }
        }
    }

    fn value_size(self) -> Option<usize> {
        match self {
            SearchType::U8 | SearchType::I8 => Some(1),
            SearchType::U16 | SearchType::I16 => Some(2),
            SearchType::U32 | SearchType::I32 | SearchType::F32 => Some(4),
            SearchType::U64 | SearchType::I64 | SearchType::F64 => Some(8),
            SearchType::Ascii => None,
        }
    }

    fn format_bytes_to_string(self, bytes: &[u8]) -> String {
        match self {
            SearchType::U8 => u8::from_ne_bytes(bytes[..1].try_into().unwrap_or([0])).to_string(),
            SearchType::U16 => {
                u16::from_ne_bytes(bytes[..2].try_into().unwrap_or([0; 2])).to_string()
            }
            SearchType::U32 => {
                u32::from_ne_bytes(bytes[..4].try_into().unwrap_or([0; 4])).to_string()
            }
            SearchType::U64 => {
                u64::from_ne_bytes(bytes[..8].try_into().unwrap_or([0; 8])).to_string()
            }
            SearchType::I8 => i8::from_ne_bytes(bytes[..1].try_into().unwrap_or([0])).to_string(),
            SearchType::I16 => {
                i16::from_ne_bytes(bytes[..2].try_into().unwrap_or([0; 2])).to_string()
            }
            SearchType::I32 => {
                i32::from_ne_bytes(bytes[..4].try_into().unwrap_or([0; 4])).to_string()
            }
            SearchType::I64 => {
                i64::from_ne_bytes(bytes[..8].try_into().unwrap_or([0; 8])).to_string()
            }
            SearchType::F32 => {
                f32::from_le_bytes(bytes[..4].try_into().unwrap_or([0; 4])).to_string()
            }
            SearchType::F64 => {
                f64::from_le_bytes(bytes[..8].try_into().unwrap_or([0; 8])).to_string()
            }
            SearchType::Ascii => {
                let s = String::from_utf8_lossy(bytes);
                s.trim_end_matches('\0').to_string()
            }
        }
    }

    fn display_name(self) -> &'static str {
        match self {
            SearchType::U8 => "u8",
            SearchType::U16 => "u16",
            SearchType::U32 => "u32",
            SearchType::U64 => "u64",
            SearchType::I8 => "i8",
            SearchType::I16 => "i16",
            SearchType::I32 => "i32",
            SearchType::I64 => "i64",
            SearchType::F32 => "f32",
            SearchType::F64 => "f64",
            SearchType::Ascii => "ASCII",
        }
    }
}

pub struct MemSearchApp {
    pid_input: String,
    search_input: String,
    pid: Option<i32>,
    process_name: String,
    results: Vec<u64>,
    selected: Option<usize>,
    editing_idx: Option<usize>,
    edit_buffer: String,
    edit_just_started: bool,
    status: String,
    logs: Vec<String>,
    last_search_value_str: String,
    search_type: SearchType,
    search_progress: SearchProgress,
    current_values: Vec<Option<String>>,
    values_read_up_to: usize,
    search_task: Option<SearchTask>,
    process_picker_open: bool,
    process_filter: String,
    processes: Vec<ProcessInfo>,
    picked_process: Option<i32>,
    toasts: Toasts,
}

impl Default for MemSearchApp {
    fn default() -> Self {
        Self {
            pid_input: String::new(),
            search_input: String::new(),
            pid: None,
            process_name: String::new(),
            results: Vec::new(),
            selected: None,
            editing_idx: None,
            edit_buffer: String::new(),
            edit_just_started: false,
            status: String::new(),
            logs: Vec::new(),
            last_search_value_str: String::new(),
            search_type: SearchType::default(),
            search_progress: SearchProgress::default(),
            current_values: Vec::new(),
            values_read_up_to: 0,
            search_task: None,
            process_picker_open: false,
            process_filter: String::new(),
            processes: Vec::new(),
            picked_process: None,
            toasts: Toasts::new()
                .anchor(egui::Align2::RIGHT_TOP, (-10.0, 10.0))
                .direction(egui::Direction::TopDown),
        }
    }
}

const MAX_LOG: usize = 500;

struct SearchTask {
    receiver: Receiver<SearchMessage>,
}

enum SearchMessage {
    Progress(SearchProgress),
    Found(Vec<u64>),
    Finished(Result<Vec<u64>, String>),
}

impl eframe::App for MemSearchApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_search_task();
        self.draw_process_picker(ui);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(360.0);
                self.draw_controls(ui);
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            ui.vertical(|ui| {
                self.draw_results(ui);
            });
        });

        ui.separator();
        ui.horizontal(|ui| {
            ui.heading("Log");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Clear").clicked() {
                    self.logs.clear();
                }
            });
        });
        egui::ScrollArea::vertical().max_height(80.0).show(ui, |ui| {
            for line in &self.logs {
                let _ = ui.monospace(egui::RichText::new(line).size(12.0));
            }
        });

        self.toasts.show(ui);

        if self.search_task.is_some() {
            ui.ctx().request_repaint();
        }
    }
}

impl MemSearchApp {
    fn draw_controls(&mut self, ui: &mut egui::Ui) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("Target");
            ui.label(egui::RichText::new("Attach to a process by PID.").weak());
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label("PID");
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.pid_input)
                        .hint_text("e.g. 1234")
                        .desired_width(150.0),
                );
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    self.run_action(Self::set_pid);
                }
                if ui.button("Set PID").clicked() {
                    self.run_action(Self::set_pid);
                }
                if ui.button("Choose...").clicked() {
                    self.open_process_picker();
                }
            });
        });

        ui.add_space(10.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("Search");
            ui.label(egui::RichText::new("Select type to search.").weak());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Type");
                egui::ComboBox::from_id_salt("type_select")
                    .selected_text(self.search_type.display_name())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.search_type, SearchType::U8, "u8");
                        ui.selectable_value(&mut self.search_type, SearchType::U16, "u16");
                        ui.selectable_value(&mut self.search_type, SearchType::U32, "u32");
                        ui.selectable_value(&mut self.search_type, SearchType::U64, "u64");
                        ui.selectable_value(&mut self.search_type, SearchType::I8, "i8");
                        ui.selectable_value(&mut self.search_type, SearchType::I16, "i16");
                        ui.selectable_value(&mut self.search_type, SearchType::I32, "i32");
                        ui.selectable_value(&mut self.search_type, SearchType::I64, "i64");
                        ui.selectable_value(&mut self.search_type, SearchType::F32, "f32");
                        ui.selectable_value(&mut self.search_type, SearchType::F64, "f64");
                        ui.selectable_value(&mut self.search_type, SearchType::Ascii, "ASCII");
                    });
            });
            ui.add_space(8.0);

            let response = ui.add(
                egui::TextEdit::singleline(&mut self.search_input)
                    .hint_text("decimal, 0x hex, or string")
                    .desired_width(f32::INFINITY),
            );
            if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                self.run_action(Self::start_search);
            }

            ui.horizontal(|ui| {
                let search = ui
                    .add_enabled(
                        !self.is_searching(),
                        egui::Button::new("Search").min_size([96.0, 28.0].into()),
                    )
                    .on_disabled_hover_text("Search is already running");
                if search.clicked() {
                    self.run_action(Self::start_search);
                }

                let refine = ui
                    .add_enabled(
                        !self.is_searching(),
                        egui::Button::new("Refine").min_size([96.0, 28.0].into()),
                    )
                    .on_disabled_hover_text("Wait for the current search to finish");
                if refine.clicked() {
                    self.run_action(Self::refine);
                }
            });

            ui.add_space(8.0);
            self.draw_search_progress(ui);
        });

        ui.add_space(10.0);
        self.draw_details(ui);
    }

    fn draw_search_progress(&self, ui: &mut egui::Ui) {
        let fraction = self.search_fraction();
        let percentage = fraction * 100.0;
        ui.add(
            egui::ProgressBar::new(fraction)
                .show_percentage()
                .text(format!(
                    "{percentage:.1}% | {} found | {} / {}",
                    self.search_progress.found_count,
                    format_bytes(self.search_progress.scanned_bytes),
                    format_bytes(self.search_progress.total_bytes)
                )),
        );
    }

fn draw_process_picker(&mut self, ui: &mut egui::Ui) {
    if !self.process_picker_open {
        return;
    }

    let size = ui.available_size();
    let mut open = self.process_picker_open;
    let mut selected_pid = None;
    let mut close_picker = false;
    
    egui::Window::new("Choose process")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .max_width(size.x * 0.95)
        .max_height(size.y * 0.95)
        .default_size(egui::vec2(600.0, 450.0)) 
        .show(ui.ctx(), |ui| {
            if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                close_picker = true;
            }
            if ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                selected_pid = self.picked_process;
            }

            ui.horizontal(|ui| {
                ui.label("Filter");
                let filter_width = (ui.available_width() - 200.0).max(150.0);
                let filter_response = ui.add(
                    egui::TextEdit::singleline(&mut self.process_filter)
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
                    .add_enabled(
                        self.picked_process.is_some(),
                        egui::Button::new("Use Selected"),
                    )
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
                    egui::RichText::new(format!(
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
                ui.add_sized([w_pid, 18.0], egui::Label::new(egui::RichText::new("PID").strong()));
                ui.add_sized([w_name, 18.0], egui::Label::new(egui::RichText::new("Name").strong()));
                ui.add_sized([w_args, 18.0], egui::Label::new(egui::RichText::new("Arguments").strong()));
            });
            ui.separator();

            let list_height = (ui.available_height() - 120.0).max(180.0);
            egui::ScrollArea::vertical()
                .max_height(list_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for process in &visible_processes {
                        let row_selected = self.picked_process == Some(process.pid);
                        
                        let response = ui.horizontal(|ui| {
                            ui.set_min_width(ui.available_width());
                            if ui
                                .add_sized(
                                    [w_pid, 20.0],
                                    egui::Button::new(format!("{}", process.pid)),
                                )
                                .clicked()
                            {
                                self.picked_process = Some(process.pid);
                            }

                            ui.add_sized(
                                [w_name, 20.0],
                                egui::Label::new(
                                    egui::RichText::new(&process.name).strong()
                                )
                                .truncate()
                            );

                            // 参数列
                            ui.add_sized(
                                [w_args, 20.0],
                                egui::Label::new(egui::RichText::new(truncate_text(&process.args, 140)).weak())
                                    .truncate()
                            );
                        })
                        .response
                        .interact(egui::Sense::click());

                        if row_selected {
                            ui.painter().rect_filled(
                                response.rect,
                                3.0,
                                egui::Color32::from_rgba_unmultiplied(80, 120, 200, 28),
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
                ui.label(egui::RichText::new("Selected process").strong());
                ui.horizontal(|ui| {
                    ui.label("PID:");
                    ui.monospace(process.pid.to_string());
                    ui.separator();
                    ui.label("Name:");
                    ui.monospace(&process.name);
                });
                ui.label(egui::RichText::new(&process.args).weak());
                ui.label(
                    egui::RichText::new("Double-click a row or press Enter to use the selected process.")
                        .small()
                        .weak(),
                );
            } else {
                ui.label(egui::RichText::new("Select a process to preview details.").weak());
            }
        });

    self.process_picker_open = open && !close_picker;
    if let Some(pid) = selected_pid {
        self.pid_input = pid.to_string();
        self.process_picker_open = false;
        self.run_action(Self::set_pid);
    }
}

    fn draw_details(&self, ui: &mut egui::Ui) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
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
                    egui::Color32::YELLOW,
                    format!("Result limit reached: {MAX_RESULTS}"),
                );
            }

            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Tip: values accept decimal, 0x-prefixed hex, or plain string.",
                )
                .small()
                .weak(),
            );
        });
    }

    fn draw_results(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Results");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{} addresses", self.results.len())).weak());
            });
        });
        ui.separator();

        if self.results.is_empty() {
            ui.vertical_centered_justified(|ui| {
                ui.add_space(80.0);
                ui.label(egui::RichText::new("No results yet").size(18.0).weak());
                ui.label("Set a PID and run Search to populate this table.");
            });
            return;
        }

        ui.horizontal(|ui| {
            ui.add_sized([90.0, 20.0], egui::Label::new(egui::RichText::new("Index").strong()));
            ui.add_sized(
                [180.0, 20.0],
                egui::Label::new(egui::RichText::new("Address").strong()),
            );
            ui.label(egui::RichText::new("Value").strong());
        });
        ui.separator();

        let results = self.results.clone();
        let mut dbl_click_idx: Option<usize> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (idx, addr) in results.iter().copied().enumerate() {
                let selected = self.selected == Some(idx);
                let is_editing = self.editing_idx == Some(idx);
                let response = ui
                    .horizontal(|ui| {
                        let sel = ui.add_sized(
                            [90.0, 20.0],
                            egui::Button::selectable(selected, format!("{idx:06}")),
                        );
                        if sel.clicked() {
                            self.selected = Some(idx);
                        }
                        ui.monospace(format!("0x{addr:016x}"));
                        if is_editing {
                            let edit_response = ui.add_sized(
                                [ui.available_width().max(60.0), 20.0],
                                egui::TextEdit::singleline(&mut self.edit_buffer)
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
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                self.editing_idx = None;
                                self.edit_buffer.clear();
                            }
                        } else {
                            let value_text = self.current_values.get(idx).and_then(|v| v.as_deref()).unwrap_or("...");
                            let val = ui.add(
                                egui::Label::new(egui::RichText::new(value_text).monospace())
                                    .sense(egui::Sense::click()),
                            );
                            if val.double_clicked() {
                                dbl_click_idx = Some(idx);
                            }
                        }
                    })
                    .response;

                if selected {
                    let rect = response.rect;
                    ui.painter().rect_filled(
                        rect,
                        3.0,
                        egui::Color32::from_rgba_unmultiplied(80, 120, 200, 28),
                    );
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

    fn run_action(&mut self, action: fn(&mut Self) -> Result<()>) {
        if let Err(err) = action(self) {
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

    fn open_process_picker(&mut self) {
        self.process_picker_open = true;
        self.refresh_processes();
    }

    fn picked_process_info(&self) -> Option<&ProcessInfo> {
        self.picked_process
            .and_then(|pid| self.processes.iter().find(|process| process.pid == pid))
    }

    fn ensure_picked_process_visible(&mut self) {
        if let Some(pid) = self.picked_process {
            let filter = self.process_filter.trim().to_ascii_lowercase();
            let visible = self
                .processes
                .iter()
                .any(|process| process.pid == pid && process_matches_filter(process, &filter));
            if !visible {
                self.picked_process = None;
            }
        }
    }

    fn refresh_processes(&mut self) {
        match list_processes() {
            Ok(processes) => {
                self.processes = processes;
                self.ensure_picked_process_visible();
                self.add_log(format!("loaded {} processes", self.processes.len()));
            }
            Err(err) => {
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
    }

    fn set_pid(&mut self) -> Result<()> {
        let pid = parse_i32(&self.pid_input).context("invalid pid")?;
        proc_maps(pid).with_context(|| format!("cannot read /proc/{pid}/maps"))?;
        self.pid = Some(pid);
        self.process_name = std::fs::read_to_string(format!("/proc/{pid}/comm"))
            .ok()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        self.results.clear();
        self.current_values.clear();
        self.values_read_up_to = 0;
        self.selected = None;
        self.editing_idx = None;
        self.edit_buffer.clear();
        self.search_progress = SearchProgress::default();
        self.add_log(format!("pid set to {pid}"));
        Ok(())
    }

    fn start_search(&mut self) -> Result<()> {
        let pid = self.require_pid()?;
        if self.search_input.is_empty() {
            bail!("enter a search value");
        }
        let value_bytes = self.search_type.parse_to_bytes(&self.search_input)?;
        let value_display = self.search_type.format_value(&self.search_input);

        if self.search_task.is_some() {
            bail!("search already running");
        }

        let (sender, receiver) = mpsc::channel();
        let value_bytes = value_bytes.clone();
        thread::spawn(move || {
            let result = (|| -> Result<Vec<u64>> {
                let _guard = TraceGuard::attach(pid)?;
                let maps = proc_maps(pid)?;
                search_process_with_progress(pid, &maps, &value_bytes, |progress| {
                    let _ = sender.send(SearchMessage::Progress(progress));
                }, |found| {
                    let _ = sender.send(SearchMessage::Found(found.to_vec()));
                })
            })()
            .map_err(|err| format!("{err:#}"));

            let _ = sender.send(SearchMessage::Finished(result));
        });

        self.results.clear();
        self.current_values.clear();
        self.values_read_up_to = 0;
        self.selected = None;
        self.editing_idx = None;
        self.edit_buffer.clear();
        self.search_progress = SearchProgress::default();
        self.search_task = Some(SearchTask { receiver });
        self.last_search_value_str = value_display.clone();
        self.add_log(format!(
            "searching for {} ({})",
            value_display,
            self.search_type.display_name()
        ));
        Ok(())
    }

    fn refine(&mut self) -> Result<()> {
        let pid = self.require_pid()?;
        if self.results.is_empty() {
            bail!("no results to refine");
        }
        let value_bytes = self.search_type.parse_to_bytes(&self.search_input)?;
        let value_display = self.search_type.format_value(&self.search_input);

        let _guard = TraceGuard::attach(pid)?;
        self.results.retain(|addr| {
            read_exact(pid, *addr, value_bytes.len()).is_ok_and(|buf| buf == value_bytes)
        });
        self.current_values = vec![None; self.results.len()];
        self.values_read_up_to = 0;

        self.selected = match (self.selected, self.results.is_empty()) {
            (_, true) => None,
            (Some(selected), false) => Some(min(selected, self.results.len() - 1)),
            (None, false) => Some(0),
        };
        self.last_search_value_str = value_display.clone();
        self.search_progress = SearchProgress {
            scanned_bytes: self.results.len() as u64 * value_bytes.len() as u64,
            total_bytes: self.results.len() as u64 * value_bytes.len() as u64,
            found_count: self.results.len(),
        };
        self.add_log(format!("refined to {} addresses for {}", self.results.len(), value_display));
        Ok(())
    }

    fn require_pid(&self) -> Result<i32> {
        self.pid.ok_or_else(|| anyhow!("set pid first"))
    }

    fn start_editing(&mut self, idx: usize, addr: u64) {
        if let Some(pid) = self.pid {
            let size = self
                .search_type
                .value_size()
                .unwrap_or(64);
            if let Ok(bytes) = read_exact(pid, addr, size) {
                self.edit_buffer = self.search_type.format_bytes_to_string(&bytes);
            } else {
                self.edit_buffer = String::new();
            }
        } else {
            self.edit_buffer = String::new();
        }
        self.editing_idx = Some(idx);
        self.edit_just_started = true;
    }

    fn commit_edit(&mut self) -> Result<()> {
        let pid = self.require_pid()?;
        let idx = self
            .editing_idx
            .ok_or_else(|| anyhow!("not editing"))?;
        let addr = self
            .results
            .get(idx)
            .copied()
            .ok_or_else(|| anyhow!("address not found"))?;
        if self.edit_buffer.is_empty() {
            bail!("enter a value");
        }
        let value_bytes = self.search_type.parse_to_bytes(&self.edit_buffer)?;
        let value_display = self.search_type.format_value(&self.edit_buffer);

        self.add_log(format!("writing {} to 0x{addr:016x} ...", value_display));
        let _guard = TraceGuard::attach(pid)?;
        write_exact(pid, addr, &value_bytes)
            .context("process_vm_writev failed - try running as root")?;

        self.editing_idx = None;
        self.edit_buffer.clear();
        if let Some(cached) = self.current_values.get_mut(idx) {
            cached.replace(value_display.clone());
        }
        self.add_log(format!("wrote {} to 0x{addr:016x}", value_display));
        Ok(())
    }

    fn read_more_values(&mut self) {
        const BATCH: usize = 200;
        let Some(pid) = self.pid else { return; };
        if self.results.is_empty() {
            return;
        }
        if self.values_read_up_to >= self.results.len() {
            self.values_read_up_to = 0;
        }
        let end = min(self.results.len(), self.values_read_up_to + BATCH);
        for i in self.values_read_up_to..end {
            let addr = self.results[i];
            let size = self.search_type.value_size().unwrap_or(32);
            let bytes = read_exact(pid, addr, size);
            self.current_values[i] = match bytes {
                Ok(b) => Some(self.search_type.format_bytes_to_string(&b)),
                Err(_) => Some("<?>".to_string()),
            };
        }
        self.values_read_up_to = end;
    }

    fn add_log(&mut self, msg: String) {
        let now = Local::now();
        let time = now.format("%H:%M:%S").to_string();
        let pid_str = self
            .pid
            .map_or("--".to_string(), |p| p.to_string());
        let name = if self.process_name.is_empty() {
            "--"
        } else {
            &self.process_name
        };
        let line = format!("[{}] [{}] [{}] {}", time, pid_str, name, msg);
        self.logs.push(line);
        if self.logs.len() > MAX_LOG {
            self.logs.remove(0);
        }
        self.status = msg;
    }

    fn selected_address(&self) -> Option<u64> {
        self.selected.and_then(|idx| self.results.get(idx).copied())
    }

    fn poll_search_task(&mut self) {
        let Some(task) = self.search_task.take() else {
            return;
        };

        let mut finished = None;
        while let Ok(message) = task.receiver.try_recv() {
            match message {
                SearchMessage::Progress(progress) => self.search_progress = progress,
                SearchMessage::Found(found) => {
                    self.results.extend(found);
                    self.current_values.resize(self.results.len(), None);
                    self.search_progress.found_count = self.results.len();
                }
                SearchMessage::Finished(result) => finished = Some(result),
            }
        }

        if let Some(result) = finished {
            match result {
                Ok(_) => {
                    self.selected = (!self.results.is_empty()).then_some(0);
                    self.search_progress.found_count = self.results.len();
                    self.add_log(format!("found {} addresses", self.results.len()));
                }
                Err(err) => {
                    self.results.clear();
                    self.current_values.clear();
                    self.values_read_up_to = 0;
                    self.selected = None;
                    let err_msg = err.to_string();
                    self.add_log(format!("{err_msg}"));
                    self.toasts.add(Toast {
                        text: err_msg.clone().into(),
                        kind: ToastKind::Error,
                        options: ToastOptions::default()
                            .duration_in_seconds(8.0)
                            .show_progress(true)
                            .show_icon(true),
                        ..Default::default()
                    });
                }
            }
        } else {
            self.search_task = Some(task);
        }
    }

    fn is_searching(&self) -> bool {
        self.search_task.is_some()
    }

    fn search_fraction(&self) -> f32 {
        if self.search_progress.total_bytes == 0 {
            return 0.0;
        }

        (self.search_progress.scanned_bytes as f32 / self.search_progress.total_bytes as f32)
            .clamp(0.0, 1.0)
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;

    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn process_matches_filter(process: &ProcessInfo, filter: &str) -> bool {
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

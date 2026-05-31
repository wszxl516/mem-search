use std::{
    cmp::min,
    sync::mpsc::{self, Receiver},
    thread,
};

use anyhow::{Context, Result, anyhow, bail};
use chrono::Local;
use eframe::egui::{self, vec2, Color32, RichText};
use egui_toast::{Toast, ToastKind, ToastOptions, Toasts};

use crate::{
    memory::{SearchProgress, read_exact, search_process_with_progress, write_exact},
    parse::parse_i32,
    proc_maps::proc_maps,
    process::{ProcessInfo, list_processes},
    ptrace::TraceGuard,
};
mod controls;
mod details;
mod process;
mod result;
mod search;
use process::process_matches_filter;
use search::SearchType;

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
    perms_ok: Option<bool>,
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
            perms_ok: None,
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

        if self.perms_ok.is_none() {
            self.check_permissions();
        }

        if self.perms_ok == Some(false) {
            ui.horizontal(|ui| {
                let _ = ui.add(
                    egui::Label::new(
                        RichText::new("⚠ Insufficient permissions — run as root or assign CAP_SYS_PTRACE")
                            .color(Color32::YELLOW)
                            .size(13.0),
                    )
                    .sense(egui::Sense::hover()),
                );
            });
            ui.separator();
        }

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                let size = vec2(ui.available_width() * 0.3, ui.available_height());
                ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
                    self.draw_controls(ui);
                    self.search(ui);
                    self.draw_details(ui);
                });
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
        egui::ScrollArea::vertical()
            .max_height(80.0)
            .show(ui, |ui| {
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
                search_process_with_progress(
                    pid,
                    &maps,
                    &value_bytes,
                    |progress| {
                        let _ = sender.send(SearchMessage::Progress(progress));
                    },
                    |found| {
                        let _ = sender.send(SearchMessage::Found(found.to_vec()));
                    },
                )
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
        self.add_log(format!(
            "refined to {} addresses for {}",
            self.results.len(),
            value_display
        ));
        Ok(())
    }

    fn require_pid(&self) -> Result<i32> {
        self.pid.ok_or_else(|| anyhow!("set pid first"))
    }

    fn start_editing(&mut self, idx: usize, addr: u64) {
        if let Some(pid) = self.pid {
            let size = self.search_type.value_size().unwrap_or(64);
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
        let idx = self.editing_idx.ok_or_else(|| anyhow!("not editing"))?;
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
        let Some(pid) = self.pid else {
            return;
        };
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
        let pid_str = self.pid.map_or("--".to_string(), |p| p.to_string());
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

    fn check_permissions(&mut self) {
        let ok = unsafe { libc::geteuid() == 0 }
            || std::fs::read_to_string("/proc/self/status")
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find_map(|line| line.strip_prefix("CapEff:\t"))
                        .and_then(|cap| u64::from_str_radix(cap.trim(), 16).ok())
                        .map(|mask| (mask & (1u64 << 19)) != 0)
                })
                .unwrap_or(false);

        self.perms_ok = Some(ok);

        if !ok {
            let msg = "Running without CAP_SYS_PTRACE. Search and write may fail for processes not owned by you. Run as root or assign the capability.";
            self.add_log(format!("warning: {msg}"));
            self.toasts.add(Toast {
                text: msg.into(),
                kind: ToastKind::Warning,
                options: ToastOptions::default()
                    .duration_in_seconds(10.0)
                    .show_progress(true)
                    .show_icon(true),
                ..Default::default()
            });
        }
    }
}

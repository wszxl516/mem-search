use super::MemSearchApp;
use crate::parse::{
    parse_f32, parse_f64, parse_i8, parse_i16, parse_i32, parse_i64, parse_u8, parse_u16,
    parse_u32, parse_u64,
};
use anyhow::Result;
use eframe::egui::{Button, ComboBox, Frame, Key, ProgressBar, RichText, TextEdit, Ui};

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
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchType {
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
    pub fn parse_to_bytes(self, input: &str) -> Result<Vec<u8>> {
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

    pub fn format_value(self, input: &str) -> String {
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

    pub fn value_size(self) -> Option<usize> {
        match self {
            SearchType::U8 | SearchType::I8 => Some(1),
            SearchType::U16 | SearchType::I16 => Some(2),
            SearchType::U32 | SearchType::I32 | SearchType::F32 => Some(4),
            SearchType::U64 | SearchType::I64 | SearchType::F64 => Some(8),
            SearchType::Ascii => None,
        }
    }

    pub fn format_bytes_to_string(self, bytes: &[u8]) -> String {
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
                s.split('\0').next().unwrap_or("").to_string()
            }
        }
    }

    pub fn display_name(self) -> &'static str {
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
impl MemSearchApp {
    pub fn draw_search_progress(&self, ui: &mut Ui) {
        let fraction = self.search_fraction();
        let percentage = fraction * 100.0;
        ui.add(ProgressBar::new(fraction).show_percentage().text(format!(
            "{percentage:.1}% | {} found | {} / {}",
            self.search_progress.found_count,
            format_bytes(self.search_progress.scanned_bytes),
            format_bytes(self.search_progress.total_bytes)
        )));
    }
    pub fn search(&mut self, ui: &mut Ui) {
        Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("Search");
            ui.label(RichText::new("Select type to search.").weak());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Type");
                ComboBox::from_id_salt("type_select")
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
                TextEdit::singleline(&mut self.search_input)
                    .hint_text("decimal, 0x hex, or string")
                    .desired_width(f32::INFINITY),
            );
            if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                self.run_action(Self::start_search);
            }

            ui.horizontal(|ui| {
                let search = ui
                    .add_enabled(
                        !self.is_searching(),
                        Button::new("Search").min_size([96.0, 28.0].into()),
                    )
                    .on_disabled_hover_text("Search is already running");
                if search.clicked() {
                    self.run_action(Self::start_search);
                }

                let refine = ui
                    .add_enabled(
                        !self.is_searching(),
                        Button::new("Refine").min_size([96.0, 28.0].into()),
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
    }
}

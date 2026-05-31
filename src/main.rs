mod memory;
mod parse;
mod proc_maps;
mod process;
mod ptrace;
mod ui;

use anyhow::Result;

fn main() -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([800.0, 600.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "mem_search",
        options,
        Box::new(|_cc| Ok(Box::new(ui::MemSearchApp::default()))),
    )
    .map_err(|err| anyhow::anyhow!(err.to_string()))
}

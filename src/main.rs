#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod catalog;
mod compression;
mod conversion;
mod icons;
mod installer;
mod pdf;
mod pdf_tool;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([920.0, 620.0])
            .with_title("Magic Box · 效率工具箱"),
        ..Default::default()
    };
    eframe::run_native(
        "Magic Box",
        options,
        Box::new(|cc| Ok(Box::new(app::MagicBox::new(cc)))),
    )
}

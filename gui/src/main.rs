#![windows_subsystem = "windows"]

mod app;
mod process;
mod spec;
mod startup;

use eframe::egui;

fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/09D.png")).expect("09D icon")
}

fn main() -> std::process::ExitCode {
    startup::run()
}

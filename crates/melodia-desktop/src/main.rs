//! Melodia for Windows, Linux and macOS.

// Without this, Windows opens a console behind the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

struct Desktop(melodia_app::App);

impl eframe::App for Desktop {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.ui(ui);
    }
}

fn main() -> eframe::Result {
    // Opens a made-up score to try unfinished parts of the interface with.
    let proof = std::env::args().any(|argument| argument == "--interface-proof");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(melodia_app::NAME)
            .with_app_id("net.melodia.Melodia")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([480.0, 320.0])
            // Until Melodia has an icon, an empty one keeps out egui's.
            .with_icon(egui::IconData::default()),
        ..Default::default()
    };
    eframe::run_native(
        melodia_app::NAME,
        options,
        Box::new(move |creation| {
            let languages: Vec<String> = sys_locale::get_locales().collect();
            let start = if proof {
                melodia_app::App::interface_proof
            } else {
                melodia_app::App::new
            };
            Ok(Box::new(Desktop(start(&creation.egui_ctx, &languages))))
        }),
    )
}

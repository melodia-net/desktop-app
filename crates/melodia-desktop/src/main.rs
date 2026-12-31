//! Melodia for Windows, Linux and macOS.

// Without this, Windows opens a console behind the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backups;
mod files;
mod finale;
mod keyboard;
#[cfg(windows)]
mod printers;

use eframe::egui;
use winit::event_loop::EventLoop;

/// The program's name for the system, and for the folder with its data.
const ID: &str = "net.melodia.Melodia";

/// Where the settings are kept in eframe's storage.
const SETTINGS: &str = "settings";

/// The instruments that come with Melodia.
static SOUNDS: &[u8] = include_bytes!("../../melodia-audio/sounds/MuseScore_General_Lite.sf3");

struct Desktop(melodia_app::App);

impl eframe::App for Desktop {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.0.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.ui(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(SETTINGS, self.0.save());
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}

/// The day and the time where this computer is.
fn clock() -> melodia_app::Moment {
    use chrono::{Datelike as _, Timelike as _};
    let now = chrono::Local::now();
    melodia_app::Moment {
        year: now.year(),
        month: now.month(),
        day: now.day(),
        hour: now.hour(),
        minute: now.minute(),
    }
}

fn main() -> eframe::Result {
    // Opens a made-up score to try unfinished parts of the interface with.
    let proof = std::env::args_os().any(|argument| argument == "--interface-proof");
    // Double-clicking a score starts Melodia with its path.
    let score = std::env::args_os()
        .skip(1)
        .find(|argument| !argument.to_string_lossy().starts_with("--"));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(melodia_app::NAME)
            .with_app_id(ID)
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([480.0, 320.0])
            // Until Melodia has an icon, an empty one keeps out egui's.
            .with_icon(egui::IconData::default()),
        ..Default::default()
    };
    let events = EventLoop::with_user_event().build()?;
    let window = eframe::create_native(
        melodia_app::NAME,
        options,
        Box::new(move |creation| {
            let saved = creation
                .storage
                .and_then(|storage| storage.get_string(SETTINGS));
            let folder = eframe::storage_dir(ID);
            let app = melodia_app::App::new(
                &creation.egui_ctx,
                melodia_app::Setup {
                    languages: sys_locale::get_locales().collect(),
                    saved,
                    files: Box::new(files::DesktopFiles::new(creation)),
                    backups: folder.map(|folder| {
                        let folder = backups::Folder::new(folder.join("recovery"));
                        Box::new(folder) as Box<dyn melodia_app::Backups>
                    }),
                    #[cfg(windows)]
                    printers: Some(Box::new(printers::WindowsPrinters::new(creation))),
                    // Linux and macOS come with their own releases.
                    #[cfg(not(windows))]
                    printers: None,
                    readers: vec![finale::reader()],
                    sounds: Some(SOUNDS),
                    keyboards: Some(Box::new(melodia_midi::Keyboards::find)),
                    interface_proof: proof,
                    // Set by packaging/windows/build.ps1.
                    test_build: option_env!("MELODIA_TEST_BUILD"),
                    clock,
                },
            );
            if let Some(score) = &score {
                app.load(&score.to_string_lossy());
            }
            Ok(Box::new(Desktop(app)))
        }),
        &events,
    );
    events.run_app(&mut keyboard::NamedKeys(window))?;
    Ok(())
}

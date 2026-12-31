//! Melodia for web browsers. Empty on other targets.
#![cfg(target_arch = "wasm32")]

use std::io::ErrorKind;

use eframe::egui;
use melodia_app::{Files, Inbox, Kind, Message, Write};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

/// Where the settings are kept in the browser's storage.
const SETTINGS: &str = "settings";

struct Web(melodia_app::App);

impl eframe::App for Web {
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

/// Opens scores with the browser's own dialog. A page never learns where a file
/// is on the disk, so it cannot open one again later.
struct WebFiles;

impl Files for WebFiles {
    fn choose(&self, kind: &str, extensions: &[&'static str], inbox: Inbox) {
        let dialog = rfd::AsyncFileDialog::new().add_filter(kind, extensions);
        let chosen = dialog.pick_file();
        spawn_local(async move {
            if let Some(file) = chosen.await {
                let contents = file.read().await;
                inbox.deliver(&file.file_name(), None, Ok(contents));
            }
        });
    }

    fn load(&self, path: &str, inbox: Inbox) {
        inbox.deliver(path, None, Err(ErrorKind::NotFound.into()));
    }

    fn take_dropped(&self, file: egui::DroppedFileHandle, inbox: Inbox) {
        spawn_local(async move {
            let contents = file.bytes_async().await.map_err(std::io::Error::other);
            inbox.deliver(&file.path().to_string_lossy(), None, contents);
        });
    }

    /// Downloads the file, as the first of the kinds, because the browser does
    /// not say which one was chosen.
    fn save_as(&self, name: &str, kinds: Vec<Kind>, write: Write, inbox: Inbox) {
        let Some(kind) = kinds.first() else {
            return;
        };
        let name = format!("{name}.{}", kind.extension);
        let written = match write(&name) {
            Ok(written) => written,
            Err(reason) => return inbox.saved(&name, None, Err(reason)),
        };
        let mut files = vec![(name.clone(), written.contents)];
        if let Some(more) = &written.more {
            for (name, contents) in more.names(&name) {
                files.push((name, contents.to_vec()));
            }
        }
        spawn_local(async move {
            for (name, contents) in files {
                let dialog = rfd::AsyncFileDialog::new().set_file_name(&name);
                let Some(file) = dialog.save_file().await else {
                    return;
                };
                if file.write(&contents).await.is_err() {
                    return inbox.saved(&name, None, Err(Message::new("save-unwritable")));
                }
            }
            inbox.saved(&name, None, Ok(written.warnings));
        });
    }

    fn save(&self, path: &str, _write: Write, inbox: Inbox) {
        // Nothing has a path here, so every file is saved as a new one.
        inbox.saved(path, None, Err(Message::new("save-unwritable")));
    }
}

/// The day and the time where the browser is.
fn clock() -> melodia_app::Moment {
    let now = js_sys::Date::new_0();
    melodia_app::Moment {
        year: i32::try_from(now.get_full_year()).unwrap_or_default(),
        month: now.get_month() + 1,
        day: now.get_date(),
        hour: now.get_hours(),
        minute: now.get_minutes(),
    }
}

/// Starts Melodia in a canvas.
///
/// # Errors
/// Fails if the browser offers no usable graphics.
#[wasm_bindgen]
pub async fn start(canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let languages: Vec<String> = web_sys::window()
        .and_then(|window| window.navigator().language())
        .into_iter()
        .collect();
    eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |creation| {
                let saved = creation
                    .storage
                    .and_then(|storage| storage.get_string(SETTINGS));
                Ok(Box::new(Web(melodia_app::App::new(
                    &creation.egui_ctx,
                    melodia_app::Setup {
                        languages,
                        saved,
                        files: Box::new(WebFiles),
                        backups: None,
                        // Browsers print the PDF.
                        printers: None,
                        readers: Vec::new(),
                        // The page would have to load 40 MB for them first.
                        sounds: None,
                        keyboards: None,
                        interface_proof: false,
                        test_build: None,
                        clock,
                    },
                ))))
            }),
        )
        .await
}

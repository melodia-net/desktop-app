//! Opens scores from the disk, with the system's own dialog. Files are read on
//! a thread of their own, so that the window never waits for them.

use std::{path::Path, thread};

use eframe::egui;
use melodia_app::{Files, Inbox};
use rfd::AsyncFileDialog;

/// Keeps a dialog in front of the window it belongs to.
type Attach = Box<dyn Fn(AsyncFileDialog) -> AsyncFileDialog>;

pub(crate) struct DesktopFiles(Attach);

impl DesktopFiles {
    pub(crate) fn new(creation: &eframe::CreationContext<'_>) -> Self {
        let window = creation.winit_window().cloned();
        Self(Box::new(move |dialog| match &window {
            Some(window) => dialog.set_parent(window),
            None => dialog,
        }))
    }
}

impl Files for DesktopFiles {
    fn choose(&self, kind: &str, extensions: &[&'static str], inbox: Inbox) {
        let dialog = (self.0)(AsyncFileDialog::new().add_filter(kind, extensions));
        // macOS only opens the dialog from the window's own thread.
        let chosen = dialog.pick_file();
        thread::spawn(move || {
            if let Some(file) = pollster::block_on(chosen) {
                deliver(file.path(), &inbox);
            }
        });
    }

    fn load(&self, path: &str, inbox: Inbox) {
        let path = path.to_owned();
        thread::spawn(move || deliver(Path::new(&path), &inbox));
    }

    fn take_dropped(&self, file: egui::DroppedFileHandle, inbox: Inbox) {
        thread::spawn(move || deliver(file.path(), &inbox));
    }
}

fn deliver(path: &Path, inbox: &Inbox) {
    let name = path.file_name().unwrap_or(path.as_os_str());
    // A relative path would mean another file in the next run.
    let full = std::path::absolute(path).ok();
    let full = full.and_then(|path| path.to_str().map(str::to_owned));
    inbox.deliver(&name.to_string_lossy(), full, std::fs::read(path));
}

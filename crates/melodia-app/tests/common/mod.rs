//! Opens Melodia the way the desktop program does, with files from memory.

use std::{cell::RefCell, rc::Rc};

use egui_kittest::{Harness, HarnessBuilder};
use melodia_app::{App, Files, Inbox, Setup};

/// The files that the program can get at: name and contents.
#[derive(Clone, Default)]
pub struct Disk(pub Rc<RefCell<Vec<(&'static str, String)>>>);

impl Files for Disk {
    /// "Chooses" the last file.
    fn choose(&self, _kind: &str, _extensions: &[&'static str], inbox: Inbox) {
        let last = self.0.borrow().last().map(|(name, _)| *name);
        if let Some(name) = last {
            self.load(name, inbox);
        }
    }

    fn load(&self, path: &str, inbox: Inbox) {
        let files = self.0.borrow();
        let found = files.iter().find(|(name, _)| *name == path);
        let contents = found
            .map(|(_, contents)| contents.clone().into_bytes())
            .ok_or(std::io::ErrorKind::NotFound.into());
        inbox.deliver(path, Some(path.to_owned()), contents);
    }

    fn take_dropped(&self, file: egui::DroppedFileHandle, inbox: Inbox) {
        self.load(file.path().to_str().expect("a plain name"), inbox);
    }
}

pub fn setup(language: &str, interface_proof: bool) -> Setup {
    Setup {
        languages: vec![language.to_owned()],
        saved: None,
        files: Box::new(Disk::default()),
        readers: Vec::new(),
        sounds: None,
        interface_proof,
        test_build: None,
    }
}

/// Opens the window, and keeps the app in reach.
#[allow(
    dead_code,
    reason = "each test file is a program, and not all of them open it"
)]
pub fn open(builder: HarnessBuilder<Option<App>>, setup: Setup) -> Harness<'static, Option<App>> {
    let mut setup = Some(setup);
    let mut window = builder.build_ui_state(
        move |ui, app: &mut Option<App>| {
            app.get_or_insert_with(|| App::new(ui.ctx(), setup.take().expect("one app")))
                .ui(ui);
        },
        None,
    );
    window.run();
    window
}

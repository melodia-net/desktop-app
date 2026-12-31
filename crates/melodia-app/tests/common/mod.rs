//! Opens Melodia the way the desktop program does, with files from memory.

use std::{cell::RefCell, rc::Rc};

use egui_kittest::{Harness, HarnessBuilder};
use melodia_app::{App, Files, Inbox, Kind, Setup, Write};

/// The files that the program can get at: name and contents.
#[derive(Clone, Default)]
pub struct Disk(pub Rc<RefCell<Vec<File>>>);

pub type File = (String, Vec<u8>);

impl Files for Disk {
    /// "Chooses" the last file.
    fn choose(&self, _kind: &str, _extensions: &[&'static str], inbox: Inbox) {
        let last = self.0.borrow().last().map(|(name, _)| name.clone());
        if let Some(name) = last {
            self.load(&name, inbox);
        }
    }

    fn load(&self, path: &str, inbox: Inbox) {
        let files = self.0.borrow();
        let found = files.iter().find(|(name, _)| name == path);
        let contents = found
            .map(|(_, contents)| contents.clone())
            .ok_or(std::io::ErrorKind::NotFound.into());
        inbox.deliver(path, Some(path.to_owned()), contents);
    }

    fn take_dropped(&self, file: egui::DroppedFileHandle, inbox: Inbox) {
        self.load(file.path().to_str().expect("a plain name"), inbox);
    }

    /// "Chooses" the first kind, under the name that is suggested.
    fn save_as(&self, name: &str, kinds: Vec<Kind>, write: Write, inbox: Inbox) {
        self.save(&format!("{name}.{}", kinds[0].extension), write, inbox);
    }

    fn save(&self, path: &str, write: Write, inbox: Inbox) {
        let ending = path.rsplit('.').next().expect("an ending");
        let result = write(ending).map(|written| {
            let mut files = self.0.borrow_mut();
            files.retain(|(name, _)| name != path);
            if let Some(more) = &written.more {
                let (stem, ending) = path.rsplit_once('.').expect("an ending");
                for (name, contents) in more.names(stem) {
                    files.push((format!("{name}.{ending}"), contents.to_vec()));
                }
            }
            files.push((path.to_owned(), written.contents));
            written.warnings
        });
        inbox.saved(path, Some(path.to_owned()), result);
    }
}

pub fn setup(language: &str, interface_proof: bool) -> Setup {
    Setup {
        languages: vec![language.to_owned()],
        saved: None,
        files: Box::new(Disk::default()),
        backups: None,
        printers: None,
        readers: Vec::new(),
        sounds: None,
        keyboards: None,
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

/// A made-up quartet as `MusicXML`, with eight notes in each measure.
#[allow(
    dead_code,
    reason = "each test file is a program, and not all of them open it"
)]
pub fn quartet(measures: usize) -> String {
    use std::fmt::Write as _;
    let parts = [
        ("Violin 1", 'G', 2, 5),
        ("Violin 2", 'G', 2, 4),
        ("Viola", 'C', 3, 4),
        ("Cello", 'F', 4, 3),
    ];
    let mut score = String::from(
        "<score-partwise version='4.0'><work><work-title>Quartet</work-title></work>\
         <identification><creator type='composer'>Nobody</creator>\
         <rights>In the public domain</rights></identification><part-list>",
    );
    for (index, (name, ..)) in parts.iter().enumerate() {
        write!(
            score,
            "<score-part id='P{index}'><part-name>{name}</part-name></score-part>"
        )
        .expect("text can grow");
    }
    score.push_str("</part-list>");
    for (index, (_, clef, line, octave)) in parts.iter().enumerate() {
        write!(score, "<part id='P{index}'>").expect("text can grow");
        for measure in 0..measures {
            write!(score, "<measure number='{}'>", measure + 1).expect("text can grow");
            if measure == 0 {
                write!(
                    score,
                    "<attributes><divisions>2</divisions><key><fifths>-2</fifths></key>\
                     <time><beats>4</beats><beat-type>4</beat-type></time>\
                     <clef><sign>{clef}</sign><line>{line}</line></clef></attributes>"
                )
                .expect("text can grow");
            }
            for note in 0..8 {
                let step = char::from(b"CDEFGABC"[(measure * 3 + note * (index + 1)) % 7]);
                let beam = if note % 4 == 0 {
                    "begin"
                } else if note % 4 == 3 {
                    "end"
                } else {
                    "continue"
                };
                write!(
                    score,
                    "<note><pitch><step>{step}</step><octave>{octave}</octave></pitch>\
                     <duration>1</duration><type>eighth</type><beam number='1'>{beam}</beam></note>"
                )
                .expect("text can grow");
            }
            score.push_str("</measure>");
        }
        score.push_str("</part>");
    }
    score.push_str("</score-partwise>");
    score
}

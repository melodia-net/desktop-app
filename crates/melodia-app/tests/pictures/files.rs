use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn unsaved_french() {
    let picture = Picture {
        name: "unsaved-french",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        window.get_by_label("Noire").click();
        window.run();
        window.key_press(Key::A);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn recover() {
    let picture = Picture {
        name: "recover",
        backups: Some(|| Box::new(Crashed)),
        ..QUARTET
    };
    take(&picture, |_| {});
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn file_info() {
    let picture = Picture {
        name: "file-info",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.get_by_label("File").click();
        window.run();
        window.get_by_label_contains("File Info").click();
    });
}

/// A program that ended while someone wrote the quartet.
struct Crashed;

impl melodia_app::Backups for Crashed {
    fn find(&self, inbox: melodia_app::Inbox) {
        let score = crate::common::quartet(60).into_bytes();
        let options = melodia_formats::MusicXmlOptions::default();
        let score = melodia_formats::read_musicxml(&score, options).expect("a score");
        let score = melodia_formats::write_melodia(&score.document, "").expect("a file");
        assert!(inbox.recover("", &score));
    }

    fn keep(&self, _backup: melodia_app::Backup, _inbox: melodia_app::Inbox) {}

    fn discard(&self) {}
}

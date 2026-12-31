use egui::{Key, Modifiers, Theme};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, Window, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn clef_dialog() {
    let picture = Picture {
        name: "clef-dialog",
        ..QUARTET
    };
    take(&picture, |window| {
        open_dialog(window, "Clef");
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn key_dialog_french() {
    let picture = Picture {
        name: "key-dialog-french",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        open_dialog(window, "Armure");
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn time_dialog_dark() {
    let picture = Picture {
        name: "time-dialog-dark",
        language: "en",
        theme: Theme::Dark,
        ..QUARTET
    };
    take(&picture, |window| {
        open_dialog(window, "Time Signature");
    });
}

/// Opens the dialog of a tool for the whole score.
fn open_dialog(window: &mut Window, tool: &str) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::O);
    window.run();
    window.get_by_label(tool).click();
    window.run();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.key_press(Key::Enter);
    window.run();
}

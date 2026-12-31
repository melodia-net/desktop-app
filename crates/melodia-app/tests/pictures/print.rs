use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, open_with_parts, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn print() {
    let picture = Picture {
        name: "print",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::P);
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn print_parts() {
    let picture = Picture {
        name: "print-parts",
        ..QUARTET
    };
    take(&picture, |window| {
        open_with_parts(window, "en");
        window.get_by_label("OK").click();
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::P);
        window.run();
        window.get_by_label("Score and parts").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn print_booklet() {
    let picture = Picture {
        name: "print-booklet",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::P);
        window.run();
        let sheets =
            window.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Pages on the paper");
        sheets.click();
        window.run();
        window
            .get_by_label("Booklet, on the same paper (smaller)")
            .click();
    });
}

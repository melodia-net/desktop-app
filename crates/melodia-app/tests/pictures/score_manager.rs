use egui::{Key, Modifiers, Theme};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn score_manager() {
    let picture = Picture {
        name: "score-manager",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::K);
        window.run();
        window.get_by_label("Viola").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn score_manager_french() {
    let picture = Picture {
        name: "score-manager-french",
        language: "fr",
        theme: Theme::Dark,
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::K);
        window.run();
        window.get_by_label("Ajouter un instrument").click();
        window.run();
        window.get_by_label_contains("Bois").click();
        window.run();
        window.get_by_label_contains("Saxophone alto").click();
        window.run();
        window.get_by_label("Ajouter un instrument").click();
        window.run();
        window.get_by_label_contains("Bois").click();
    });
}

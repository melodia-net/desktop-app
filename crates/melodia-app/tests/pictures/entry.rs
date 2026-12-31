use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn writing() {
    let picture = Picture {
        name: "writing",
        ..QUARTET
    };
    take(&picture, |window| {
        window.get_by_label("Simple Entry").click();
        window.run();
        for key in [
            Key::C,
            Key::Num3,
            Key::Num3,
            Key::E,
            Key::Equals,
            Key::ArrowUp,
            Key::ArrowUp,
            Key::ArrowUp,
        ] {
            window.key_press(key);
            window.run();
        }
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
        window.run();
        window.hover_at(egui::pos2(430.0, 200.0));
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn speedy_french() {
    let picture = Picture {
        name: "speedy-french",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
        window.run();
        window.get_by_label("Saisie rapide").click();
        window.run();
        for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowUp] {
            window.key_press(key);
            window.run();
        }
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num3);
    });
}

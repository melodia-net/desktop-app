use egui::{Key, Modifiers, Theme, Vec2};
use egui_kittest::kittest::Queryable;

use crate::{LAPTOP, Picture, Window, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn options() {
    let picture = Picture {
        name: "options",
        ..LAPTOP
    };
    take(&picture, open_options);
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn options_french_small() {
    let picture = Picture {
        name: "options-french-small",
        language: "fr",
        size: Vec2::new(853.0, 480.0),
        theme: Theme::Dark,
        ..LAPTOP
    };
    take(&picture, |window| {
        open_options(window);
        window.run();
        window.get_by_label("Espacement musical").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn preferences() {
    let picture = Picture {
        name: "preferences",
        ..LAPTOP
    };
    take(&picture, |window| {
        window.get_by_label("Edit").click();
        window.run();
        window.get_by_label_contains("Preferences").click();
    });
}

fn open_options(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND | Modifiers::ALT, Key::A);
}

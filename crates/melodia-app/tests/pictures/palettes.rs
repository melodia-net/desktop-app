use egui::{Key, Modifiers, Theme, Vec2};
use egui_kittest::kittest::Queryable;

use crate::{LAPTOP, Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn palettes() {
    take(&LAPTOP, |window| {
        window.get_by_label("Speedy Entry").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn palettes_and_menu() {
    let picture = Picture {
        name: "palettes-and-menu",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        for name in ["Rests", "File", "Edit", "View"] {
            window.get_by_label("Window").click();
            window.run();
            window.get_by_label(&format!("{name} palette")).click();
            window.run();
            window.key_press(Key::Escape);
            window.run();
        }
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        window.run();
        window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn utilities() {
    let picture = Picture {
        name: "utilities",
        ..QUARTET
    };
    take(&picture, |window| {
        window.get_by_label("Utilities").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn palettes_dark() {
    let picture = Picture {
        name: "palettes-dark",
        theme: Theme::Dark,
        ..LAPTOP
    };
    take(&picture, |window| {
        window.get_by_label("Move Main Tools").click();
        window.run();
        window.get_by_label("Dock at the top").click();
        window.run();
        window.get_by_label("Move Simple Entry palette").click();
        window.run();
        window.get_by_label("Float over the score").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn menu_small() {
    let picture = Picture {
        name: "menu-small",
        size: Vec2::new(1092.0, 480.0),
        ..LAPTOP
    };
    take(&picture, |window| {
        window.get_by_label("View").click();
    });
}

use egui::{Key, Modifiers, Theme};
use egui_kittest::kittest::Queryable;

use crate::{LAPTOP, Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn quartet() {
    take(&QUARTET, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::CloseBracket);
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn quartet_scroll_view() {
    let picture = Picture {
        name: "quartet-scroll-view",
        theme: Theme::Dark,
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::E);
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn facing() {
    let picture = Picture {
        name: "facing",
        ..LAPTOP
    };
    take(&picture, |window| {
        window.get_by_label("View").click();
        window.run();
        window.get_by_label("Facing pages").click();
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::PageDown);
        window.run();
        window.get_by_label("View").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn scroll_view() {
    let picture = Picture {
        name: "scroll-view",
        ..LAPTOP
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::E);
    });
}

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn page_layout() {
    let picture = Picture {
        name: "page-layout",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.get_by_label("Page Layout").click();
        window.run();
        window.key_press(Key::ArrowDown);
        window.run();
    });
}

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn selected() {
    let picture = Picture {
        name: "selected",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
        window.run();
        let at = egui::pos2(430.0, 420.0);
        window.hover_at(at);
        window.run();
        for pressed in [true, false] {
            window.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        window.run();
        window.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
        window.run();
        window.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
        window.run();
        window.get_by_label("Edit").click();
    });
}

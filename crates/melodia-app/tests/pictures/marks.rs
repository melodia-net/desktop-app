use egui::{Key, Modifiers, Theme};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, Window, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn articulation_dialog() {
    let picture = Picture {
        name: "articulation-dialog",
        ..QUARTET
    };
    take(&picture, |window| {
        open_assignment(window, "Articulation", Key::Z);
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn expression_dialog_french() {
    let picture = Picture {
        name: "expression-dialog-french",
        language: "fr",
        theme: Theme::Dark,
        ..QUARTET
    };
    take(&picture, |window| {
        open_assignment(window, "Expression", Key::W);
        window.get_by_label("Indications de tempo").click();
        window.run();
        window.get_by_label("Allegro vivace").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn expression_handles() {
    let picture = Picture {
        name: "expression-handles",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.get_by_label("Expression").click();
        window.run();
        let places = [(Key::Num4, 570.0), (Key::R, 640.0), (Key::M, 705.0)];
        for (key, x) in places {
            let at = egui::pos2(x, 200.0);
            window.hover_at(at);
            window.key_down(key);
            window.run();
            for pressed in [true, false] {
                window.event(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            window.key_up(key);
            window.run();
        }
        window.key_press_modifiers(Modifiers::COMMAND, Key::CloseBracket);
        window.key_press(Key::Tab);
    });
}

/// Opens the dialog that puts something on a key of a tool.
fn open_assignment(window: &mut Window, tool: &str, key: Key) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::O);
    window.run();
    window.get_by_label(tool).click();
    window.run();
    window.key_press_modifiers(Modifiers::SHIFT, key);
    window.run();
}

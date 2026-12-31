use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, Window, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn smart_shapes() {
    let picture = Picture {
        name: "smart-shapes",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.get_by_label("Smart Shape").click();
        window.key_press_modifiers(Modifiers::COMMAND, Key::CloseBracket);
        window.run();
        for (key, from, to) in [
            (Key::S, (367.0, 364.0), (463.0, 345.0)),
            (Key::Comma, (367.0, 420.0), (553.0, 420.0)),
            (Key::Num8, (668.0, 320.0), (740.0, 320.0)),
            (Key::R, (778.0, 320.0), (938.0, 320.0)),
            (Key::V, (367.0, 500.0), (533.0, 500.0)),
            (Key::P, (367.0, 620.0), (553.0, 620.0)),
        ] {
            let (from, to): ((f32, f32), (f32, f32)) = (from, to);
            window.key_down(key);
            window.hover_at(from.into());
            window.run();
            let button = |window: &mut Window, at: (f32, f32), pressed| {
                window.event(egui::Event::PointerButton {
                    pos: at.into(),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
                window.step();
            };
            button(window, from, true);
            for _ in 0..2 {
                window.hover_at(to.into());
                window.step();
            }
            button(window, to, false);
            window.key_up(key);
            window.run();
        }
        window.key_press(Key::Tab);
    });
}

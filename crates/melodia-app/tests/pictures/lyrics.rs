use egui::Key;
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, take, type_at};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn lyrics() {
    let picture = Picture {
        name: "lyrics",
        ..QUARTET
    };
    take(&picture, |window| {
        type_at(
            window,
            "Lyrics",
            egui::pos2(430.0, 420.0),
            "Al-le-lu-ia,  the day is",
        );
        window.key_press(Key::ArrowDown);
        window.run();
        for letter in "come to all".chars() {
            window.event(egui::Event::Text(letter.to_string()));
            window.run();
        }
        let menu = window.get_all_by_label("Lyrics").next();
        menu.expect("a menu").click();
        window.run();
        window.get_by_label_contains("Auto-Number").click();
        window.run();
        window.get_by_label("Verses").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn lyrics_window() {
    let picture = Picture {
        name: "lyrics-window",
        ..QUARTET
    };
    take(&picture, |window| {
        type_at(window, "Lyrics", egui::pos2(430.0, 420.0), "Al-le-");
        let menu = window.get_all_by_label("Lyrics").next();
        menu.expect("a menu").click();
        window.run();
        window.get_by_label("Lyrics Window").click();
        window.run();
        window.get_by_label("Words of verse 1").click();
        window.run();
        for letter in "lu-ia, the day is come".chars() {
            window.event(egui::Event::Text(letter.to_string()));
            window.run();
        }
        window.get_by_label("Click Assignment").click();
        window.run();
        let menu = window.get_all_by_label("Lyrics").next();
        menu.expect("a menu").click();
    });
}

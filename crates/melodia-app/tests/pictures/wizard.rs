use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn wizard_ensemble() {
    let picture = Picture {
        name: "wizard-ensemble",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("String quartet").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn wizard_instruments() {
    let picture = Picture {
        name: "wizard-instruments",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("Orchestre symphonique").scroll_to_me();
        window.run();
        window.get_by_label("Orchestre symphonique").click();
        window.run();
        window
            .get_all_by_label("Instruments")
            .last()
            .expect("the page")
            .click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn wizard_titles() {
    let picture = Picture {
        name: "wizard-titles",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("Quatuor à cordes").click();
        window.run();
        window.get_by_label("Titres").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn wizard_music() {
    let picture = Picture {
        name: "wizard-music",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("String quartet").click();
        window.run();
        window.get_by_label("Key and time").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn new_orchestra() {
    let picture = Picture {
        name: "new-orchestra",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("Orchestre symphonique").scroll_to_me();
        window.run();
        window.get_by_label("Orchestre symphonique").click();
        window.run();
        window.get_by_label("Créer").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn new_quartet() {
    let picture = Picture {
        name: "new-quartet",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("String quartet").click();
        window.run();
        window.get_by_label("Titles").click();
        window.run();
        for (field, words) in [
            ("Title", "String Quartet"),
            ("Subtitle", "in D minor"),
            ("Composer", "A. Composer"),
            ("Arranger", "arr. B. Arranger"),
        ] {
            window
                .get_by_role_and_label(egui::Role::TextInput, field)
                .click();
            window.run();
            window.event(egui::Event::Text(words.to_owned()));
            window.run();
        }
        window.get_by_label("Create").click();
    });
}

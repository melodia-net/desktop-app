use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn export_pictures() {
    let picture = Picture {
        name: "export-pictures",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.get_by_label("File").click();
        window.run();
        window.get_by_label("Export").click();
        window.run();
        window.get_by_label_contains("Pictures").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn export_again_french() {
    let picture = Picture {
        name: "export-again-french",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        for item in ["MusicXML…", "PDF…", "Exporter à nouveau…"] {
            window.get_by_label("Fichier").click();
            window.run();
            window.get_by_label("Exporter").click();
            window.run();
            window.get_by_label(item).click();
            window.run();
        }
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn export_markdown() {
    let picture = Picture {
        name: "export-markdown",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        for item in ["File", "Export", "Markdown…"] {
            window.get_by_label(item).click();
            window.run();
        }
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn export_word_french() {
    let picture = Picture {
        name: "export-word-french",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        window.run();
        window.get_by_label("Fichier").click();
        window.run();
        window.get_by_label("Exporter").click();
        window.run();
        window.get_by_label_contains("Word").click();
        window.run();
        window.get_by_label("Les mesures sélectionnées").click();
    });
}

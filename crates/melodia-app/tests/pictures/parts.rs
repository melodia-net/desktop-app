use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, open_with_parts, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn manage_parts() {
    let picture = Picture {
        name: "manage-parts",
        ..QUARTET
    };
    take(&picture, |window| open_with_parts(window, "en"));
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn part_french() {
    let picture = Picture {
        name: "part-french",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        open_with_parts(window, "fr");
        window.get_by_label("OK").click();
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND | Modifiers::ALT, Key::Period);
        window.run();
        window.get_by_label("Violin 1").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn part_moved() {
    let picture = Picture {
        name: "part-moved",
        score: Some(moved),
        ..QUARTET
    };
    take(&picture, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND | Modifiers::ALT, Key::Period);
        window.run();
        window.get_by_label("Document").click();
    });
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn page_format_french() {
    let picture = Picture {
        name: "page-format-french",
        language: "fr",
        ..QUARTET
    };
    take(&picture, |window| {
        open_with_parts(window, "fr");
        window.get_by_label("OK").click();
        window.run();
        window.get_by_label("Document").click();
        window.run();
        window.get_by_label("Format de page…").click();
        window.run();
        window
            .get_by_label("Autres marges sur les pages de gauche")
            .click();
    });
}

/// A quartet with a part in which a few notes were moved.
fn moved() -> Vec<u8> {
    use melodia_model::{Element, Handle, Layout, Length, Offset};
    let options = melodia_formats::MusicXmlOptions::default();
    let score = crate::common::quartet(60).into_bytes();
    let score = melodia_formats::read_musicxml(&score, options).expect("a score");
    let mut document = score.document;
    let mut part = Layout::new(document.ids.next(), "All players");
    let offset = Offset {
        x: Length::ZERO,
        y: Length::from_evpu(-24),
    };
    for (_, _, entry) in document.pieces[0].entries().step_by(3).take(9) {
        let stem = Element::Stem(entry.id);
        part.adjustments.set(stem, Handle::End, offset);
        part.adjustments
            .set(Element::Beam(entry.id), Handle::Whole, offset);
    }
    document.layouts.push(part);
    melodia_formats::write_melodia(&document, "").expect("a file")
}

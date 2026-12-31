//! Saves pictures of the interface to look at, in `target/pictures`:
//!
//! ```sh
//! cargo test -p melodia-app --test pictures -- --ignored
//! ```

mod common;

use egui::{Key, Modifiers, Theme, Vec2};
use egui_kittest::{Harness, kittest::Queryable};

/// Printers to show in the dialog.
struct Office;

impl melodia_app::Printers for Office {
    fn list(&self) -> Vec<String> {
        vec!["Office printer".to_owned()]
    }

    fn set_up(&self, _printer: &str, _page: (melodia_model::Length, melodia_model::Length)) {}

    fn print(&self, _: &str, _jobs: Vec<melodia_app::PrintJob>, _inbox: melodia_app::Inbox) {}
}

/// A program that ended while someone wrote the quartet.
struct Crashed;

impl melodia_app::Backups for Crashed {
    fn find(&self, inbox: melodia_app::Inbox) {
        let score = common::quartet(60).into_bytes();
        let options = melodia_formats::MusicXmlOptions::default();
        let score = melodia_formats::read_musicxml(&score, options).expect("a score");
        let score = melodia_formats::write_melodia(&score.document, "").expect("a file");
        assert!(inbox.recover("", &score));
    }

    fn keep(&self, _backup: melodia_app::Backup, _inbox: melodia_app::Inbox) {}

    fn discard(&self) {}
}

type Window = Harness<'static, Option<melodia_app::App>>;

struct Picture {
    name: &'static str,
    language: &'static str,
    size: Vec2,
    pixels_per_point: f32,
    theme: Theme,
    /// Shows the interface proof instead of a real score.
    proof: bool,
}

/// A quartet with a part in which a few notes were moved.
fn moved() -> Vec<u8> {
    use melodia_model::{Element, Handle, Layout, Length, Offset};
    let options = melodia_formats::MusicXmlOptions::default();
    let score = common::quartet(60).into_bytes();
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

fn take(picture: &Picture, prepare: impl FnOnce(&mut Window)) {
    let builder = Harness::builder()
        .with_size(picture.size)
        .with_pixels_per_point(picture.pixels_per_point)
        .with_theme(picture.theme);
    let disk = common::Disk::default();
    let file = ("Quartet.musicxml".into(), common::quartet(60).into_bytes());
    disk.0.borrow_mut().push(file);
    if picture.name == "part-moved" {
        let file = ("Quartet.melodia".into(), moved());
        disk.0.borrow_mut().push(file);
    }
    let setup = melodia_app::Setup {
        files: Box::new(disk),
        printers: Some(Box::new(Office)),
        backups: (picture.name == "recover").then(|| Box::new(Crashed) as _),
        sounds: Some(include_bytes!(
            "../../melodia-audio/sounds/MuseScore_General_Lite.sf3"
        )),
        saved: Some(format!(r#"{{"theme":"{:?}"}}"#, picture.theme)),
        ..common::setup(picture.language, picture.proof)
    };
    let mut window = common::open(builder, setup);
    prepare(&mut window);
    window.run();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures");
    std::fs::create_dir_all(folder).expect("a folder for the pictures");
    let image = window.render().expect("a graphics driver");
    image
        .save(format!("{folder}/{}.png", picture.name))
        .expect("space for the picture");
}

/// Chooses a tool, clicks on the first system, and types letter by letter.
fn type_at(window: &mut Window, tool: &str, at: egui::Pos2, words: &str) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::O);
    window.run();
    window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    window.run();
    window.get_by_label(tool).click();
    window.run();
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
    for letter in words.chars() {
        window.event(egui::Event::Text(letter.to_string()));
        window.run();
    }
}

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn pictures() {
    let laptop = Picture {
        name: "palettes",
        language: "en",
        size: Vec2::new(1280.0, 720.0),
        pixels_per_point: 1.5,
        theme: Theme::Light,
        proof: true,
    };
    take(&laptop, |window| {
        window.get_by_label("Speedy Entry").click();
    });
    let quartet = Picture {
        name: "quartet",
        proof: false,
        ..laptop
    };
    take(&quartet, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::CloseBracket);
    });
    let writing = Picture {
        name: "writing",
        ..quartet
    };
    take(&writing, |window| {
        window.get_by_label("Simple Entry").click();
        window.run();
        for key in [
            Key::C,
            Key::Num3,
            Key::Num3,
            Key::E,
            Key::Equals,
            Key::ArrowUp,
            Key::ArrowUp,
            Key::ArrowUp,
        ] {
            window.key_press(key);
            window.run();
        }
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
        window.run();
        window.hover_at(egui::pos2(430.0, 200.0));
    });
    let selected = Picture {
        name: "selected",
        ..quartet
    };
    take(&selected, |window| {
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
    let speedy = Picture {
        name: "speedy-french",
        language: "fr",
        ..quartet
    };
    take(&speedy, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
        window.run();
        window.get_by_label("Saisie rapide").click();
        window.run();
        for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowUp] {
            window.key_press(key);
            window.run();
        }
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num3);
    });
    let words = Picture {
        name: "lyrics",
        ..quartet
    };
    take(&words, |window| {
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
    let window = Picture {
        name: "lyrics-window",
        ..quartet
    };
    take(&window, |window| {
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
    let chords = Picture {
        name: "chords",
        ..quartet
    };
    take(&chords, |window| {
        type_at(
            window,
            "Chord",
            egui::pos2(430.0, 380.0),
            "Bbmaj7 Gm7 C7/E F:0",
        );
    });
    let signature = Picture {
        name: "clef-dialog",
        language: "en",
        ..quartet
    };
    take(&signature, |window| {
        open_dialog(window, "Clef");
    });
    let signature = Picture {
        name: "key-dialog-french",
        language: "fr",
        ..quartet
    };
    take(&signature, |window| {
        open_dialog(window, "Armure");
    });
    let marks = Picture {
        name: "articulation-dialog",
        language: "en",
        ..quartet
    };
    take(&marks, |window| {
        open_assignment(window, "Articulation", Key::Z);
    });
    let marks = Picture {
        name: "expression-dialog-french",
        language: "fr",
        theme: Theme::Dark,
        ..quartet
    };
    take(&marks, |window| {
        open_assignment(window, "Expression", Key::W);
        window.get_by_label("Indications de tempo").click();
        window.run();
        window.get_by_label("Allegro vivace").click();
    });
    let marks = Picture {
        name: "expression-handles",
        language: "en",
        ..quartet
    };
    take(&marks, |window| {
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
    let shapes = Picture {
        name: "smart-shapes",
        language: "en",
        ..quartet
    };
    take(&shapes, |window| {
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
    let signature = Picture {
        name: "time-dialog-dark",
        language: "en",
        theme: Theme::Dark,
        ..quartet
    };
    take(&signature, |window| {
        open_dialog(window, "Time Signature");
    });
    let unsaved = Picture {
        name: "unsaved-french",
        language: "fr",
        ..quartet
    };
    take(&unsaved, |window| {
        window.get_by_label("Noire").click();
        window.run();
        window.key_press(Key::A);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
    });
    let recover = Picture {
        name: "recover",
        ..quartet
    };
    take(&recover, |_| {});
    let wizard = Picture {
        name: "wizard-ensemble",
        language: "en",
        ..quartet
    };
    take(&wizard, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("String quartet").click();
    });
    let wizard = Picture {
        name: "wizard-instruments",
        language: "fr",
        ..quartet
    };
    take(&wizard, |window| {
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
    let wizard = Picture {
        name: "wizard-titles",
        language: "fr",
        ..quartet
    };
    take(&wizard, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("Quatuor à cordes").click();
        window.run();
        window.get_by_label("Titres").click();
    });
    let wizard = Picture {
        name: "wizard-music",
        language: "en",
        ..quartet
    };
    take(&wizard, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("String quartet").click();
        window.run();
        window.get_by_label("Key and time").click();
    });
    let wizard = Picture {
        name: "new-orchestra",
        language: "fr",
        ..quartet
    };
    take(&wizard, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
        window.get_by_label("Orchestre symphonique").scroll_to_me();
        window.run();
        window.get_by_label("Orchestre symphonique").click();
        window.run();
        window.get_by_label("Créer").click();
    });
    let wizard = Picture {
        name: "new-quartet",
        language: "en",
        ..quartet
    };
    take(&wizard, |window| {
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
    let manager = Picture {
        name: "score-manager",
        language: "en",
        ..quartet
    };
    take(&manager, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::K);
        window.run();
        window.get_by_label("Viola").click();
    });
    let manager = Picture {
        name: "score-manager-french",
        language: "fr",
        theme: Theme::Dark,
        ..quartet
    };
    take(&manager, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::K);
        window.run();
        window.get_by_label("Ajouter un instrument").click();
        window.run();
        window.get_by_label_contains("Bois").click();
        window.run();
        window.get_by_label_contains("Saxophone alto").click();
        window.run();
        window.get_by_label("Ajouter un instrument").click();
        window.run();
        window.get_by_label_contains("Bois").click();
    });
    for (name, language, title, tool) in [
        ("shortcuts", "en", "Keyboard Shortcuts…", "Simple Entry"),
        (
            "shortcuts-french",
            "fr",
            "Raccourcis clavier…",
            "Saisie simple",
        ),
    ] {
        let shortcuts = Picture {
            name,
            language,
            ..quartet
        };
        take(&shortcuts, |window| {
            window.get_by_label(tool).click();
            window.run();
            let menu = if language == "fr" { "Édition" } else { "Edit" };
            window.get_by_label(menu).click();
            window.run();
            window.get_by_label(title).click();
        });
    }
    let palettes = Picture {
        name: "palettes-and-menu",
        ..quartet
    };
    take(&palettes, |window| {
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
    let strip = Picture {
        name: "quartet-scroll-view",
        theme: Theme::Dark,
        ..quartet
    };
    take(&strip, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::E);
    });
    let export = Picture {
        name: "export-pictures",
        ..quartet
    };
    take(&export, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.get_by_label("File").click();
        window.run();
        window.get_by_label("Export").click();
        window.run();
        window.get_by_label_contains("Pictures").click();
    });
    let again = Picture {
        name: "export-again-french",
        language: "fr",
        ..quartet
    };
    take(&again, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        for item in ["MusicXML", "PDF", "nouveau"] {
            window.get_by_label("Fichier").click();
            window.run();
            window.get_by_label("Exporter").click();
            window.run();
            window.get_by_label_contains(item).click();
            window.run();
        }
    });
    let markdown = Picture {
        name: "export-markdown",
        ..quartet
    };
    take(&markdown, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        for item in ["File", "Export", "Markdown…"] {
            window.get_by_label(item).click();
            window.run();
        }
    });
    let word = Picture {
        name: "export-word-french",
        language: "fr",
        ..quartet
    };
    take(&word, |window| {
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
    let print = Picture {
        name: "print",
        language: "fr",
        ..quartet
    };
    take(&print, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::P);
    });
    let with_parts = |window: &mut Window, language: &str| {
        let (document, manage, generate) = if language == "fr" {
            ("Document", "Gérer les parties…", "Générer les parties")
        } else {
            ("Document", "Manage Parts…", "Generate Parts")
        };
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.get_by_label(document).click();
        window.run();
        window.get_by_label(manage).click();
        window.run();
        window.get_by_label(generate).click();
        window.run();
    };
    let manage = Picture {
        name: "manage-parts",
        ..quartet
    };
    take(&manage, |window| with_parts(window, "en"));
    let part = Picture {
        name: "part-french",
        language: "fr",
        ..quartet
    };
    take(&part, |window| {
        with_parts(window, "fr");
        window.get_by_label("OK").click();
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND | Modifiers::ALT, Key::Period);
        window.run();
        window.get_by_label("Violin 1").click();
    });
    let moved = Picture {
        name: "part-moved",
        ..quartet
    };
    take(&moved, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND | Modifiers::ALT, Key::Period);
        window.run();
        window.get_by_label("Document").click();
    });
    let print_parts = Picture {
        name: "print-parts",
        ..quartet
    };
    take(&print_parts, |window| {
        with_parts(window, "en");
        window.get_by_label("OK").click();
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::P);
        window.run();
        window.get_by_label("Score and parts").click();
    });
    let booklet = Picture {
        name: "print-booklet",
        ..quartet
    };
    take(&booklet, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::P);
        window.run();
        let sheets =
            window.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Pages on the paper");
        sheets.click();
        window.run();
        window
            .get_by_label("Booklet, on the same paper (smaller)")
            .click();
    });
    let format = Picture {
        name: "page-format-french",
        language: "fr",
        ..quartet
    };
    take(&format, |window| {
        with_parts(window, "fr");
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
    let utilities = Picture {
        name: "utilities",
        ..quartet
    };
    take(&utilities, |window| {
        window.get_by_label("Utilities").click();
    });
    let placing = Picture {
        name: "page-layout",
        ..quartet
    };
    take(&placing, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.get_by_label("Page Layout").click();
        window.run();
        window.key_press(Key::ArrowDown);
        window.run();
    });
    let info = Picture {
        name: "file-info",
        ..quartet
    };
    take(&info, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::O);
        window.run();
        window.get_by_label("File").click();
        window.run();
        window.get_by_label_contains("File Info").click();
    });
    let dark = Picture {
        name: "palettes-dark",
        theme: Theme::Dark,
        ..laptop
    };
    take(&dark, |window| {
        window.get_by_label("Move Main Tools").click();
        window.run();
        window.get_by_label("Dock at the top").click();
        window.run();
        window.get_by_label("Move Simple Entry palette").click();
        window.run();
        window.get_by_label("Float over the score").click();
    });
    let options = |window: &mut Window| {
        window.key_press_modifiers(Modifiers::COMMAND | Modifiers::ALT, Key::A);
    };
    let dialog = Picture {
        name: "options",
        ..laptop
    };
    take(&dialog, options);
    let french = Picture {
        name: "options-french-small",
        language: "fr",
        size: Vec2::new(853.0, 480.0),
        theme: Theme::Dark,
        ..laptop
    };
    take(&french, |window| {
        options(window);
        window.run();
        window.get_by_label("Espacement musical").click();
    });
    let score = Picture {
        name: "preferences",
        ..laptop
    };
    take(&score, |window| {
        window.get_by_label("Edit").click();
        window.run();
        window.get_by_label_contains("Preferences").click();
    });
    let small = Picture {
        name: "menu-small",
        size: Vec2::new(1092.0, 480.0),
        ..laptop
    };
    take(&small, |window| {
        window.get_by_label("View").click();
    });
    let facing = Picture {
        name: "facing",
        ..laptop
    };
    take(&facing, |window| {
        window.get_by_label("View").click();
        window.run();
        window.get_by_label("Facing pages").click();
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::PageDown);
        window.run();
        window.get_by_label("View").click();
    });
    let long = Picture {
        name: "scroll-view",
        ..laptop
    };
    take(&long, |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::E);
    });
}

/// Opens the dialog of a tool for the first measure.
/// Opens the dialog that puts something on a key of a tool.
fn open_assignment(window: &mut Window, tool: &str, key: Key) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::O);
    window.run();
    window.get_by_label(tool).click();
    window.run();
    window.key_press_modifiers(Modifiers::SHIFT, key);
    window.run();
}

fn open_dialog(window: &mut Window, tool: &str) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::O);
    window.run();
    window.get_by_label(tool).click();
    window.run();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.key_press(Key::Enter);
    window.run();
}

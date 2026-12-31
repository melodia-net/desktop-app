//! Saves pictures of the interface to look at, in `target/pictures`:
//!
//! ```sh
//! cargo test -p melodia-app --test pictures -- --ignored
//! ```
//!
//! Each feature has a file with its own pictures here.

#[path = "../common/mod.rs"]
mod common;

mod chords;
mod entry;
mod export;
mod files;
mod lyrics;
mod marks;
mod options;
mod palettes;
mod parts;
mod placing;
mod print;
mod score_manager;
mod selecting;
mod shortcuts;
mod signatures;
mod smart_shapes;
mod view;
mod wizard;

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

type Window = Harness<'static, Option<melodia_app::App>>;

struct Picture {
    name: &'static str,
    language: &'static str,
    size: Vec2,
    pixels_per_point: f32,
    theme: Theme,
    /// Shows the interface proof instead of a real score.
    proof: bool,
    /// A `.melodia` file to open instead of the quartet.
    score: Option<fn() -> Vec<u8>>,
    /// What an earlier run of the program left behind.
    backups: Option<fn() -> Box<dyn melodia_app::Backups>>,
}

/// The interface proof on a small laptop.
const LAPTOP: Picture = Picture {
    name: "palettes",
    language: "en",
    size: Vec2::new(1280.0, 720.0),
    pixels_per_point: 1.5,
    theme: Theme::Light,
    proof: true,
    score: None,
    backups: None,
};

/// The program with a string quartet to open.
const QUARTET: Picture = Picture {
    name: "quartet",
    proof: false,
    ..LAPTOP
};

fn take(picture: &Picture, prepare: impl FnOnce(&mut Window)) {
    let builder = Harness::builder()
        .with_size(picture.size)
        .with_pixels_per_point(picture.pixels_per_point)
        .with_theme(picture.theme);
    let disk = common::Disk::default();
    let file = ("Quartet.musicxml".into(), common::quartet(60).into_bytes());
    disk.0.borrow_mut().push(file);
    if let Some(score) = picture.score {
        let file = ("Quartet.melodia".into(), score());
        disk.0.borrow_mut().push(file);
    }
    let setup = melodia_app::Setup {
        files: Box::new(disk),
        printers: Some(Box::new(Office)),
        backups: picture.backups.map(|backups| backups()),
        sounds: Some(include_bytes!(
            "../../../melodia-audio/sounds/MuseScore_General_Lite.sf3"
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

/// Opens the quartet and generates a part for each player.
fn open_with_parts(window: &mut Window, language: &str) {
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
}

//! Saves pictures of the interface to look at, in `target/pictures`:
//!
//! ```sh
//! cargo test -p melodia-app --test pictures -- --ignored
//! ```

mod common;

use egui::{Key, Modifiers, Theme, Vec2};
use egui_kittest::{Harness, kittest::Queryable};

type Window = Harness<'static, Option<melodia_app::App>>;

struct Picture {
    name: &'static str,
    language: &'static str,
    size: Vec2,
    pixels_per_point: f32,
    theme: Theme,
}

fn take(picture: &Picture, prepare: impl FnOnce(&mut Window)) {
    let builder = Harness::builder()
        .with_size(picture.size)
        .with_pixels_per_point(picture.pixels_per_point)
        .with_theme(picture.theme);
    let setup = melodia_app::Setup {
        saved: Some(format!(r#"{{"theme":"{:?}"}}"#, picture.theme)),
        ..common::setup(picture.language, true)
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

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn pictures() {
    let laptop = Picture {
        name: "palettes",
        language: "en",
        size: Vec2::new(1280.0, 720.0),
        pixels_per_point: 1.5,
        theme: Theme::Light,
    };
    take(&laptop, |window| {
        window.get_by_label("Speedy Entry").click();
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

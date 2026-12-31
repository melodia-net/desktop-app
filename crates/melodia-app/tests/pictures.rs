//! Saves pictures of the interface to look at, in `target/pictures`:
//!
//! ```sh
//! cargo test -p melodia-app --test pictures -- --ignored
//! ```

use egui::{Key, Modifiers, Theme, Vec2};
use egui_kittest::{Harness, kittest::Queryable};

struct Picture {
    name: &'static str,
    language: &'static str,
    size: Vec2,
    pixels_per_point: f32,
    theme: Theme,
}

fn take(picture: &Picture, prepare: impl FnOnce(&mut Harness<'_>)) {
    let language = picture.language.to_owned();
    let mut app = None;
    let mut window = Harness::builder()
        .with_size(picture.size)
        .with_pixels_per_point(picture.pixels_per_point)
        .with_theme(picture.theme)
        .build_ui(move |ui| {
            app.get_or_insert_with(|| {
                melodia_app::App::interface_proof(ui.ctx(), std::slice::from_ref(&language))
            })
            .ui(ui);
        });
    window.run();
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
    let options = |window: &mut Harness<'_>| {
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
}

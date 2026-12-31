//! Drives the window by the names a screen reader would hear.

use egui::{Key, Modifiers};
use egui_kittest::{Harness, kittest::Queryable};

fn open(language: &str) -> Harness<'static> {
    let language = language.to_owned();
    let mut app = None;
    Harness::builder()
        .with_size([1200.0, 800.0])
        .build_ui(move |ui| {
            app.get_or_insert_with(|| {
                melodia_app::App::new(ui.ctx(), std::slice::from_ref(&language))
            })
            .ui(ui);
        })
}

fn page_height(window: &Harness<'_>) -> f32 {
    window.get_by_label("Page 1 of 1").rect().height()
}

#[test]
fn opens_with_the_whole_page_visible() {
    let window = open("en");
    let page = window.get_by_label("Page 1 of 1").rect();
    assert!(page.height() > 700.0, "{page:?}");
    assert!(page.max.y <= 800.0, "{page:?}");
}

#[test]
fn zooms_from_the_keyboard_and_the_menu() {
    let mut window = open("en");
    let fitted = page_height(&window);

    window.key_press_modifiers(Modifiers::COMMAND, Key::Equals);
    window.run();
    let zoomed = page_height(&window);
    assert!(zoomed > fitted, "{zoomed} > {fitted}");

    window.get_by_label("View").click();
    window.run();
    window.get_by_label_contains("Fit in window").click();
    window.run();
    assert!((page_height(&window) - fitted).abs() < 0.5);
}

#[test]
fn about_opens_and_closes() {
    let mut window = open("en");
    window.get_by_label("Help").click();
    window.run();
    window
        .get_by_label(&format!("About {}", melodia_app::NAME))
        .click();
    window.run();
    window.get_by_label("Close").click();
    window.run();
    assert!(window.query_by_label("Close").is_none());
}

#[test]
fn speaks_french() {
    let window = open("fr-BE");
    window.get_by_label("Affichage");
    window.get_by_label("Page 1 sur 1");
}

//! Tries the interface proof the way a person at the keyboard, with a mouse or
//! with a screen reader would.

mod common;

use egui::{Event, Key, Modifiers, Pos2, Role};
use egui_kittest::{
    Harness, Node,
    kittest::{NodeT as _, Queryable},
};

const CTRL_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

type Window = Harness<'static, Option<melodia_app::App>>;

fn open(language: &str) -> Window {
    common::open(
        Harness::builder().with_size([1280.0, 720.0]),
        common::setup(language, true),
    )
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run();
}

/// A button, not the status bar's text with the same words.
fn button<'a>(window: &'a Window, name: &'a str) -> Node<'a> {
    window.get_by_role_and_label(Role::Button, name)
}

fn is_on(window: &Window, name: &str) -> bool {
    let toggled = button(window, name).accesskit_node().toggled();
    toggled == Some(egui::accesskit::Toggled::True)
}

fn focused(window: &Window) -> Option<String> {
    let node = window.query_by(|node| node.is_focused())?;
    node.accesskit_node().label()
}

#[test]
fn arrow_keys_walk_through_a_palette() {
    let mut window = open("en");
    assert!(is_on(&window, "Selection"));
    button(&window, "Selection").focus();
    window.run();

    // Two columns: Staff is beside Selection, Time Signature below Staff.
    press(&mut window, Modifiers::NONE, Key::ArrowRight);
    assert_eq!(focused(&window).as_deref(), Some("Staff"));
    press(&mut window, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(focused(&window).as_deref(), Some("Time Signature"));
    press(&mut window, Modifiers::NONE, Key::Space);
    assert!(is_on(&window, "Time Signature"));
    assert!(!is_on(&window, "Selection"));

    // One Tab leaves the whole palette.
    press(&mut window, Modifiers::NONE, Key::Tab);
    assert_eq!(
        focused(&window).as_deref(),
        Some("Move Simple Entry palette")
    );
}

#[test]
fn a_palette_can_be_dragged_to_another_side() {
    let mut window = open("en");
    let grip = window.get_by_label("Move Main Tools").rect().center();
    window.drag_at(grip);
    window.run();
    window.hover_at(Pos2::new(600.0, 300.0));
    window.run();
    let floating = button(&window, "Selection").rect().center();
    assert!((floating.x - 600.0).abs() < 150.0, "{floating:?}");
    window.hover_at(Pos2::new(600.0, 20.0));
    window.run();
    window.drop_at(Pos2::new(600.0, 20.0));
    window.run();

    let first = button(&window, "Selection").rect();
    let last = window.get_by_label("Zoom").rect();
    assert!((first.top() - last.top()).abs() < 0.5, "not in one row");
}

#[test]
fn a_palette_can_be_moved_from_the_keyboard() {
    let mut window = open("en");
    window.get_by_label("Move Main Tools").focus();
    window.run();
    press(&mut window, Modifiers::NONE, Key::Enter);
    window.get_by_label("Dock at the right").click();
    window.run();
    assert!(button(&window, "Selection").rect().left() > 1000.0);
}

#[test]
fn a_dialog_reads_lengths_in_any_unit() {
    let mut window = open("fr");
    press(&mut window, CTRL_ALT, Key::A);
    let thickness = |window: &Window| window.get_by_label("Épaisseur").value();
    assert_eq!(thickness(&window).as_deref(), Some("12"));

    window.get_by_label("Épaisseur").focus();
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::A);
    window.event(Event::Text("2,54 cm".to_owned()));
    window.run();
    // Leaving the field writes the length in the dialog's unit.
    press(&mut window, Modifiers::NONE, Key::Tab);
    assert_eq!(thickness(&window).as_deref(), Some("288"));

    window.get_by_label("Annuler").click();
    window.run();
    press(&mut window, CTRL_ALT, Key::A);
    assert_eq!(thickness(&window).as_deref(), Some("12"), "Cancel keeps");

    window.get_by_label("Épaisseur").focus();
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::A);
    window.event(Event::Text("15".to_owned()));
    window.run();
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert!(window.query_by_label("Annuler").is_none(), "Enter means OK");
    press(&mut window, CTRL_ALT, Key::A);
    assert_eq!(thickness(&window).as_deref(), Some("15"), "OK keeps");
}

#[test]
fn a_dialog_keeps_the_keyboard_and_closes_with_escape() {
    let mut window = open("en");
    press(&mut window, CTRL_ALT, Key::A);
    for _ in 0..60 {
        press(&mut window, Modifiers::NONE, Key::Tab);
        let name = focused(&window);
        assert_ne!(name.as_deref(), Some("Selection"));
        assert_ne!(name.as_deref(), Some("File"));
    }
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert!(window.query_by_label("Cancel").is_none());
}

#[test]
fn accented_letters_reach_a_text_field() {
    let mut window = open("fr");
    press(&mut window, CTRL_ALT, Key::A);
    window.get_by_label("Polices").click();
    window.run();
    let name = "Paroles\u{a0}: police";
    window.get_by_label(name).focus();
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::A);
    for letters in ["É", "l", "é", "g", "i", "e", " ", "ç", "ù", "œ"] {
        window.event(Event::Text(letters.to_owned()));
    }
    window.run();
    assert_eq!(
        window.get_by_label(name).value().as_deref(),
        Some("Élégie çùœ")
    );
}

#[test]
fn moves_through_a_hundred_pages() {
    let mut window = open("en");
    window.get_by_label("1 of 100");
    press(&mut window, Modifiers::COMMAND, Key::PageDown);
    press(&mut window, Modifiers::COMMAND, Key::PageDown);
    window.get_by_label("3 of 100");
    press(&mut window, Modifiers::COMMAND, Key::PageUp);
    window.get_by_label("2 of 100");

    // Zooming keeps the place.
    press(&mut window, Modifiers::COMMAND, Key::Num1);
    window.get_by_label("2 of 100");
    window.get_by_label("100%");
    press(&mut window, Modifiers::COMMAND, Key::End);
    window.get_by_label("100 of 100");
    press(&mut window, Modifiers::COMMAND, Key::CloseBracket);
    window.get_by_label("100 of 100");
    press(&mut window, Modifiers::COMMAND, Key::Home);
    window.get_by_label("1 of 100");
}

#[test]
fn next_page_skips_none_when_several_are_visible() {
    let mut window = open("en");
    for _ in 0..5 {
        press(&mut window, Modifiers::COMMAND, Key::Minus);
    }
    press(&mut window, Modifiers::COMMAND, Key::Home);
    for page in 2..8 {
        press(&mut window, Modifiers::COMMAND, Key::PageDown);
        window.get_by_label(&format!("{page} of 100"));
    }
}

#[test]
fn every_control_has_a_name() {
    // The harness checks this after every run, so visit all there is to see.
    for (language, pages) in [
        ("en", ["Beams", "Fonts", "Music Spacing"]),
        ("fr", ["Ligatures", "Polices", "Espacement musical"]),
    ] {
        let mut window = open(language);
        press(&mut window, CTRL_ALT, Key::A);
        for page in pages {
            window.get_by_label(page).click();
            window.run();
        }
    }
}

#[test]
fn switches_between_pages_and_one_long_system() {
    let mut window = open("en");
    press(&mut window, Modifiers::COMMAND, Key::PageDown);
    // AltGr+E types € on many keyboards, and Windows calls that Ctrl+Alt+E.
    press(&mut window, CTRL_ALT, Key::E);
    window.get_by_label("2 of 100");
    press(&mut window, Modifiers::COMMAND, Key::E);
    assert!(window.query_by_label("2 of 100").is_none());
    press(&mut window, Modifiers::COMMAND, Key::End);
    press(&mut window, Modifiers::COMMAND, Key::E);
    window.get_by_label("2 of 100");
}

#[test]
fn goes_to_a_page_and_shows_pages_side_by_side() {
    let mut window = open("en");
    window.get_by_label("1 of 100").click();
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::A);
    window.event(Event::Text("40".to_owned()));
    window.run();
    press(&mut window, Modifiers::NONE, Key::Enter);
    window.get_by_label("40 of 100");

    window.get_by_label("View").click();
    window.run();
    window.get_by_label("Facing pages").click();
    window.run();
    let page = |window: &Window, number| {
        let name = format!("Page {number} of 100");
        window.get_by_label(&name).rect()
    };
    press(&mut window, Modifiers::COMMAND, Key::OpenBracket);
    let (left, right) = (page(&window, 40), page(&window, 41));
    assert!((left.top() - right.top()).abs() < 0.5, "{left:?} {right:?}");
    assert!(left.right() <= right.left());
}

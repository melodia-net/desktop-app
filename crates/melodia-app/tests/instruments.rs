//! Works with the ScoreManager.

use egui::{Key, Modifiers, Role, Vec2};
use egui_kittest::{Harness, kittest::Queryable};
use melodia_app::App;
use melodia_model::{Clef, Document, Interval, Sound};

mod common;
use common::{Disk, setup};

type Window = Harness<'static, Option<App>>;

fn open(language: &str) -> (Window, Disk) {
    let disk = Disk::default();
    let quartet = common::quartet(4).into_bytes();
    disk.0
        .borrow_mut()
        .push(("quartet.musicxml".to_owned(), quartet));
    let mut setup = setup(language, false);
    setup.files = Box::new(disk.clone());
    let builder = Harness::builder().with_size(Vec2::new(1366.0, 768.0));
    let mut window = common::open(builder, setup);
    press(&mut window, Modifiers::COMMAND, Key::O);
    press(&mut window, Modifiers::COMMAND, Key::K);
    (window, disk)
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run();
}

fn click(window: &mut Window, name: &str) {
    window.get_by_label(name).click();
    window.run();
}

fn choose(window: &mut Window, list: &str, name: &str) {
    window.get_by_role_and_label(Role::ComboBox, list).click();
    window.run();
    window.get_by_label(name).scroll_to_me();
    window.run();
    click(window, name);
}

fn retype(window: &mut Window, field: &str, words: &str) {
    window.get_by_role_and_label(Role::TextInput, field).click();
    window.run();
    press(window, Modifiers::COMMAND, Key::A);
    window.event(egui::Event::Text(words.to_owned()));
    window.run();
}

fn document(window: &mut Window, disk: &Disk) -> Document {
    press(window, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    let (_, contents) = disk.0.borrow_mut().pop().expect("a file");
    melodia_formats::read_melodia(&contents).expect("a score")
}

fn names(window: &mut Window, disk: &Disk) -> Vec<String> {
    let document = document(window, disk);
    let instruments = document.pieces[0].instruments.iter();
    instruments.map(|one| one.name.to_plain()).collect()
}

#[test]
fn instruments_come_go_and_move() {
    let (mut window, disk) = open("en");
    let add = |window: &mut Window, family: &str, name: &str| {
        click(window, "Add instrument");
        window.get_by_label_contains(family).click();
        window.run();
        // The menu comes after the list of those that are there.
        let button = window.get_all_by_label(name).last();
        button.expect("the instrument").click();
        window.run();
    };
    add(&mut window, "Woodwinds", "Flute");
    add(&mut window, "Strings", "Viola");
    assert_eq!(
        names(&mut window, &disk),
        [
            "Flute", "Violin 1", "Violin 2", "Viola 1", "Viola 2", "Cello"
        ]
    );
    // The new viola is selected.
    click(&mut window, "Move down");
    assert_eq!(names(&mut window, &disk)[4..], ["Cello", "Viola 2"]);
    click(&mut window, "Remove");
    assert_eq!(names(&mut window, &disk).len(), 5);
    for _ in 0..4 {
        press(&mut window, Modifiers::COMMAND, Key::Z);
    }
    assert_eq!(
        names(&mut window, &disk),
        ["Violin 1", "Violin 2", "Viola", "Cello"]
    );
}

#[test]
fn an_instrument_gets_other_settings() {
    let (mut window, disk) = open("en");
    retype(&mut window, "Full name", "Trumpet");
    press(&mut window, Modifiers::NONE, Key::Tab);
    retype(&mut window, "Short name", "Tpt.");
    // Another line keeps what was typed.
    click(&mut window, "Cello");
    click(&mut window, "Trumpet");
    choose(&mut window, "Sound", "Muted trumpet");
    choose(
        &mut window,
        "Transposition",
        "In B♭: written a major second higher",
    );
    choose(&mut window, "Clef", "Alto clef");

    let document = document(&mut window, &disk);
    let trumpet = &document.pieces[0].instruments[0];
    assert_eq!(trumpet.name.to_plain(), "Trumpet");
    assert_eq!(trumpet.short_name.to_plain(), "Tpt.");
    assert_eq!(trumpet.sound, Sound::Program(59));
    let whole_tone = Interval {
        steps: 1,
        semitones: 2,
    };
    assert_eq!(trumpet.transposition, whole_tone);
    assert_eq!(document.pieces[0].staves[0].clef, Clef::ALTO);

    // Closing keeps what was typed too.
    retype(&mut window, "Full name", "Cornet");
    press(&mut window, Modifiers::COMMAND, Key::K);
    assert!(window.query_by_label("Full name").is_none());
    assert_eq!(names(&mut window, &disk)[0], "Cornet");
}

#[test]
fn an_instrument_becomes_another_one() {
    let (mut window, disk) = open("fr");
    click(&mut window, "Violin 2");
    click(&mut window, "Changer d’instrument");
    window.get_by_label_contains("Bois").click();
    window.run();
    click(&mut window, "Cor anglais");
    let document = document(&mut window, &disk);
    let horn = &document.pieces[0].instruments[1];
    assert_eq!(horn.name.to_plain(), "Cor anglais");
    assert_eq!(horn.transposition.semitones, 7);
    // The range of a cor anglais: E3 is mi 2 in France.
    window.get_by_label("de Mi 2 à La 4");
}

#[test]
fn tools_survive_the_staff_they_were_on() {
    let (mut window, disk) = open("en");
    // A selection of everything, a caret, and an editing frame.
    for tool in ["Selection", "Simple Entry", "Speedy Entry"] {
        press(&mut window, Modifiers::COMMAND, Key::K);
        let at = first_staff(&mut window, &disk);
        click(&mut window, tool);
        window.hover_at(at);
        window.run();
        for pressed in [true, false] {
            window.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            window.run();
        }
        if tool == "Selection" {
            press(&mut window, Modifiers::COMMAND, Key::A);
        }
        press(&mut window, Modifiers::COMMAND, Key::K);
        click(&mut window, "Remove");
        press(&mut window, Modifiers::COMMAND, Key::K);
        for key in [Key::Num4, Key::A, Key::ArrowUp, Key::ArrowRight] {
            press(&mut window, Modifiers::NONE, key);
        }
        press(&mut window, Modifiers::COMMAND, Key::K);
    }
    assert_eq!(names(&mut window, &disk), ["Cello"]);
}

/// The middle of the first measure on the first staff.
#[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
fn first_staff(window: &mut Window, disk: &Disk) -> egui::Pos2 {
    let page = &melodia_engrave::layout(&document(window, disk))[0];
    let area = &page.measures[0];
    let staff = area.staves[0];
    let x = (area.top_left.x + area.bottom_right.x).to_inches() / 2.0;
    let y = (staff.top + staff.space * 2).to_inches();
    let paper = window.get_by_label_contains("Page 1 of").rect();
    let scale = f64::from(paper.width()) / page.width.to_inches();
    paper.min + Vec2::new((x * scale) as f32, (y * scale) as f32)
}

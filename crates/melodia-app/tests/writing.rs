//! Writes music in the window, with the keyboard and the mouse.

mod common;

use common::{Disk, setup};
use egui::{Key, Modifiers};
use egui_kittest::{Harness, kittest::Queryable as _};
use melodia_app::{App, KEYPAD, Setup};
use melodia_formats::read_melodia;
use melodia_model::{Alteration, Document, NoteValue, Pitch};

type Window = Harness<'static, Option<App>>;

fn open(language: &str) -> (Window, Disk) {
    let disk = Disk::default();
    let setup = Setup {
        files: Box::new(disk.clone()),
        ..setup(language, false)
    };
    let builder = Harness::builder().with_size([1200.0, 800.0]);
    (common::open(builder, setup), disk)
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run();
}

fn keys(window: &mut Window, keys: &[Key]) {
    for key in keys {
        press(window, Modifiers::NONE, *key);
    }
}

fn click(window: &mut Window, name: &str) {
    window.get_by_label(name).click();
    window.run();
}

/// Saves the score, and tells what the first staff holds: names and lengths,
/// with `|` between measures.
fn saved(window: &mut Window, disk: &Disk) -> String {
    press(window, Modifiers::COMMAND, Key::S);
    let files = disk.0.borrow();
    let (_, contents) = files.last().expect("a file");
    music(&read_melodia(contents).expect("a score"))
}

fn name(pitch: Pitch) -> String {
    let sign = match pitch.alteration {
        Alteration::SHARP => "#",
        Alteration::FLAT => "b",
        Alteration::NATURAL => "",
        _ => "?",
    };
    format!("{:?}{sign}{}", pitch.step, pitch.octave)
}

fn music(document: &Document) -> String {
    let piece = &document.pieces[0];
    let staff = piece.staves[0].id;
    let measures = piece.measures.iter().map(|measure| {
        let entries = measure.music.get(&staff);
        let entries = entries.map_or(&[][..], |music| &music.layers[0].first);
        let entries = entries.iter().map(|entry| {
            let notes = entry.notes.iter().map(|note| name(note.pitch));
            let notes: Vec<_> = notes.collect();
            let length = match entry.duration.value {
                NoteValue::Whole => "w",
                NoteValue::Half => "h",
                NoteValue::Quarter => "q",
                NoteValue::Eighth => "e",
                _ => "?",
            };
            let dots = ".".repeat(entry.duration.dots.into());
            let notes = if notes.is_empty() {
                "-".to_owned()
            } else {
                notes.join("+")
            };
            format!("{notes}:{length}{dots}")
        });
        entries.collect::<Vec<_>>().join(" ")
    });
    measures.collect::<Vec<_>>().join(" | ")
}

#[test]
fn a_tune_from_an_empty_score() {
    let (mut window, disk) = open("en");
    click(&mut window, "Simple Entry");
    keys(&mut window, &[Key::C, Key::D, Key::E, Key::F]);
    // A half note from the keypad.
    keys(&mut window, &[KEYPAD[6], Key::G, Key::G]);
    assert_eq!(
        saved(&mut window, &disk),
        "C5:q D5:q E5:q F5:q | G5:h G5:h | "
    );
}

/// Where a line or space of the staff is in the window, at a share of the way
/// through a measure. The bottom line is 0.
fn on_staff(
    window: &Window,
    document: &Document,
    measure: usize,
    share: f64,
    line: i32,
) -> egui::Pos2 {
    let pages = melodia_engrave::layout(document);
    let area = &pages[0].measures[measure];
    let left = area.top_left.x.to_inches();
    let right = area.bottom_right.x.to_inches();
    on_line(window, &pages[0], left + (right - left) * share, line)
}

/// Over a note in the first measure, on a line or space.
fn over_note(window: &Window, document: &Document, note: usize, line: i32) -> egui::Pos2 {
    let pages = melodia_engrave::layout(document);
    let area = &pages[0].measures[0];
    let x = area.moments[note].1 + area.staves[0].space.scale(1, 2);
    on_line(window, &pages[0], x.to_inches(), line)
}

#[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
fn on_line(window: &Window, page: &melodia_engrave::Page, x: f64, line: i32) -> egui::Pos2 {
    let staff = page.measures[0].staves[0];
    let y = staff.top + staff.space * 4 - staff.space.scale(line, 2);
    let paper = window.get_by_label("Page 1 of 1").rect();
    let scale = f64::from(paper.width()) / page.width.to_inches();
    paper.min + egui::vec2((x * scale) as f32, (y.to_inches() * scale) as f32)
}

fn click_at(window: &mut Window, at: egui::Pos2, modifiers: Modifiers) {
    window.hover_at(at);
    window.run();
    for pressed in [true, false] {
        window.event_modifiers(
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            },
            modifiers,
        );
    }
    window.run();
}

/// The score as the test knows it from the last save.
fn document(window: &mut Window, disk: &Disk) -> Document {
    saved(window, disk);
    let files = disk.0.borrow();
    read_melodia(&files.last().expect("a file").1).expect("a score")
}

#[test]
fn clicks_write_change_select_and_erase() {
    let (mut window, disk) = open("en");
    // A length from the palette also takes the tool.
    click(&mut window, "Half note");
    assert!(
        !window
            .query_all_by_label("Layer 1")
            .collect::<Vec<_>>()
            .is_empty()
    );
    let empty = document(&mut window, &disk);
    let middle = on_staff(&window, &empty, 0, 0.6, 4);
    click_at(&mut window, middle, Modifiers::NONE);
    let one = document(&mut window, &disk);
    assert_eq!(music(&one), "B4:h");

    // Another click goes after it. One above the first adds to its chord.
    let beside = on_staff(&window, &one, 0, 0.95, 5);
    click_at(&mut window, beside, Modifiers::NONE);
    let two = document(&mut window, &disk);
    assert_eq!(music(&two), "B4:h C5:h | ");

    // One right above a note adds to its chord, on it changes its length.
    let above = over_note(&window, &two, 0, 8);
    click_at(&mut window, above, Modifiers::NONE);
    assert_eq!(saved(&mut window, &disk), "B4+F5:h C5:h | ");
    click(&mut window, "Quarter note");
    let on = over_note(&window, &two, 1, 5);
    click_at(&mut window, on, Modifiers::NONE);
    let shorter = "B4+F5:h C5:q";
    assert!(saved(&mut window, &disk).starts_with(shorter));

    // Ctrl selects, so that the next letter changes that note.
    let two = document(&mut window, &disk);
    let on = over_note(&window, &two, 1, 5);
    click_at(&mut window, on, Modifiers::COMMAND);
    keys(&mut window, &[Key::D]);
    assert!(saved(&mut window, &disk).starts_with("B4+F5:h D5:q"));

    click(&mut window, "Eraser");
    let two = document(&mut window, &disk);
    let on = over_note(&window, &two, 0, 8);
    click_at(&mut window, on, Modifiers::NONE);
    assert!(saved(&mut window, &disk).starts_with("B4:h D5:q"));
    let on = over_note(&window, &two, 0, 4);
    click_at(&mut window, on, Modifiers::NONE);
    assert!(saved(&mut window, &disk).starts_with("D5:q"));
}

#[test]
fn undo_goes_all_the_way_back_and_forth() {
    let (mut window, disk) = open("en");
    click(&mut window, "Simple Entry");
    keys(&mut window, &[Key::C, Key::Num3, Key::Num5, Key::D]);
    let all = "C5+E5+B5:q D5:q";
    assert_eq!(saved(&mut window, &disk), all);
    for wanted in ["C5+E5+B5:q", "C5+E5:q", "C5:q", "", ""] {
        press(&mut window, Modifiers::COMMAND, Key::Z);
        assert_eq!(saved(&mut window, &disk), wanted);
    }
    for _ in 0..4 {
        press(&mut window, Modifiers::COMMAND, Key::Y);
    }
    assert_eq!(saved(&mut window, &disk), all);
    // The caret is back too.
    keys(&mut window, &[Key::E]);
    assert_eq!(saved(&mut window, &disk), "C5+E5+B5:q D5:q E5:q");
}

fn asks(window: &Window) -> bool {
    window
        .query_by_role_and_label(egui::Role::Dialog, "Save changes?")
        .is_some()
}

#[test]
fn asks_before_work_is_lost() {
    let (mut window, disk) = open("en");
    click(&mut window, "Simple Entry");
    keys(&mut window, &[Key::C]);
    press(&mut window, Modifiers::COMMAND, Key::N);
    assert!(asks(&window));
    // Keys belong to the question now.
    keys(&mut window, &[Key::D]);
    click(&mut window, "Cancel");
    assert!(!asks(&window));
    assert_eq!(saved(&mut window, &disk), "C5:q");

    // What is saved can go without a question.
    press(&mut window, Modifiers::COMMAND, Key::N);
    assert!(!asks(&window));
    keys(&mut window, &[Key::D]);
    press(&mut window, Modifiers::COMMAND, Key::N);
    click(&mut window, "Save");
    keys(&mut window, &[Key::E]);
    let files = disk.0.borrow();
    let all: Vec<_> = files
        .iter()
        .map(|(_, file)| music(&read_melodia(file).unwrap()))
        .collect();
    assert_eq!(all, ["D5:q"]);
}

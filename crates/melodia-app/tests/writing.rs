//! Writes music in the window, with the keyboard and the mouse.

mod common;

use std::{cell::RefCell, rc::Rc, thread::sleep, time::Duration};

use common::{Disk, setup};
use egui::{Key, Modifiers};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable as _},
};
use melodia_app::{App, KEYPAD, Setup};
use melodia_formats::read_melodia;
use melodia_midi::Keyboards;
use melodia_model::{Alteration, Document, NoteValue, Pitch};

type Window = Harness<'static, Option<App>>;

fn open(language: &str) -> (Window, Disk) {
    let disk = Disk::default();
    let setup = Setup {
        files: Box::new(disk.clone()),
        ..setup(language, false)
    };
    let builder = Harness::builder().with_size([1200.0, 800.0]);
    // Quick enough for double-clicks.
    let builder = builder.with_step_dt(0.02).with_max_steps(100);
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

fn on_line(window: &Window, page: &melodia_engrave::Page, x: f64, line: i32) -> egui::Pos2 {
    let staff = page.measures[0].staves[0];
    let y = staff.top + staff.space * 4 - staff.space.scale(line, 2);
    at_point(window, page, x, y.to_inches())
}

/// Where a point of a page is in the window, both in inches.
#[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
fn at_point(window: &Window, page: &melodia_engrave::Page, x: f64, y: f64) -> egui::Pos2 {
    let paper = window.get_by_label("Page 1 of 1").rect();
    let scale = f64::from(paper.width()) / page.width.to_inches();
    paper.min + egui::vec2((x * scale) as f32, (y * scale) as f32)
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
    click(&mut window, "Create");
    keys(&mut window, &[Key::D]);
    press(&mut window, Modifiers::COMMAND, Key::N);
    click(&mut window, "Save");
    click(&mut window, "Create");
    keys(&mut window, &[Key::E]);
    let files = disk.0.borrow();
    let all: Vec<_> = files
        .iter()
        .map(|(_, file)| music(&read_melodia(file).unwrap()))
        .collect();
    // One score with a D, and 31 measures after it.
    assert_eq!(all, [format!("D5:q{}", " | ".repeat(31))]);
}

type Keyboard = Rc<RefCell<Option<melodia_midi::Keys>>>;

fn open_with_keyboard() -> (Window, Disk, Keyboard) {
    let keyboard = Keyboard::default();
    let kept = keyboard.clone();
    let disk = Disk::default();
    let setup = Setup {
        files: Box::new(disk.clone()),
        keyboards: Some(Box::new(move |listener| {
            let (keyboards, keys) = Keyboards::by_hand(listener);
            *kept.borrow_mut() = Some(keys);
            keyboards
        })),
        ..setup("en", false)
    };
    let window = common::open(Harness::builder().with_size([1200.0, 800.0]), setup);
    (window, disk, keyboard)
}

#[test]
fn speedy_entry_writes_what_is_held() {
    let (mut window, disk, keyboard) = open_with_keyboard();
    let send = |window: &mut Window, status: u8, keys: &[u8]| {
        for key in keys {
            let mut keyboard = keyboard.borrow_mut();
            keyboard.as_mut().expect("keys").send(&[status, *key, 80]);
        }
        window.run();
    };
    click(&mut window, "Speedy Entry");
    // Without having played, a number writes at the crossbar.
    keys(&mut window, &[Key::Num5]);
    send(&mut window, 0x90, &[60, 63]);
    keys(&mut window, &[Key::Num5, Key::Num4]);
    send(&mut window, 0x80, &[60, 63]);
    keys(&mut window, &[Key::Num4]);
    // The crossbar chooses again once it moves.
    keys(&mut window, &[Key::ArrowDown, Key::Num5]);
    let all = "B4:q C4+Eb4:q C4+Eb4:e -:e A4:q | ";
    assert_eq!(saved(&mut window, &disk), all);
}

#[test]
fn a_midi_keyboard_writes_notes_and_chords() {
    let (mut window, disk, keyboard) = open_with_keyboard();
    let play = |window: &mut Window, keys: &[u8]| {
        for (status, velocity) in [(0x90, 80), (0x80, 0)] {
            for key in keys {
                let mut keyboard = keyboard.borrow_mut();
                keyboard
                    .as_mut()
                    .expect("keys")
                    .send(&[status, *key, velocity]);
            }
        }
        window.run();
        // Another key could still have joined them.
        sleep(Duration::from_millis(60));
        window.run();
    };
    // Without an entry tool the keys only sound.
    play(&mut window, &[72]);
    click(&mut window, "Simple Entry");
    play(&mut window, &[60, 64, 67]);
    // What is typed next does not change a note that was just played.
    keyboard
        .borrow_mut()
        .as_mut()
        .expect("keys")
        .send(&[0x90, 62, 80]);
    window.step();
    keys(&mut window, &[KEYPAD[6]]);
    play(&mut window, &[70]);
    // Keys belong to a question while there is one.
    press(&mut window, Modifiers::COMMAND, Key::N);
    play(&mut window, &[72]);
    click(&mut window, "Cancel");
    assert_eq!(saved(&mut window, &disk), "C4+E4+G4:q D4:q Bb4:h | ");
}

/// Drags with the main button held.
fn drag(window: &mut Window, from: egui::Pos2, to: egui::Pos2, modifiers: Modifiers) {
    window.hover_at(from);
    window.run();
    let button = |window: &mut Window, pos, pressed| {
        let event = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        };
        window.event_modifiers(event, modifiers);
        window.step();
    };
    button(window, from, true);
    for step in [0.5, 1.0] {
        window.event_modifiers(egui::Event::PointerMoved(from.lerp(to, step)), modifiers);
        window.step();
    }
    button(window, to, false);
    window.run();
}

/// A window with `C5 D5 E5 F5` and `G5 A5` in the first two measures.
fn with_a_tune() -> (Window, Disk) {
    let (mut window, disk) = open("en");
    click(&mut window, "Simple Entry");
    keys(&mut window, &[Key::C, Key::D, Key::E, Key::F]);
    keys(&mut window, &[KEYPAD[6], Key::G, Key::A]);
    keys(&mut window, &[Key::Escape, Key::Escape]);
    assert_eq!(saved(&mut window, &disk), TUNE);
    (window, disk)
}

const TUNE: &str = "C5:q D5:q E5:q F5:q | G5:h A5:h | ";

#[test]
fn measures_are_copied_pasted_and_deleted() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    let measure = |window: &Window, index| on_staff(window, &tune, index, 0.5, 4);

    let first = measure(&window, 0);
    click_at(&mut window, first, Modifiers::NONE);
    window.event(egui::Event::Copy);
    window.run();
    let second = measure(&window, 1);
    click_at(&mut window, second, Modifiers::NONE);
    window.event(egui::Event::Paste("anything".to_owned()));
    window.run();
    let twice = "C5:q D5:q E5:q F5:q | C5:q D5:q E5:q F5:q | ";
    assert_eq!(saved(&mut window, &disk), twice);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(saved(&mut window, &disk), TUNE);

    // Insert makes room. The new measure is then selected, and Delete takes it out.
    press(&mut window, Modifiers::COMMAND, Key::I);
    let inserted = "C5:q D5:q E5:q F5:q | C5:q D5:q E5:q F5:q | G5:h A5:h | ";
    assert_eq!(saved(&mut window, &disk), inserted);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert_eq!(saved(&mut window, &disk), TUNE);

    // Backspace leaves a rest.
    press(&mut window, Modifiers::NONE, Key::Backspace);
    assert_eq!(saved(&mut window, &disk), "C5:q D5:q E5:q F5:q |  | ");
}

#[test]
fn selected_measures_go_into_a_picture_and_into_word() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    let ask = |window: &mut Window, item: &str| {
        click(window, "File");
        click(window, "Export");
        window.get_by_label_contains(item).click();
        window.run();
    };
    let last = |disk: &Disk| disk.0.borrow().last().cloned().expect("a file");

    let before = disk.0.borrow().len();
    ask(&mut window, "Word");
    // Nothing is selected yet, so this does nothing.
    click(&mut window, "The selected measures");
    click(&mut window, "OK");
    let (name, whole) = last(&disk);
    assert!(name.ends_with(".docx") && !name.contains(" m"), "{name}");
    assert!(whole.starts_with(b"PK"));

    let second = on_staff(&window, &tune, 1, 0.5, 4);
    click_at(&mut window, second, Modifiers::NONE);
    ask(&mut window, "Word");
    click(&mut window, "The selected measures");
    click(&mut window, "OK");
    let (name, part) = last(&disk);
    assert!(name.ends_with(" m2.docx"), "{name}");
    assert!(part.len() < whole.len());

    ask(&mut window, "Pictures");
    click(&mut window, "The selected measures");
    let bare = |window: &mut Window| {
        click(window, "OK");
        let (name, file) = last(&disk);
        assert!(name.ends_with(" m2.png"), "{name}");
        // The width is the first number in the file.
        u32::from_be_bytes(file[16..20].try_into().expect("four bytes"))
    };
    let narrow = bare(&mut window);
    assert!(narrow < 1200, "cropped to the music: {narrow}");
    ask(&mut window, "Pictures");
    click(&mut window, "With barline at the end");
    assert!(bare(&mut window) > narrow);
    assert_eq!(disk.0.borrow().len(), before + 3);
}

#[test]
fn some_notes_are_dragged_transposed_and_carried() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    let from = over_note(&window, &tune, 1, 4);
    let to = over_note(&window, &tune, 2, 4);
    drag(&mut window, from, to, Modifiers::NONE);
    keys(&mut window, &[Key::Num9]);
    let moved = "C5:q D6:q E6:q F5:q | G5:h A5:h | ";
    assert_eq!(saved(&mut window, &disk), moved);
    press(&mut window, Modifiers::SHIFT, Key::ArrowRight);
    keys(&mut window, &[Key::Num6]);
    let moved = "C5:q C6:q D6:q E5:q | G5:h A5:h | ";
    assert_eq!(saved(&mut window, &disk), moved);

    // The selection goes along to where it is dropped.
    let now = document(&mut window, &disk);
    let from = over_note(&window, &now, 1, 4);
    let onto = over_note(&window, &now, 0, 4);
    drag(&mut window, from, onto, Modifiers::NONE);
    let carried = "C6:q D6:q E5:q E5:q | G5:h A5:h | ";
    assert_eq!(saved(&mut window, &disk), carried);

    // Shift makes it whole measures, and the menu clears them.
    let from = over_note(&window, &now, 1, 4);
    drag(&mut window, from, onto, Modifiers::SHIFT);
    click(&mut window, "Edit");
    click(&mut window, "Clear All Items Backspace");
    assert_eq!(saved(&mut window, &disk), " | G5:h A5:h | ");
}

#[test]
fn speedy_entry_writes_with_numbers() {
    let (mut window, disk) = open("en");
    click(&mut window, "Speedy Entry");
    // The crossbar starts on the middle line.
    let first = [Key::Num5, Key::ArrowUp, Key::Num5, KEYPAD[6], Key::Num7];
    keys(&mut window, &first);
    assert_eq!(saved(&mut window, &disk), "B4:q C5:q C5:h | C5:w | ");
    keys(&mut window, &[Key::ArrowLeft, Key::ArrowLeft]);
    keys(
        &mut window,
        &[Key::S, Key::ArrowUp, Key::ArrowUp, Key::Enter],
    );
    assert_eq!(
        saved(&mut window, &disk),
        "B4:q C5:q C5#+E5:h | C5:w | ".replace("C5#", "C#5")
    );
    press(&mut window, Modifiers::COMMAND, Key::Z);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    let before = "B4:q C5:q C5:h | C5:w | ";
    assert_eq!(saved(&mut window, &disk), before);

    // With Caps Lock, letters move the crossbar. The text comes after the key.
    keys(&mut window, &[Key::CloseBracket, Key::CloseBracket]);
    for (key, letter) in [(Key::F, "F"), (Key::W, "W")] {
        // Both arrive in one frame, as from a real window.
        let events = &mut window.input_mut().events;
        events.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        events.push(egui::Event::Text(letter.to_owned()));
        window.run();
        keys(&mut window, &[Key::Num6]);
    }
    let with_letters = format!("{before}F4:h D5:h | ");
    assert_eq!(saved(&mut window, &disk), with_letters);

    // 0 leaves the frame, so that numbers do nothing until it is back.
    keys(&mut window, &[Key::Num0, Key::Num5]);
    assert_eq!(saved(&mut window, &disk), with_letters);
    keys(&mut window, &[Key::Num0, Key::Num7]);
    assert_eq!(saved(&mut window, &disk), format!("{with_letters}D5:w | "));
}

#[test]
fn speedy_entry_goes_where_someone_clicks() {
    let (mut window, disk) = with_a_tune();
    click(&mut window, "Speedy Entry");
    let tune = document(&mut window, &disk);
    let on = over_note(&window, &tune, 2, 7);
    click_at(&mut window, on, Modifiers::NONE);
    keys(&mut window, &[Key::Num4]);
    let shorter = "C5:q D5:q E5:e F5:q | G5:h A5:h | ";
    assert_eq!(saved(&mut window, &disk), shorter);
    // A second click right after adds a note.
    let tune = document(&mut window, &disk);
    let on = over_note(&window, &tune, 0, 9);
    click_at(&mut window, on, Modifiers::NONE);
    click_at(&mut window, on, Modifiers::NONE);
    let chord = "C5+G5:q D5:q E5:e F5:q | G5:h A5:h | ";
    assert_eq!(saved(&mut window, &disk), chord);
    // Another tool gets a full measure.
    click(&mut window, "Selection");
    let full = "C5+G5:q D5:q E5:e F5:q -:e | G5:h A5:h | ";
    assert_eq!(saved(&mut window, &disk), full);
}

fn double_click_at(window: &mut Window, at: egui::Pos2) {
    window.hover_at(at);
    // The click before this must not count as one of the two.
    window.run_steps(20);
    window.run();
    for pressed in [true, false, true, false] {
        window.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        window.step();
    }
    window.run();
}

/// Clicks with a key held down.
fn click_holding(window: &mut Window, key: Key, at: egui::Pos2) {
    window.key_down(key);
    window.step();
    click_at(window, at, Modifiers::NONE);
    window.key_up(key);
    window.run();
}

#[test]
fn simple_entry_writes_what_other_tools_have() {
    let (mut window, disk) = open("en");
    click(&mut window, "Simple Entry");
    // An articulation, a dynamic and a key at the caret, without leaving.
    keys(&mut window, &[Key::C]);
    press(&mut window, Modifiers::ALT, Key::A);
    keys(&mut window, &[Key::S, Key::X, Key::Num4]);
    press(&mut window, Modifiers::ALT, Key::K);
    keys(&mut window, &[Key::Num2, Key::D]);
    // The keypad's asterisk, and an accent.
    keys(&mut window, &[KEYPAD[12], Key::A]);
    // Changed their mind, so A is a note.
    press(&mut window, Modifiers::ALT, Key::A);
    keys(&mut window, &[Key::Escape, Key::A]);
    let now = document(&mut window, &disk);
    assert_eq!(on_notes(&now), ["Staccato", "Accent", ""]);
    let piece = &now.pieces[0];
    assert_eq!(piece.measures[0].expressions.len(), 1);
    assert_eq!(piece.measures[0].key.unwrap().key.fifths, 2);
    // Enter opens the dialog.
    keys(&mut window, &[Key::X, Key::Enter]);
    let is_open = |window: &Window| window.query_by_label("Tempo Marks").is_some();
    assert!(is_open(&window));
    keys(&mut window, &[Key::Escape]);
    assert!(!is_open(&window));
}

#[test]
fn a_new_time_signature_bars_the_music_again() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    click(&mut window, "Time Signature");
    let first = on_staff(&window, &tune, 0, 0.5, 4);
    double_click_at(&mut window, first);
    click(&mut window, "3/4");
    press(&mut window, Modifiers::NONE, Key::Enter);
    let barred = "C5:q D5:q E5:q | F5:q G5:h | A5:h -:q";
    assert_eq!(saved(&mut window, &disk), barred);

    // The same with a key and a click, in one measure without a dialog.
    let now = document(&mut window, &disk);
    let third = on_staff(&window, &now, 2, 0.5, 4);
    click_holding(&mut window, Key::Num4, third);
    let last = document(&mut window, &disk);
    let time = last.pieces[0].measures[2].time.as_ref().unwrap();
    assert_eq!(time.length(), melodia_model::Fraction::WHOLE);

    // The hyphen writes the last one again.
    let first = on_staff(&window, &last, 0, 0.5, 4);
    click_holding(&mut window, Key::Minus, first);
    let last = document(&mut window, &disk);
    let time = last.pieces[0].measures[0].time.as_ref().unwrap();
    assert_eq!(time.length(), melodia_model::Fraction::WHOLE);
}

#[test]
fn keys_and_clefs_come_from_their_dialogs() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    click(&mut window, "Key Signature");
    let second = on_staff(&window, &tune, 1, 0.5, 4);
    double_click_at(&mut window, second);
    for _ in 0..2 {
        click(&mut window, "One sharp more, or one flat fewer");
    }
    click(&mut window, "OK");
    let raised = "C5:q D5:q E5:q F5:q | A5:h B5:h | ";
    assert_eq!(saved(&mut window, &disk), raised);

    click(&mut window, "Clef");
    let now = document(&mut window, &disk);
    let first = on_staff(&window, &now, 0, 0.5, 4);
    double_click_at(&mut window, first);
    click(&mut window, "Alto clef");
    click(&mut window, "OK");
    let now = document(&mut window, &disk);
    assert_eq!(now.pieces[0].staves[0].clef, melodia_model::Clef::ALTO);
    assert_eq!(music(&now), raised);

    // Shift assigns a clef to a key, which writes it between the notes.
    press(&mut window, Modifiers::SHIFT, Key::X);
    click(&mut window, "Tenor clef");
    click(&mut window, "OK");
    let third = over_note(&window, &now, 2, 4);
    click_holding(&mut window, Key::X, third);
    let now = document(&mut window, &disk);
    let staff = now.pieces[0].staves[0].id;
    let clefs = &now.pieces[0].measures[0].music[&staff].clefs;
    let half = melodia_model::Fraction::new(1, 2);
    assert_eq!(clefs[0].at, half);
    assert_eq!(clefs[0].clef, melodia_model::Clef::TENOR);
}

fn file(disk: &Disk, name: &str) -> Vec<u8> {
    let files = disk.0.borrow();
    let found = files.iter().find(|(other, _)| other == name);
    found.expect("the file").1.clone()
}

fn export(window: &mut Window, item: &str) {
    click(window, "File");
    click(window, "Export");
    window.get_by_label_contains(item).click();
    window.run();
}

#[test]
fn a_correction_goes_into_every_file_that_was_exported() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    export(&mut window, "MusicXML");
    export(&mut window, "Word");
    click(&mut window, "OK");
    let first = on_staff(&window, &tune, 0, 0.5, 4);
    click_at(&mut window, first, Modifiers::NONE);
    export(&mut window, "Pictures");
    click(&mut window, "The selected measures");
    click(&mut window, "OK");
    let names = ["Untitled.mxl", "Untitled.docx", "Untitled m1.png"];
    let before = names.map(|name| file(&disk, name));
    let count = disk.0.borrow().len();

    // The first measure loses its notes, so its picture and the others change.
    click_at(&mut window, first, Modifiers::NONE);
    keys(&mut window, &[Key::Backspace]);
    export(&mut window, "Again");
    window.get_by_label_contains("measures 1");
    click(&mut window, "Untitled.docx");
    click(&mut window, "OK");
    let after = names.map(|name| file(&disk, name));
    assert_ne!(after[0], before[0]);
    assert_eq!(after[1], before[1], "not ticked");
    assert_ne!(after[2], before[2]);
    assert_eq!(disk.0.borrow().len(), count);
    window.get_by_label_contains("Files exported again: 2");

    // The next run still knows them.
    saved(&mut window, &disk);
    let remembered = window.state().as_ref().expect("the program").save();
    let setup = Setup {
        files: Box::new(disk.clone()),
        saved: Some(remembered),
        ..setup("en", false)
    };
    let builder = Harness::builder().with_size([1200.0, 800.0]);
    let mut window = common::open(builder, setup);
    click(&mut window, "File");
    click(&mut window, "Export");
    let again = |window: &Window| {
        let item = window.get_by_label_contains("Again");
        NodeT::accesskit_node(&item).is_disabled()
    };
    assert!(again(&window), "nothing was made from an empty score");
    keys(&mut window, &[Key::Escape, Key::Escape]);
    window
        .state()
        .as_ref()
        .expect("the program")
        .load("Untitled.melodia");
    window.run();
    export(&mut window, "Again");
    click(&mut window, "Remove Untitled.mxl from the list");
    assert!(window.query_by_label("Untitled.mxl").is_none());
    disk.0
        .borrow_mut()
        .retain(|(name, _)| name.ends_with(".melodia"));
    click(&mut window, "OK");
    assert_eq!(file(&disk, names[1]).get(..2), Some(&b"PK"[..]));
    file(&disk, names[2]);
    assert_eq!(disk.0.borrow().len(), 3);
}

#[test]
fn a_text_links_to_its_pictures() {
    let (mut window, disk) = with_a_tune();
    export(&mut window, "Markdown");
    click(&mut window, "OK");
    let text = String::from_utf8(file(&disk, "Untitled.md")).expect("text");
    assert!(text.contains("(Untitled-music-1.svg)"), "{text}");
    assert!(file(&disk, "Untitled-music-1.svg").starts_with(b"<"));

    for (kind, name) in [("TIFF", "Untitled.tif"), ("JPEG", "Untitled.jpg")] {
        export(&mut window, "Pictures");
        window.get_by_role(egui::Role::ComboBox).click();
        window.run();
        window.get_by_label_contains(kind).click();
        window.run();
        click(&mut window, "OK");
        file(&disk, name);
    }
}

/// The marks on the notes of the first measure, one text for each note.
fn on_notes(document: &Document) -> Vec<String> {
    let piece = &document.pieces[0];
    let entries = &piece.measures[0].music[&piece.staves[0].id].layers[0].first;
    let marks = entries.iter().map(|entry| {
        let marks = entry.articulations.iter();
        let marks = marks.map(|mark| format!("{:?}", mark.kind));
        marks.collect::<Vec<_>>().join(" ")
    });
    marks.collect()
}

/// The middle of what is drawn for the marks of a page, from the top.
fn marks_on_page(window: &Window, document: &Document) -> Vec<egui::Pos2> {
    let page = &melodia_engrave::layout(document)[0];
    let marks = page.instructions.iter().filter_map(|instruction| {
        let melodia_engrave::Shape::Glyphs(run) = &instruction.shape else {
            return None;
        };
        let element = instruction.element?;
        let at = run.glyphs.first()?.at;
        matches!(element, melodia_model::Element::Mark(_)).then_some(at)
    });
    marks
        .map(|at| at_point(window, page, at.x.to_inches(), at.y.to_inches()))
        .collect()
}

#[test]
fn articulations_are_clicked_held_and_dragged() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    click(&mut window, "Articulation");
    // The dialog for one note.
    let second = over_note(&window, &tune, 1, 6);
    click_at(&mut window, second, Modifiers::NONE);
    click(&mut window, "Accent with staccato");
    click(&mut window, "OK");
    // A key for another, and for all in a box.
    let third = over_note(&window, &tune, 2, 7);
    click_holding(&mut window, Key::E, third);
    let now = document(&mut window, &disk);
    assert_eq!(on_notes(&now), ["", "Accent Staccato", "Tenuto", ""]);
    let (from, to) = (
        over_note(&window, &now, 2, 12) - egui::vec2(8.0, 0.0),
        over_note(&window, &now, 3, 2) + egui::vec2(20.0, 0.0),
    );
    window.key_down(Key::U);
    window.run();
    drag(&mut window, from, to, Modifiers::NONE);
    window.key_up(Key::U);
    window.run();
    let now = document(&mut window, &disk);
    let expected = ["", "Accent Staccato", "Tenuto UpBow", "UpBow"];
    assert_eq!(on_notes(&now), expected);

    // A mark is selected by a click, and goes away with Delete.
    let mark = marks_on_page(&window, &now)[0];
    click_at(&mut window, mark, Modifiers::NONE);
    press(&mut window, Modifiers::NONE, Key::Delete);
    let now = document(&mut window, &disk);
    assert_eq!(on_notes(&now).join(" ").split_whitespace().count(), 4);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(on_notes(&document(&mut window, &disk)), expected);

    // Two quick presses change what is selected.
    press(&mut window, Modifiers::COMMAND, Key::A);
    keys(&mut window, &[Key::S, Key::S]);
    let now = document(&mut window, &disk);
    let expected = ["", "Staccato Staccato", "Staccato Staccato", "Staccato"];
    assert_eq!(on_notes(&now), expected);
}

#[test]
fn expressions_come_from_keys_and_the_dialog() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    click(&mut window, "Expression");
    let first = over_note(&window, &tune, 0, -4);
    click_holding(&mut window, Key::Num4, first);
    let third = over_note(&window, &tune, 2, 10);
    double_click_at(&mut window, third);
    click(&mut window, "Tempo Marks");
    click(&mut window, "Allegro");
    click(&mut window, "Metronome mark");
    click(&mut window, "OK");
    let shown = |document: &Document| -> Vec<String> {
        let all = document.pieces[0].measures.iter().enumerate();
        let all = all.flat_map(|(index, measure)| {
            let own = measure.expressions.iter();
            own.map(move |own| (index, own.at, own.kind.clone()))
        });
        all.map(|(index, at, kind)| {
            let kind = match kind {
                melodia_model::ExpressionKind::Dynamic { dynamic, .. } => format!("{dynamic:?}"),
                melodia_model::ExpressionKind::Tempo(tempo) => format!(
                    "{} {}",
                    tempo.words.unwrap_or_default().to_plain(),
                    tempo.metronome.map_or(0, |own| own.millibeats_per_minute)
                ),
                other => format!("{other:?}"),
            };
            format!("{index} {at} {kind}")
        })
        .collect()
    };
    let now = document(&mut window, &disk);
    assert_eq!(shown(&now), ["0 0/1 F", "0 1/2 Allegro 120000"]);

    // Dragging the forte takes it to another note.
    let mark = marks_on_page(&window, &now);
    let forte = mark
        .into_iter()
        .max_by(|one, other| one.y.total_cmp(&other.y));
    let second = over_note(&window, &now, 1, -4);
    drag(
        &mut window,
        forte.unwrap() + egui::vec2(3.0, -2.0),
        second,
        Modifiers::NONE,
    );
    let now = document(&mut window, &disk);
    assert_eq!(shown(&now), ["0 1/4 F", "0 1/2 Allegro 120000"]);
}

/// The lines of the piece: what, from where to where, and the side.
fn lines(document: &Document) -> Vec<String> {
    let piece = &document.pieces[0];
    let place = |anchor: melodia_model::Anchor| match anchor {
        melodia_model::Anchor::Entry(id) => {
            let number = piece.entries().position(|(.., entry)| entry.id == id);
            format!("note {}", number.expect("the end is in the piece"))
        }
        melodia_model::Anchor::Position(at) => {
            let measure = piece.measure_index(at.measure);
            let measure = measure.expect("the measure is in the piece");
            format!("{measure} {}", at.at)
        }
    };
    let lines = piece.lines.iter().map(|line| {
        let (start, end) = (place(line.start), place(line.end));
        format!("{:?} {start} to {end} {:?}", line.kind, line.placement)
    });
    lines.collect()
}

#[test]
fn slurs_and_hairpins_are_drawn_flipped_and_moved() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    click(&mut window, "Smart Shape");
    let on = |window: &Window, note, line| over_note(window, &tune, note, line);
    // From a note, the shape of the palette, which starts with the slur.
    let (first, third) = (on(&window, 0, 5), on(&window, 2, 7));
    drag(&mut window, first, third, Modifiers::NONE);
    // With a key held, from below the staff.
    window.key_down(Key::Comma);
    window.step();
    let (from, to) = (on(&window, 0, -5), on(&window, 3, -5));
    drag(&mut window, from, to, Modifiers::NONE);
    window.key_up(Key::Comma);
    let now = document(&mut window, &disk);
    let hairpin = "Crescendo 0 0/1 to 0 3/4 Auto";
    assert_eq!(lines(&now), ["Slur(Solid) note 0 to note 2 Auto", hairpin]);

    // The end of the slur goes to another note, once it is selected.
    keys(&mut window, &[Key::Tab]);
    let page = &melodia_engrave::layout(&now)[0];
    let slur = Some(melodia_model::Element::Line(
        now.pieces[0].lines[0].id,
        melodia_model::Segment(0),
    ));
    let mut shapes = page.instructions.iter();
    let slur = shapes.find(|own| own.element == slur).unwrap();
    let melodia_engrave::Shape::Fill(steps) = &slur.shape else {
        panic!("a slur is a filled shape");
    };
    let points = steps.iter().filter_map(|step| match step {
        melodia_engrave::PathStep::Curve(.., to) => Some(*to),
        _ => None,
    });
    let end = points.max_by_key(|point| point.x).unwrap();
    let end = at_point(&window, page, end.x.to_inches(), end.y.to_inches());
    let fourth = on(&window, 3, 8);
    drag(&mut window, end, fourth, Modifiers::NONE);
    // It was above, as the stems go down.
    keys(&mut window, &[Key::F]);
    let now = document(&mut window, &disk);
    assert_eq!(lines(&now), ["Slur(Solid) note 0 to note 3 Below", hairpin]);
    press(&mut window, Modifiers::ALT | Modifiers::SHIFT, Key::F);
    keys(&mut window, &[Key::Delete]);
    let now = document(&mut window, &disk);
    assert_eq!(lines(&now), [hairpin]);
}

#[test]
fn lines_come_from_the_palette_and_double_clicks() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    assert!(window.query_by_label("Trill").is_none());
    click(&mut window, "Smart Shape");
    let second = over_note(&window, &tune, 1, 6);
    double_click_at(&mut window, second);
    click(&mut window, "Trill");
    let first = over_note(&window, &tune, 0, 5);
    double_click_at(&mut window, first);
    // Below the staff, an octave line is for lower notes.
    let third = over_note(&window, &tune, 2, -4);
    click_holding(&mut window, Key::Num8, third);
    // To the end of the measure.
    let fourth = over_note(&window, &tune, 3, -4);
    click_holding(&mut window, Key::Period, fourth);
    let now = document(&mut window, &disk);
    let expected = [
        "Slur(Solid) note 1 to note 2 Auto",
        "Trill 0 0/1 to note 0 Auto",
        "Octave(-1) 0 1/2 to note 2 Auto",
        "Diminuendo 0 3/4 to 0 1/1 Auto",
    ];
    assert_eq!(lines(&now), expected);
    // The note under the octave line stays where it is written.
    assert!(music(&now).starts_with("C5:q D5:q E4:q F5:q"));
    press(&mut window, Modifiers::COMMAND, Key::A);
    keys(&mut window, &[Key::Delete]);
    assert_eq!(saved(&mut window, &disk), TUNE);
}

fn choose_in_menu(window: &mut Window, menu: &str, item: &str) {
    click(window, menu);
    let found = window.query_all_by_label_contains(item).next();
    found.expect("an item of the menu").click();
    window.run();
}

#[test]
fn the_utilities_transpose_and_add_measures() {
    let (mut window, disk) = with_a_tune();
    click(&mut window, "Selection");
    press(&mut window, Modifiers::COMMAND, Key::A);
    // Opens with a major second up.
    choose_in_menu(&mut window, "Utilities", "Transpose");
    click(&mut window, "Down");
    click(&mut window, "OK");
    let now = document(&mut window, &disk);
    assert!(music(&now).starts_with("Bb4:q C5:q D5:q Eb5:q"));
    choose_in_menu(&mut window, "Utilities", "Respell Notes with Sharps");
    let now = document(&mut window, &disk);
    assert!(music(&now).starts_with("A#4:q C5:q D5:q D#5:q"));

    let count = now.pieces[0].measures.len();
    choose_in_menu(&mut window, "Edit", "Add Measures");
    keys(&mut window, &[Key::Enter]);
    choose_in_menu(&mut window, "Edit", "Insert Measures");
    keys(&mut window, &[Key::Enter]);
    choose_in_menu(&mut window, "Document", "Pickup Measure");
    click(&mut window, "Dotted half note");
    click(&mut window, "OK");
    let now = document(&mut window, &disk);
    let measures = &now.pieces[0].measures;
    assert_eq!(measures.len(), count + 2);
    assert_eq!(measures[0].length, Some(melodia_model::Fraction::new(3, 4)));
    assert!(measures[0].unnumbered);
}

#[test]
fn music_moves_to_another_layer() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    click(&mut window, "Selection");
    press(&mut window, Modifiers::COMMAND, Key::A);
    choose_in_menu(&mut window, "Edit", "Move/Copy Layers…");
    click(&mut window, "Layer 1 into:");
    // The status bar has a button with that name too, and the list is on top.
    let mut named: Vec<_> = window.query_all_by_label("Layer 2").collect();
    named.pop().expect("the list is open").click();
    window.run();
    click(&mut window, "OK");
    let now = document(&mut window, &disk);
    let staff = tune.pieces[0].staves[0].id;
    let layers = |document: &Document| document.pieces[0].measures[0].music[&staff].layers.clone();
    assert_eq!(layers(&now)[1], layers(&tune)[0]);
    assert!(layers(&now)[0].is_empty());
}

#[test]
fn the_measure_tool_sets_barlines() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    click(&mut window, "Measure");
    let second = over_note(&window, &tune, 1, 2);
    double_click_at(&mut window, second);
    click(&mut window, "Double");
    click(&mut window, "A repeat ends here");
    click(&mut window, "OK");
    let now = document(&mut window, &disk);
    let first = &now.pieces[0].measures[0];
    assert_eq!(first.barline, melodia_model::Barline::Double);
    assert_eq!(first.repeat_end, Some(2));
    assert!(!first.unnumbered);
}

/// Where a mark is on the first page, and how high a space is there, both in
/// points.
fn mark_box(window: &Window, document: &Document, id: melodia_model::MarkId) -> egui::Rect {
    let page = &melodia_engrave::layout(document)[0];
    let mut all = egui::Rect::NOTHING;
    for own in &page.instructions {
        let is_it = matches!(own.element, Some(melodia_model::Element::Mark(mark) | melodia_model::Element::Line(mark, _)) if mark == id);
        if !is_it {
            continue;
        }
        let points: Vec<melodia_engrave::Point> = match &own.shape {
            melodia_engrave::Shape::Glyphs(run) => {
                run.glyphs.iter().map(|glyph| glyph.at).collect()
            }
            melodia_engrave::Shape::Line { from, to, .. } => vec![*from, *to],
            melodia_engrave::Shape::Fill(steps) => {
                let ends = steps.iter().map(|step| match step {
                    melodia_engrave::PathStep::Move(at)
                    | melodia_engrave::PathStep::Line(at)
                    | melodia_engrave::PathStep::Curve(.., at) => *at,
                });
                ends.collect()
            }
        };
        for at in points {
            all.extend_with(at_point(window, page, at.x.to_inches(), at.y.to_inches()));
        }
    }
    all
}

#[track_caller]
fn assert_moved(before: egui::Pos2, now: egui::Pos2, by: egui::Vec2) {
    let off = now - before - by;
    assert!(
        off.length() < 0.6,
        "it went {:?} instead of {by:?}",
        now - before
    );
}

#[test]
fn marks_are_dragged_nudged_and_put_back() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    click(&mut window, "Expression");
    let under = over_note(&window, &tune, 0, -4);
    click_holding(&mut window, Key::Num4, under);
    let first = document(&mut window, &disk);
    let mark = first.pieces[0].measures[0].expressions[0].id;
    let start = mark_box(&window, &first, mark);
    let grip = start.center() + egui::vec2(3.0, -2.0);

    // The Selection tool takes it exactly where it is dropped.
    click(&mut window, "Selection");
    let by = egui::vec2(3.0, 14.0);
    drag(&mut window, grip, grip + by, Modifiers::NONE);
    let moved = document(&mut window, &disk);
    assert_moved(start.min, mark_box(&window, &moved, mark).min, by);
    assert_eq!(
        moved.pieces[0].measures[0].expressions[0].at,
        melodia_model::Fraction::ZERO
    );

    // It goes to another beat without a jump.
    let far = over_note(&window, &moved, 2, 0).x - over_note(&window, &moved, 0, 0).x;
    let by = egui::vec2(far, -3.0);
    let from = mark_box(&window, &moved, mark);
    let grip = from.center() + egui::vec2(3.0, -2.0);
    drag(&mut window, grip, grip + by, Modifiers::NONE);
    let there = document(&mut window, &disk);
    assert_moved(from.min, mark_box(&window, &there, mark).min, by);
    let half = melodia_model::Fraction::new(1, 2);
    assert_eq!(there.pieces[0].measures[0].expressions[0].at, half);

    // Arrows nudge it, and undoing takes each back.
    keys(&mut window, &[Key::ArrowUp, Key::ArrowUp, Key::ArrowRight]);
    let nudged = document(&mut window, &disk);
    let (before, now) = (
        mark_box(&window, &there, mark),
        mark_box(&window, &nudged, mark),
    );
    assert!(now.min.x > before.min.x && now.min.y < before.min.y);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(document(&mut window, &disk), there);

    // Backspace puts it back under its note, and then deletes it.
    keys(&mut window, &[Key::Backspace]);
    let back = document(&mut window, &disk);
    assert!(back.layouts[0].adjustments.iter().next().is_none());
    assert_eq!(back.pieces[0].measures[0].expressions.len(), 1);
    keys(&mut window, &[Key::Delete]);
    let gone = document(&mut window, &disk);
    assert!(gone.pieces[0].measures[0].expressions.is_empty());
    assert_eq!(music(&gone), music(&tune));
}

#[test]
fn slurs_are_bent_and_their_ends_moved() {
    let (mut window, disk) = with_a_tune();
    let tune = document(&mut window, &disk);
    click(&mut window, "Smart Shape");
    let (from, to) = (
        over_note(&window, &tune, 0, 5),
        over_note(&window, &tune, 3, 7),
    );
    drag(&mut window, from, to, Modifiers::NONE);
    let slurred = document(&mut window, &disk);
    let slur = slurred.pieces[0].lines[0].id;
    keys(&mut window, &[Key::Tab]);
    // Where the outline starts and ends, and the top of its bow.
    let bow = |window: &Window, document: &Document| {
        let page = &melodia_engrave::layout(document)[0];
        let element = melodia_model::Element::Line(slur, melodia_model::Segment(0));
        let mut all = page.instructions.iter();
        let own = all.find(|own| own.element == Some(element)).unwrap();
        let melodia_engrave::Shape::Fill(steps) = &own.shape else {
            panic!("a slur is a filled shape");
        };
        let at =
            |at: melodia_engrave::Point| at_point(window, page, at.x.to_inches(), at.y.to_inches());
        let melodia_engrave::PathStep::Move(start) = steps[0] else {
            panic!("an outline starts somewhere");
        };
        let melodia_engrave::PathStep::Curve(first, second, end) = steps[1] else {
            panic!("a slur is a curve");
        };
        let [start, first, second, end] = [at(start), at(first), at(second), at(end)];
        let middle =
            (start.to_vec2() + end.to_vec2()) / 8.0 + (first.to_vec2() + second.to_vec2()) * 0.375;
        [start, middle.to_pos2(), end]
    };
    let [start, middle, end] = bow(&window, &slurred);

    // An end that stays with its note goes just where it is dropped.
    let by = egui::vec2(3.0, 8.0);
    drag(&mut window, start, start + by, Modifiers::ALT);
    let moved = document(&mut window, &disk);
    assert_eq!(lines(&moved), lines(&slurred));
    let [now, _, other] = bow(&window, &moved);
    // The page may give the system more or less room.
    assert_moved(start, now - (other - end), by);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(document(&mut window, &disk), slurred);

    // Its middle makes the bow flatter.
    let by = egui::vec2(0.0, 8.0);
    drag(&mut window, middle, middle + by, Modifiers::NONE);
    let bent = document(&mut window, &disk);
    let [from, now, to] = bow(&window, &bent);
    assert_moved(middle, now - (from - start), by);
    assert_moved(end, to - (from - start), egui::Vec2::ZERO);

    keys(&mut window, &[Key::Backspace]);
    assert_eq!(document(&mut window, &disk).layouts, slurred.layouts);
}

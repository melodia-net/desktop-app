//! Arranges measures, systems and pages by hand in the window.

mod common;

use common::{Disk, setup};
use egui::{Key, Modifiers, Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use melodia_app::{App, Setup};
use melodia_formats::read_melodia;
use melodia_model::{Document, Length};

type Window = Harness<'static, Option<App>>;

const COMMAND: Modifiers = Modifiers::COMMAND;
const NONE: Modifiers = Modifiers::NONE;

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run();
}

fn click(window: &mut Window, name: &str) {
    window.get_by_label(name).click();
    window.run();
}

fn choose(window: &mut Window, menu: &str, item: &str) {
    click(window, menu);
    window.get_by_label_contains(item).click();
    window.run();
}

fn type_over(window: &mut Window, text: &str) {
    press(window, COMMAND, Key::A);
    window.event(egui::Event::Text(text.to_owned()));
    window.run();
}

/// Opens a quartet of 24 measures.
fn open() -> (Window, Disk) {
    let disk = Disk::default();
    let file = ("song.musicxml".to_owned(), common::quartet(24).into_bytes());
    disk.0.borrow_mut().push(file);
    let setup = Setup {
        files: Box::new(disk.clone()),
        ..setup("en", false)
    };
    let builder = Harness::builder().with_size([1200.0, 800.0]);
    let builder = builder.with_step_dt(0.02).with_max_steps(100);
    let mut window = common::open(builder, setup);
    press(&mut window, COMMAND, Key::O);
    (window, disk)
}

fn saved(window: &mut Window, disk: &Disk) -> Document {
    press(window, COMMAND, Key::S);
    let files = disk.0.borrow();
    read_melodia(&files.last().expect("a file").1).expect("a score")
}

/// The measures on each line, page by page.
fn lines(document: &Document) -> Vec<Vec<usize>> {
    let pages = melodia_engrave::layout(document);
    let pages = pages.iter().map(|page| {
        let mut lines: Vec<(Length, usize)> = Vec::new();
        for area in &page.measures {
            match lines.last_mut() {
                Some((top, count)) if *top == area.top_left.y => *count += 1,
                _ => lines.push((area.top_left.y, 1)),
            }
        }
        lines.into_iter().map(|(_, count)| count).collect()
    });
    pages.collect()
}

fn flat(document: &Document) -> Vec<usize> {
    lines(document).concat()
}

/// Where a point of the first page is in the window.
fn on_screen(window: &Window, page: &melodia_engrave::Page, x: Length, y: Length) -> egui::Pos2 {
    let paper = window
        .get_by(|node| {
            node.label()
                .is_some_and(|label| label.starts_with("Page 1 of"))
        })
        .rect();
    let share = |at: Length, whole: Length| at.units() as f32 / whole.units() as f32;
    paper.min + paper.size() * egui::vec2(share(x, page.width), share(y, page.height))
}

fn mouse(window: &mut Window, at: egui::Pos2, pressed: bool) {
    window.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: NONE,
    });
}

fn click_at(window: &mut Window, at: egui::Pos2) {
    window.hover_at(at);
    window.run();
    mouse(window, at, true);
    mouse(window, at, false);
    window.run();
}

fn drag(window: &mut Window, from: egui::Pos2, way: egui::Vec2) {
    window.hover_at(from);
    window.run();
    mouse(window, from, true);
    window.step();
    for share in [0.5, 1.0] {
        window.hover_at(from + way * share);
        window.step();
    }
    mouse(window, from + way, false);
    window.run();
}

/// Clicks the middle of a measure on the first page.
fn select(window: &mut Window, document: &Document, index: usize) {
    let page = &melodia_engrave::layout(document)[0];
    let area = &page.measures[index];
    let middle = (area.top_left.x + area.bottom_right.x) / 2;
    let staff = area.staves[0].top + Length::from_evpu(30);
    let at = on_screen(window, page, middle, staff);
    click_at(window, at);
}

/// Where the systems of the first page start, and where they end.
fn systems(document: &Document) -> Vec<(Length, Length, Length)> {
    let mut all: Vec<(Length, Length, Length)> = Vec::new();
    for area in &melodia_engrave::layout(document)[0].measures {
        match all.last_mut() {
            Some((top, _, right)) if *top == area.top_left.y => *right = area.bottom_right.x,
            _ => all.push((area.top_left.y, area.top_left.x, area.bottom_right.x)),
        }
    }
    all
}

#[test]
fn a_number_of_measures_goes_on_each_line() {
    let (mut window, disk) = open();
    press(&mut window, COMMAND, Key::M);
    type_over(&mut window, "5");
    click(&mut window, "OK");
    let document = saved(&mut window, &disk);
    assert_eq!(flat(&document), [5, 5, 5, 5, 4]);

    // Only for the selected measure and those that follow in its group.
    press(&mut window, COMMAND, Key::A);
    press(&mut window, COMMAND, Key::M);
    type_over(&mut window, "3");
    click(&mut window, "OK");
    assert_eq!(flat(&saved(&mut window, &disk)), [3; 8]);
    press(&mut window, COMMAND, Key::Z);
    assert_eq!(flat(&saved(&mut window, &disk)), [5, 5, 5, 5, 4]);

    choose(&mut window, "Utilities", "Update and Unlock Layout");
    let free = saved(&mut window, &disk);
    assert!(
        free.layouts[0]
            .pieces
            .values()
            .all(|own| own.systems.is_empty())
    );
}

#[test]
fn measures_move_between_lines_with_the_arrows() {
    let (mut window, disk) = open();
    press(&mut window, COMMAND, Key::M);
    type_over(&mut window, "4");
    click(&mut window, "OK");
    let document = saved(&mut window, &disk);
    assert_eq!(flat(&document), [4; 6]);

    select(&mut window, &document, 4);
    press(&mut window, NONE, Key::ArrowUp);
    let up = saved(&mut window, &disk);
    assert_eq!(flat(&up), [5, 3, 4, 4, 4, 4]);
    // It is still selected, and goes back.
    press(&mut window, NONE, Key::ArrowDown);
    assert_eq!(flat(&saved(&mut window, &disk)), [4; 6]);
}

#[test]
fn systems_are_locked_and_unlocked() {
    let (mut window, disk) = open();
    let count = |document: &Document| {
        let own = document.layouts[0].pieces.values();
        own.flat_map(|own| own.systems.values())
            .filter(|system| system.locked)
            .count()
    };
    let before = saved(&mut window, &disk);
    assert_eq!(count(&before), 0);
    press(&mut window, COMMAND, Key::L);
    let locked = saved(&mut window, &disk);
    assert_eq!(count(&locked), flat(&before).len());
    assert_eq!(lines(&locked), lines(&before), "nothing moves");

    // Only the system with the selected measure.
    select(&mut window, &locked, 0);
    press(&mut window, NONE, Key::U);
    assert_eq!(count(&saved(&mut window, &disk)), flat(&before).len() - 1);
}

#[test]
fn pages_are_turned_and_left_blank() {
    let (mut window, disk) = open();
    let before = saved(&mut window, &disk);
    let first = lines(&before)[0][0];
    select(&mut window, &before, first);
    choose(&mut window, "Utilities", "Start a new page here");
    let turned = saved(&mut window, &disk);
    assert_eq!(lines(&turned)[0].len(), 1, "{:?}", lines(&turned));

    // The same item takes it back.
    choose(&mut window, "Utilities", "Start a new page here");
    assert_eq!(lines(&saved(&mut window, &disk)), lines(&before));

    press(&mut window, NONE, Key::Escape);
    choose(&mut window, "Utilities", "Blank Pages");
    type_over(&mut window, "2");
    click(&mut window, "OK");
    let blank = saved(&mut window, &disk);
    assert_eq!(lines(&blank).len(), lines(&before).len() + 2);
    choose(&mut window, "Utilities", "Blank Pages");
    type_over(&mut window, "0");
    click(&mut window, "OK");
    assert_eq!(lines(&saved(&mut window, &disk)), lines(&before));
}

#[test]
fn paper_and_margins_change_for_the_parts_too() {
    let (mut window, disk) = open();
    choose(&mut window, "Document", "Manage Parts");
    click(&mut window, "Generate Parts");
    click(&mut window, "OK");
    choose(&mut window, "Document", "Page Format");
    click(&mut window, "Landscape");
    click(&mut window, "Left pages have other margins");
    window.get_by_label("Margins of left pages Left").click();
    window.run();
    type_over(&mut window, "3 cm");
    window
        .get_by_role_and_label(Role::ComboBox, "Use for")
        .click();
    window.run();
    click(&mut window, "All parts");
    click(&mut window, "OK");
    let document = saved(&mut window, &disk);
    let score = &document.layouts[0].page;
    assert!(score.width < score.height, "the score stays as it was");
    for part in &document.layouts[1..] {
        assert!(part.page.width > part.page.height);
        let left = part.page.left_pages.expect("other margins").left;
        assert!((left - Length::from_mm(30)).abs() < Length::from_mm(1));
    }
    press(&mut window, COMMAND, Key::Z);
    let document = saved(&mut window, &disk);
    assert!(document.layouts[1].page.left_pages.is_none(), "one step");

    // Margins without room for music keep the dialog open.
    choose(&mut window, "Document", "Page Format");
    window.get_by_label("Margins Left").click();
    window.run();
    type_over(&mut window, "20 cm");
    click(&mut window, "OK");
    window.get_by_label_contains("there is no room for music");
}

#[test]
fn systems_are_dragged_and_nudged() {
    let (mut window, disk) = open();
    let document = saved(&mut window, &disk);
    let before = systems(&document);
    assert!(before.len() >= 2, "two systems on the first page");
    let page = &melodia_engrave::layout(&document)[0];
    click(&mut window, "Page Layout");
    let staff = Length::from_evpu(30);
    let (top, left, right) = before[1];
    let middle = on_screen(&window, page, (left + right) / 2, top + staff);
    drag(&mut window, middle, egui::vec2(0.0, 20.0));
    let after = systems(&saved(&mut window, &disk));
    let near = |a: Length, b: Length| (a - b).abs() < Length::from_evpu(1);
    assert!(near(after[0].0, before[0].0), "the first one stays");
    let way = after[1].0 - before[1].0;
    assert!(way > Length::from_evpu(20), "the second one went down");

    press(&mut window, NONE, Key::ArrowUp);
    let nudged = systems(&saved(&mut window, &disk));
    assert!(near(after[1].0 - nudged[1].0, Length::from_evpu(6)));
    press(&mut window, COMMAND, Key::Z);
    press(&mut window, COMMAND, Key::Z);
    assert_eq!(systems(&saved(&mut window, &disk)), before);

    let start = on_screen(&window, page, left + Length::from_evpu(8), top + staff);
    drag(&mut window, start, egui::vec2(30.0, 0.0));
    let after = systems(&saved(&mut window, &disk));
    assert!(after[1].1 > left + Length::from_evpu(20), "an indent");
    assert!(near(after[1].2, right), "the other end stays");
    press(&mut window, NONE, Key::Delete);
    assert_eq!(systems(&saved(&mut window, &disk)), before);
}

#[test]
fn numbers_place_systems_and_change_their_size() {
    let (mut window, disk) = open();
    let document = saved(&mut window, &disk);
    let before = systems(&document);
    let page = &melodia_engrave::layout(&document)[0];
    click(&mut window, "Page Layout");
    press(&mut window, NONE, Key::ArrowDown);
    press(&mut window, NONE, Key::Enter);
    window.get_by_label("Indent on the left").click();
    window.run();
    type_over(&mut window, "3 cm");
    window
        .get_by_role_and_label(Role::ComboBox, "Use for")
        .click();
    window.run();
    click(&mut window, "All systems");
    click(&mut window, "OK");
    let after = systems(&saved(&mut window, &disk));
    let left = document.layouts[0].page.margins.left + Length::from_mm(30);
    assert!(
        after
            .iter()
            .all(|own| (own.1 - left).abs() < Length::from_mm(1))
    );
    press(&mut window, COMMAND, Key::Z);
    assert_eq!(systems(&saved(&mut window, &disk)), before, "one step");

    click(&mut window, "Resize");
    let (top, left, right) = before[0];
    let staff = Length::from_evpu(30);
    let at = on_screen(&window, page, (left + right) / 2, top + staff);
    click_at(&mut window, at);
    window.get_by_label("Size of the system").click();
    window.run();
    type_over(&mut window, "60");
    click(&mut window, "OK");
    let document = saved(&mut window, &disk);
    let sizes: Vec<Option<u16>> = document.layouts[0]
        .pieces
        .values()
        .flat_map(|own| own.systems.values().map(|own| own.size))
        .collect();
    assert_eq!(sizes, [Some(60)]);

    // An indent that leaves no room keeps the dialog open.
    click(&mut window, "Page Layout");
    press(&mut window, NONE, Key::Enter);
    window.get_by_label("Indent on the left").click();
    window.run();
    type_over(&mut window, "50 cm");
    click(&mut window, "OK");
    window.get_by_label("This leaves no room for the music.");
}

#[test]
fn systems_share_the_page_evenly_again() {
    let (mut window, disk) = open();
    let before = systems(&saved(&mut window, &disk));
    click(&mut window, "Page Layout");
    press(&mut window, NONE, Key::ArrowDown);
    for _ in 0..3 {
        press(&mut window, NONE, Key::ArrowDown);
    }
    assert_ne!(systems(&saved(&mut window, &disk)), before);
    choose(&mut window, "Utilities", "Space Systems Evenly");
    assert_eq!(systems(&saved(&mut window, &disk)), before);
}

#[test]
fn a_staff_is_hidden_and_moved_in_one_system() {
    let (mut window, disk) = open();
    let staves = |document: &Document| -> Vec<usize> {
        let page = &melodia_engrave::layout(document)[0];
        let measures = page.measures.iter().map(|area| area.staves.len());
        measures.collect()
    };
    let before = saved(&mut window, &disk);
    click(&mut window, "Page Layout");
    press(&mut window, NONE, Key::ArrowDown);
    press(&mut window, NONE, Key::Enter);
    click(&mut window, "Violin 2");
    window.get_by_label("Cello From the top staff").click();
    window.run();
    type_over(&mut window, "9 cm");
    click(&mut window, "OK");
    let document = saved(&mut window, &disk);
    let shown = staves(&document);
    let first = flat(&document)[0];
    assert_eq!(shown[..first], vec![3; first]);
    assert_eq!(shown[first], 4, "only in the first system");
    let area = &melodia_engrave::layout(&document)[0].measures[0];
    let distance = area.staves[2].top - area.staves[0].top;
    assert!((distance - Length::from_mm(90)).abs() < Length::from_mm(1));
    press(&mut window, COMMAND, Key::Z);
    assert_eq!(
        lines(&saved(&mut window, &disk)),
        lines(&before),
        "one step"
    );
}

#[test]
fn systems_are_inserted_and_deleted() {
    let (mut window, disk) = open();
    let before = saved(&mut window, &disk);
    let first = flat(&before)[0];
    click(&mut window, "Page Layout");
    press(&mut window, NONE, Key::ArrowDown);
    press(&mut window, Modifiers::SHIFT, Key::ArrowDown);
    choose(&mut window, "Utilities", "Insert System Before");
    let document = saved(&mut window, &disk);
    let own = &document.pieces[0].measures;
    let added = own.len() - 24;
    assert_eq!(flat(&document)[..2], [first, added]);
    assert!(
        own[first..first + added]
            .iter()
            .all(|own| own.music.is_empty())
    );
    let next = &before.pieces[0].measures[first];
    assert_eq!(own[first + added].id, next.id);

    choose(&mut window, "Utilities", "Delete System and Its Measures");
    let document = saved(&mut window, &disk);
    assert_eq!(document.pieces[0].measures.len(), 24);
    assert!(document.pieces[0].measure_index(next.id).is_none());
}

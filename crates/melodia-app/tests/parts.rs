//! Opens, manages, prints and exports linked parts in the window.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::{Disk, setup};
use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use melodia_app::{App, Inbox, PrintJob, Printers, Setup};
use melodia_formats::{read_melodia, write_melodia};
use melodia_model::{Document, Element, Handle, Length, Offset};

type Window = Harness<'static, Option<App>>;

const CTRL_ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::COMMAND
};

/// The title, copies and pages of what was printed.
#[derive(Clone, Default)]
struct Paper(Rc<RefCell<Vec<(String, u16, usize)>>>);

impl Printers for Paper {
    fn list(&self) -> Vec<String> {
        vec!["Laser".to_owned()]
    }

    fn set_up(&self, _printer: &str, _page: (Length, Length)) {}

    fn print(&self, name: &str, jobs: Vec<PrintJob>, inbox: Inbox) {
        for job in jobs {
            let pages = (job.pages)().len();
            self.0.borrow_mut().push((job.title, job.copies, pages));
        }
        inbox.printed(name, Ok(true));
    }
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run();
}

fn click(window: &mut Window, name: &str) {
    window.get_by_label(name).click();
    window.run();
}

fn type_in(window: &mut Window, text: &str) {
    window.get_by_role(Role::TextInput).click();
    window.run();
    press(window, Modifiers::COMMAND, Key::A);
    window.event(egui::Event::Text(text.to_owned()));
    window.run();
}

/// Opens a quartet.
fn open(language: &str) -> (Window, Disk, Paper) {
    let (disk, paper) = (Disk::default(), Paper::default());
    let file = ("song.musicxml".to_owned(), common::quartet(24).into_bytes());
    disk.0.borrow_mut().push(file);
    let setup = Setup {
        files: Box::new(disk.clone()),
        printers: Some(Box::new(paper.clone())),
        ..setup(language, false)
    };
    let builder = Harness::builder().with_size([1200.0, 800.0]);
    let builder = builder.with_step_dt(0.02).with_max_steps(100);
    let mut window = common::open(builder, setup);
    press(&mut window, Modifiers::COMMAND, Key::O);
    (window, disk, paper)
}

/// Opens a quartet and makes a part for each instrument.
fn with_parts() -> (Window, Disk, Paper) {
    let (mut window, disk, paper) = open("en");
    manage(&mut window);
    click(&mut window, "Generate Parts");
    click(&mut window, "OK");
    (window, disk, paper)
}

fn manage(window: &mut Window) {
    click(window, "Document");
    click(window, "Manage Parts…");
}

fn saved(window: &mut Window, disk: &Disk) -> Document {
    press(window, Modifiers::COMMAND, Key::S);
    let files = disk.0.borrow();
    read_melodia(&files.last().expect("a file").1).expect("a score")
}

fn names(document: &Document) -> Vec<String> {
    let layouts = document.layouts.iter().skip(1);
    layouts.map(|layout| layout.name.to_plain()).collect()
}

/// The staves with other music than before.
fn changed(before: &Document, after: &Document) -> Vec<usize> {
    let (before, after) = (&before.pieces[0], &after.pieces[0]);
    let staves = after.staves.iter().map(|staff| staff.id).enumerate();
    staves
        .filter(|(_, id)| {
            let mut all = before.measures.iter().zip(&after.measures);
            all.any(|(one, other)| one.music.get(id) != other.music.get(id))
        })
        .map(|(index, _)| index)
        .collect()
}

/// The part that the status bar shows.
fn is_open(window: &Window, name: &str) -> bool {
    window
        .query_by(|node| node.role() == Role::Button && node.label().as_deref() == Some(name))
        .is_some()
}

#[test]
fn parts_are_made_named_ordered_and_deleted() {
    let (mut window, disk, _) = with_parts();
    let document = saved(&mut window, &disk);
    assert_eq!(names(&document), ["Violin 1", "Violin 2", "Viola", "Cello"]);

    manage(&mut window);
    click(&mut window, "Move down");
    type_in(&mut window, "First violin");
    click(&mut window, "New Part");
    type_in(&mut window, "Low strings");
    // A part without staves keeps the dialog open.
    click(&mut window, "OK");
    window.get_by_label("Each part needs at least one staff.");
    for staff in ["Cello", "Viola"] {
        window.get_by_role_and_label(Role::CheckBox, staff).click();
        window.run();
    }
    click(&mut window, "OK");
    let document = saved(&mut window, &disk);
    let expected = ["Violin 2", "First violin", "Viola", "Cello", "Low strings"];
    assert_eq!(names(&document), expected);
    let piece = &document.pieces[0];
    let low = &document.layouts[5].pieces[&piece.id];
    let order = [piece.staves[2].id, piece.staves[3].id];
    assert_eq!(low.staves.as_deref(), Some(&order[..]), "in score order");

    // All of it is one step.
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(names(&saved(&mut window, &disk)).len(), 4);
}

#[test]
fn keys_walk_through_the_parts() {
    let (mut window, _, _) = with_parts();
    assert!(is_open(&window, "Score"));
    press(&mut window, CTRL_ALT, Key::Period);
    assert!(is_open(&window, "Violin 1"));
    press(&mut window, CTRL_ALT, Key::Comma);
    press(&mut window, CTRL_ALT, Key::Comma);
    assert!(is_open(&window, "Cello"));
    press(&mut window, CTRL_ALT, Key::Slash);
    assert!(is_open(&window, "Score"));

    // The button in the status bar and the menu do the same.
    window.get_by_role_and_label(Role::Button, "Score").click();
    window.run();
    click(&mut window, "Viola");
    assert!(is_open(&window, "Viola"));

    // When its part is gone, the window shows the score.
    press(&mut window, Modifiers::COMMAND, Key::Z);
    window.get_by_label_contains("Page 1 of");
    assert!(!is_open(&window, "Viola"));
}

#[test]
fn notes_written_in_a_part_are_in_the_score() {
    let (mut window, disk, _) = with_parts();
    press(&mut window, CTRL_ALT, Key::Comma);
    assert!(is_open(&window, "Cello"));
    let before = saved(&mut window, &disk);
    click(&mut window, "Simple Entry");
    press(&mut window, Modifiers::NONE, Key::C);
    let after = saved(&mut window, &disk);
    assert_eq!(
        changed(&before, &after),
        [3],
        "only the staff that the part shows"
    );
}

#[test]
fn clearing_a_part_leaves_the_others_alone() {
    let (mut window, disk, _) = with_parts();
    press(&mut window, CTRL_ALT, Key::Period);
    let before = saved(&mut window, &disk);
    click(&mut window, "Selection");
    press(&mut window, Modifiers::COMMAND, Key::A);
    press(&mut window, Modifiers::NONE, Key::Backspace);
    let after = saved(&mut window, &disk);
    assert_eq!(changed(&before, &after), [0]);
}

#[test]
fn score_and_parts_are_printed_and_exported() {
    let (mut window, disk, paper) = with_parts();
    press(&mut window, Modifiers::COMMAND, Key::P);
    click(&mut window, "Score and parts");
    click(&mut window, "OK");
    window.get_by_label("song went to the printer.");
    let printed = std::mem::take(&mut *paper.0.borrow_mut());
    let titles: Vec<&str> = printed.iter().map(|print| print.0.as_str()).collect();
    let expected = [
        "song - Score",
        "song - Violin 1",
        "song - Violin 2",
        "song - Viola",
        "song - Cello",
    ];
    assert_eq!(titles, expected);
    assert!(
        printed[0].2 > printed[1].2,
        "a part is shorter: {printed:?}"
    );

    // Only the open part.
    press(&mut window, CTRL_ALT, Key::Period);
    press(&mut window, Modifiers::COMMAND, Key::P);
    click(&mut window, "What is open: Violin 1");
    click(&mut window, "OK");
    let one = paper.0.borrow_mut().pop().expect("a print");
    assert_eq!(one, ("song-Violin 1".to_owned(), 1, printed[1].2));
    assert!(paper.0.borrow().is_empty());

    let export = |window: &mut Window, item: &str| {
        disk.0.borrow_mut().clear();
        click(window, "File");
        click(window, "Export");
        click(window, item);
    };
    export(&mut window, "PDF…");
    assert_eq!(disk.0.borrow()[0].0, "song-Violin 1.pdf");
    export(&mut window, "PDF of score and parts…");
    let mut files: Vec<String> = disk.0.borrow().iter().map(|file| file.0.clone()).collect();
    files.sort();
    let expected = [
        "song-Cello.pdf",
        "song-Score.pdf",
        "song-Viola.pdf",
        "song-Violin 1.pdf",
        "song-Violin 2.pdf",
    ];
    assert_eq!(files, expected);

    // Both of these can be made again.
    disk.0.borrow_mut().clear();
    click(&mut window, "File");
    click(&mut window, "Export");
    click(&mut window, "Export Again…");
    window.get_by_label("the score and all parts");
    click(&mut window, "OK");
    let again = disk.0.borrow().iter().map(|file| file.0.clone()).collect();
    let again: std::collections::BTreeSet<String> = again;
    assert_eq!(again.len(), expected.len());
}

#[test]
fn speaks_french() {
    let (mut window, _, _) = open("fr");
    click(&mut window, "Document");
    click(&mut window, "Gérer les parties…");
    click(&mut window, "Générer les parties");
    click(&mut window, "OK");
    assert!(is_open(&window, "Conducteur"));
}

#[test]
fn page_numbers_come_from_a_dialog() {
    let (mut window, disk, _) = open("en");
    click(&mut window, "Document");
    click(&mut window, "Page Numbers…");
    for choice in ["Bottom, in the middle", "i, ii, iii"] {
        let open = if choice.starts_with('B') {
            "Place"
        } else {
            "Figures"
        };
        window
            .get_by_role_and_label(egui::Role::ComboBox, open)
            .click();
        window.run();
        click(&mut window, choice);
    }
    click(&mut window, "OK");
    let document = saved(&mut window, &disk);
    let score = document.score().expect("a score");
    assert_eq!(score.number_style, melodia_model::NumberStyle::Roman);
    let is_number =
        |text: &&melodia_model::PageText| text.kind == melodia_model::PageTextKind::PageNumber;
    let numbers: Vec<_> = score.texts.iter().filter(is_number).collect();
    assert_eq!(numbers.len(), 1);
    assert!(numbers[0].bottom && numbers[0].side == melodia_model::PageSide::Centre);
}

#[test]
fn moved_items_of_a_part_follow_the_score_again() {
    let (mut window, disk, _) = with_parts();
    let mut document = saved(&mut window, &disk);
    let stem = Element::Stem(document.pieces[0].entries().next().expect("a note").2.id);
    let by = |evpu| Offset {
        x: Length::ZERO,
        y: Length::from_evpu(evpu),
    };
    document.layouts[0]
        .adjustments
        .set(stem, Handle::End, by(8));
    document.layouts[1]
        .adjustments
        .set(stem, Handle::End, by(20));
    let file = write_melodia(&document, "").expect("a file");
    disk.0.borrow_mut().push(("moved.melodia".to_owned(), file));
    press(&mut window, Modifiers::COMMAND, Key::O);

    // The score has nothing that it could follow.
    let item = "Link Moved Items to Score Again";
    click(&mut window, "Document");
    assert!(window.get_by_label(item).accesskit_node().is_disabled());
    press(&mut window, Modifiers::NONE, Key::Escape);
    press(&mut window, CTRL_ALT, Key::Period);
    click(&mut window, "Document");
    click(&mut window, item);
    let document = saved(&mut window, &disk);
    let own = |index: usize| document.layouts[index].adjustments.get(stem, Handle::End);
    assert_eq!([0, 1].map(own), [Some(by(8)), None]);
}

#[test]
fn a_part_is_printed_as_a_booklet() {
    let (mut window, _, paper) = with_parts();
    let print = |window: &mut Window, sides: &str| {
        press(window, Modifiers::COMMAND, Key::P);
        for (name, choice) in [
            ("Pages on the paper", "Booklet, on the same paper (smaller)"),
            ("Odd or even", sides),
        ] {
            window.get_by_role_and_label(Role::ComboBox, name).click();
            window.run();
            window.get_by_role_and_label(Role::Button, choice).click();
            window.run();
        }
        click(window, "OK");
        paper.0.borrow_mut().pop().expect("a print").2
    };
    assert_eq!(print(&mut window, "All pages"), 2, "one sheet");
    assert_eq!(print(&mut window, "Even pages only"), 1, "its back");
}

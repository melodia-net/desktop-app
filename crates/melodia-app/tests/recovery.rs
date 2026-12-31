//! Ends the program at bad moments, and looks for the music afterwards.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::{Disk, setup};
use egui::{Key, Modifiers};
use egui_kittest::{Harness, kittest::Queryable as _};
use melodia_app::{App, Backup, Backups, Inbox, Message, Setup};
use melodia_formats::read_melodia;

type Window = Harness<'static, Option<App>>;

/// What it says about the file, and the score.
type Kept = Option<(String, Vec<u8>)>;

/// Holds the copy, which survives the window.
#[derive(Clone, Default)]
struct Safe {
    copy: Rc<RefCell<Kept>>,
    is_full: bool,
}

impl Backups for Safe {
    fn find(&self, inbox: Inbox) {
        let copy = self.copy.borrow();
        let found = copy.as_ref();
        if !found.is_some_and(|(about, contents)| inbox.recover(about, contents)) {
            inbox.nothing_to_recover();
        }
    }

    fn keep(&self, backup: Backup, inbox: Inbox) {
        if self.is_full {
            return inbox.not_kept(Message::new("save-full"));
        }
        let written = (backup.write)("melodia").expect("a score");
        *self.copy.borrow_mut() = Some((backup.about, written.contents));
    }

    fn discard(&self) {
        *self.copy.borrow_mut() = None;
    }
}

fn open(safe: &Safe, disk: &Disk) -> Window {
    let setup = Setup {
        files: Box::new(disk.clone()),
        backups: Some(Box::new(safe.clone())),
        ..setup("en", false)
    };
    let builder = Harness::builder().with_size([1200.0, 800.0]);
    common::open(builder, setup)
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run();
}

fn write(window: &mut Window, key: Key) {
    press(window, Modifiers::NONE, key);
}

fn click(window: &mut Window, name: &str) {
    window.get_by_label(name).click();
    window.run();
}

/// Lets 11 seconds pass.
fn wait(window: &mut Window) {
    let now = window.ctx.input(|input| input.time);
    window.input_mut().time = Some(now + 11.0);
    window.step();
    window.input_mut().time = None;
    window.run();
}

fn notes(contents: &[u8]) -> usize {
    let document = read_melodia(contents).expect("a score");
    let measures = document.pieces[0].measures.iter();
    let music = measures.flat_map(|measure| measure.music.values());
    let entries = music.flat_map(|music| &music.layers[0].first);
    entries.map(|entry| entry.notes.len()).sum()
}

fn notes_in(safe: &Safe) -> Option<usize> {
    let copy = safe.copy.borrow();
    copy.as_ref().map(|(_, contents)| notes(contents))
}

#[test]
fn unsaved_work_survives_a_crash() {
    let (safe, disk) = (Safe::default(), Disk::default());
    let mut window = open(&safe, &disk);
    click(&mut window, "Quarter note");
    write(&mut window, Key::A);
    press(&mut window, Modifiers::COMMAND, Key::S);
    wait(&mut window);
    assert_eq!(notes_in(&safe), None, "everything is saved");
    write(&mut window, Key::B);
    assert_eq!(notes_in(&safe), None, "not after each note");
    wait(&mut window);
    assert_eq!(notes_in(&safe), Some(2));
    write(&mut window, Key::C);
    wait(&mut window);
    assert_eq!(notes_in(&safe), Some(3));

    // The program is gone, and starts again.
    drop(window);
    let mut window = open(&safe, &disk);
    window.get_by_label("Untitled.melodia");
    write(&mut window, Key::Escape);
    click(&mut window, "Open the copy");
    assert_eq!(notes_in(&safe), Some(3), "it may crash again");
    // It belongs to its file again, and is not saved yet.
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert_eq!(notes_in(&safe), None);
    let files = disk.0.borrow();
    assert_eq!(files.len(), 1);
    assert_eq!(notes(&files[0].1), 3);
}

#[test]
fn a_copy_goes_when_the_work_is_given_up() {
    let (safe, disk) = (Safe::default(), Disk::default());
    let mut window = open(&safe, &disk);
    click(&mut window, "Quarter note");
    write(&mut window, Key::A);
    // The question may be the last thing before the computer shuts down.
    press(&mut window, Modifiers::COMMAND, Key::N);
    assert_eq!(notes_in(&safe), Some(1));
    click(&mut window, "Don’t save");
    assert_eq!(notes_in(&safe), Some(1), "no new score yet");
    click(&mut window, "Create");
    assert_eq!(notes_in(&safe), None);

    write(&mut window, Key::A);
    wait(&mut window);
    assert_eq!(notes_in(&safe), Some(1));
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(notes_in(&safe), None, "nothing is left to lose");

    write(&mut window, Key::A);
    wait(&mut window);
    drop(window);
    let mut window = open(&safe, &disk);
    click(&mut window, "Delete the copy");
    assert_eq!(notes_in(&safe), None);
    assert!(window.query_by_label("Delete the copy").is_none());
}

#[test]
fn says_once_that_there_are_no_copies() {
    let safe = Safe {
        is_full: true,
        ..Safe::default()
    };
    let mut window = open(&safe, &Disk::default());
    click(&mut window, "Quarter note");
    write(&mut window, Key::A);
    wait(&mut window);
    click(&mut window, "Close");
    write(&mut window, Key::A);
    wait(&mut window);
    assert!(window.query_by_label("Close").is_none());
}

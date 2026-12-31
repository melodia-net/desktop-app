//! Drives the window by the names a screen reader would hear.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::{Disk, setup};
use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable},
};
use melodia_app::{App, Files, Inbox, Kind, PrintJob, Printers, Setup, Write};
use melodia_midi::Keyboards;

type Window = Harness<'static, Option<App>>;

fn open_with(setup: Setup) -> Window {
    common::open(Harness::builder().with_size([1200.0, 800.0]), setup)
}

fn open(language: &str) -> Window {
    open_with(setup(language, false))
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run();
}

fn click(window: &mut Window, name: &str) {
    window.get_by_label(name).click();
    window.run();
}

/// Types over what is in the focused field.
fn type_over(window: &mut Window, text: &str) {
    press(window, Modifiers::COMMAND, Key::A);
    window.event(egui::Event::Text(text.to_owned()));
    window.run();
}

/// A score with one part and so many measures, each with a whole note.
fn score(measures: usize) -> String {
    use std::fmt::Write as _;
    let mut score = String::from(
        "<score-partwise version='4.0'><part-list><score-part id='P1'>\
         <part-name>Flute</part-name></score-part></part-list><part id='P1'>",
    );
    for number in 1..=measures {
        write!(
            score,
            "<measure number='{number}'><attributes><divisions>1</divisions></attributes>\
             <note><pitch><step>C</step><octave>5</octave></pitch>\
             <duration>4</duration><type>whole</type></note></measure>"
        )
        .expect("text");
    }
    score + "</part></score-partwise>"
}

fn open_disk(language: &str, files: &[(&'static str, String)]) -> (Window, Disk) {
    let disk = Disk::default();
    for (name, contents) in files {
        let contents = contents.clone().into_bytes();
        disk.0.borrow_mut().push(((*name).to_owned(), contents));
    }
    let window = open_with(Setup {
        files: Box::new(disk.clone()),
        ..setup(language, false)
    });
    (window, disk)
}

fn page_height(window: &Window) -> f32 {
    window.get_by_label("Page 1 of 1").rect().height()
}

#[test]
fn opens_with_the_whole_page_visible() {
    let window = open("en");
    let page = window.get_by_label("Page 1 of 1").rect();
    assert!(page.height() > 650.0, "{page:?}");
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

#[test]
fn opens_a_score_and_remembers_it() {
    let (mut window, disk) = open_disk("en", &[("song.musicxml", score(4))]);
    let title = |window: &Window| {
        let commands = &window.output().viewport_output[&egui::ViewportId::ROOT].commands;
        commands.iter().find_map(|command| match command {
            egui::ViewportCommand::Title(title) => Some(title.clone()),
            _ => None,
        })
    };
    // Only the press, because releasing the key takes a frame that would hide
    // the title.
    window.event_modifiers(
        egui::Event::Key {
            key: Key::O,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        Modifiers::COMMAND,
    );
    let seen = (0..5).find_map(|_| {
        window.step();
        title(&window)
    });
    let expected = format!("song.musicxml - {}", melodia_app::NAME);
    assert_eq!(seen, Some(expected));
    window.run();
    assert!(window.query_by_label("This file did not open").is_none());

    // The next run offers it again, and says so when it is gone.
    let saved = window.state().as_ref().expect("the app").save();
    disk.0.borrow_mut().clear();
    let mut window = open_with(Setup {
        saved: Some(saved),
        files: Box::new(disk),
        ..setup("en", false)
    });
    click(&mut window, "File");
    window.get_by_label_contains("Open recent").click();
    window.run();
    click(&mut window, "song.musicxml");
    window.get_by_label("The file is no longer there.");
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert!(
        window
            .query_by_label("The file is no longer there.")
            .is_none()
    );
}

#[test]
fn says_why_a_file_does_not_open() {
    for (name, contents, reason) in [
        ("letter.txt", String::new(), "Ce type de fichier"),
        (
            "broken.musicxml",
            "<score-partwise>".to_owned(),
            "endommagé",
        ),
        ("page.xml", "<html/>".to_owned(), "partition"),
    ] {
        let (mut window, _) = open_disk("fr", &[(name, contents)]);
        // Enter must reach the dialog, not what had the focus before.
        window
            .get_by_role_and_label(Role::Button, "Sélection")
            .focus();
        window.run();
        press(&mut window, Modifiers::COMMAND, Key::O);
        window.get_by_label(name);
        window.get_by_label_contains(reason);
        press(&mut window, Modifiers::NONE, Key::Enter);
        assert!(window.query_by_label(name).is_none(), "Enter closes it");
    }
}

#[test]
fn preferences_change_the_language_and_survive() {
    let mut window = open("en");
    click(&mut window, "Edit");
    window.get_by_label_contains("Preferences").click();
    window.run();
    window
        .get_by_role_and_label(Role::ComboBox, "Language")
        .click();
    window.run();
    click(&mut window, "Français");
    window.get_by_label("File");
    click(&mut window, "OK");
    window.get_by_label("Fichier");

    let saved = window.state().as_ref().expect("the app").save();
    let window = open_with(Setup {
        saved: Some(saved),
        ..setup("en", false)
    });
    window.get_by_label("Fichier");
}

#[test]
fn damaged_preferences_do_not_matter() {
    let window = open_with(Setup {
        saved: Some("{\"theme\": 7".to_owned()),
        ..setup("en", false)
    });
    window.get_by_label("File");
}

#[test]
fn asks_for_a_zoom() {
    let mut window = open("en");
    press(&mut window, Modifiers::COMMAND, Key::Num0);
    type_over(&mut window, "130");
    press(&mut window, Modifiers::NONE, Key::Enter);
    window.get_by_label("130%");
    press(&mut window, Modifiers::COMMAND, Key::Num0);
    type_over(&mut window, "50");
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.get_by_label("130%");
}

#[test]
fn saves_in_its_own_format_and_exports() {
    let (mut window, disk) = open_disk("en", &[("song.musicxml", score(4))]);
    let names = |disk: &Disk| -> Vec<String> {
        let files = disk.0.borrow();
        files.iter().map(|(name, _)| name.clone()).collect()
    };
    press(&mut window, Modifiers::COMMAND, Key::O);
    // The original is left alone, because it may hold more than was read.
    let original = disk.0.borrow()[0].1.clone();
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert_eq!(names(&disk), ["song.musicxml", "song.melodia"]);
    assert_eq!(disk.0.borrow()[0].1, original);

    // From now on, saving goes to the new file.
    let saved = disk.0.borrow_mut().pop().expect("the saved file").1;
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert_eq!(names(&disk), ["song.musicxml", "song.melodia"]);
    assert_eq!(disk.0.borrow()[1].1, saved, "the same score, the same file");

    // It opens again, and holds the music.
    press(&mut window, Modifiers::COMMAND, Key::O);
    assert!(window.query_by_label("This file did not open").is_none());
    click(&mut window, "File");
    click(&mut window, "Export");
    window.get_by_label_contains("MusicXML").click();
    window.run();
    assert_eq!(names(&disk)[2], "song.mxl");
    let exported = disk.0.borrow()[2].1.clone();
    let options = melodia_formats::MusicXmlOptions::default();
    let import = melodia_formats::read_musicxml(&exported, options).expect("a score");
    assert_eq!(import.document.pieces[0].measures.len(), 4);
}

#[test]
fn midi_files_are_exported_and_opened() {
    let (mut window, disk) = open_disk("en", &[("song.musicxml", score(4))]);
    press(&mut window, Modifiers::COMMAND, Key::O);
    click(&mut window, "File");
    click(&mut window, "Export");
    window.get_by_label_contains("MIDI").click();
    window.run();
    let midi = disk.0.borrow().last().cloned().expect("a file");
    assert_eq!(midi.0, "song.mid");

    press(&mut window, Modifiers::COMMAND, Key::O);
    window.get_by_label("Shortest note:");
    window.get_by_label("Look for triplets");
    window.get_by_label("OK").click();
    // It is read on another thread.
    for _ in 0..500 {
        window.step();
        if window.query_by_label("Shortest note:").is_none()
            && window.query_by_label_contains("Opening").is_none()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    window.run();
    // Saving does not touch the MIDI file.
    press(&mut window, Modifiers::COMMAND, Key::S);
    let saved = disk.0.borrow().last().cloned().expect("a file");
    assert_eq!(saved.0, "song.melodia");
    let document = melodia_formats::read_melodia(&saved.1).expect("a score");
    let piece = &document.pieces[0];
    assert_eq!(piece.measures.len(), 4);
    assert_eq!(piece.instruments[0].name.to_plain(), "Flute");
    assert_eq!(disk.0.borrow()[1], midi);
}

#[test]
fn sound_needs_sounds() {
    let (mut window, _) = open_disk("en", &[("song.musicxml", score(1))]);
    press(&mut window, Modifiers::COMMAND, Key::O);
    click(&mut window, "File");
    click(&mut window, "Export");
    let sound = window.get_by_label_contains("Sound");
    assert!(sound.accesskit_node().is_disabled());
}

#[test]
fn sound_files_hold_the_music() {
    static SOUNDS: &[u8] = include_bytes!("../../melodia-audio/sounds/MuseScore_General_Lite.sf3");
    let disk = Disk::default();
    let song = ("song.musicxml".to_owned(), score(2).into_bytes());
    disk.0.borrow_mut().push(song);
    let mut window = open_with(Setup {
        files: Box::new(disk.clone()),
        sounds: Some(SOUNDS),
        ..setup("en", false)
    });
    press(&mut window, Modifiers::COMMAND, Key::O);
    click(&mut window, "File");
    click(&mut window, "Export");
    window.get_by_label_contains("Sound").click();
    window.run();
    window.get_by_label("song.wav is exported.");
    let (name, sound) = disk.0.borrow_mut().pop().expect("a sound");
    assert_eq!(name, "song.wav");
    assert!(sound.starts_with(b"RIFF"));
    // Eight beats of half a second, and the end of the last note.
    let seconds = sound.len() / 4 / 44_100;
    assert!((4..8).contains(&seconds), "{seconds}");
    assert!(sound[44..].iter().any(|byte| *byte != 0));
}

#[test]
fn file_info_shows_what_the_score_says() {
    let named = score(4).replace(
        "<part-list>",
        "<work><work-title>Été</work-title></work><identification>\
         <creator type='composer'>A. Nonyme</creator></identification><part-list>",
    );
    let (mut window, _) = open_disk("en", &[("song.musicxml", named)]);
    press(&mut window, Modifiers::COMMAND, Key::O);
    click(&mut window, "File");
    window.get_by_label_contains("File Info").click();
    window.run();
    for text in ["Été", "A. Nonyme", "song.musicxml"] {
        window.get_by_label(text);
    }
    // Nothing to say about the lyrics.
    assert!(window.query_by_label("Lyricist").is_none());
    click(&mut window, "Close");
    assert!(window.query_by_label("Composer").is_none());
}

#[test]
fn exports_pages_as_files() {
    let (mut window, disk) = open_disk("en", &[]);
    let score = common::quartet(40).into_bytes();
    let add = ("song.musicxml".to_owned(), score);
    disk.0.borrow_mut().push(add);
    press(&mut window, Modifiers::COMMAND, Key::O);
    click(&mut window, "File");
    click(&mut window, "Export");
    click(&mut window, "PDF…");
    window.get_by_label("song.pdf is exported.");
    let pdf = disk.0.borrow_mut().pop().expect("a PDF");
    assert_eq!(pdf.0, "song.pdf");
    assert!(pdf.1.starts_with(b"%PDF-"));

    let ask = |window: &mut Window, pages: &str| {
        click(window, "File");
        click(window, "Export");
        window.get_by_label_contains("Pictures").click();
        window.run();
        let field = window.get_by(|node| {
            node.role() == Role::TextInput && node.label().as_deref() == Some("Pages")
        });
        field.click();
        window.run();
        type_over(window, pages);
        click(window, "OK");
    };
    // The dialog stays open until the pages exist.
    ask(&mut window, "2-99");
    window.get_by_label_contains("Type pages between 1 and");
    assert_eq!(disk.0.borrow().len(), 1);
    click(&mut window, "Cancel");
    ask(&mut window, "2-3");
    let names: Vec<_> = disk.0.borrow().iter().map(|file| file.0.clone()).collect();
    assert_eq!(names, ["song.musicxml", "song-3.png", "song-2.png"]);
    assert!(disk.0.borrow()[1].1.starts_with(b"\x89PNG"));
    assert_ne!(disk.0.borrow()[1].1, disk.0.borrow()[2].1);
}

/// The printer, the copies and the first measure of each page.
type Print = (String, u16, Vec<usize>);

/// Printers that keep what they get.
#[derive(Clone, Default)]
struct Paper(Rc<RefCell<Vec<Print>>>);

impl Printers for Paper {
    fn list(&self) -> Vec<String> {
        vec!["Laser".to_owned(), "Ink".to_owned()]
    }

    fn set_up(&self, _printer: &str, _page: (melodia_model::Length, melodia_model::Length)) {}

    fn print(&self, name: &str, jobs: Vec<PrintJob>, inbox: Inbox) {
        let first = |page: &melodia_engrave::Page| page.measures.first().map_or(0, |m| m.index);
        for job in jobs {
            let pages = (job.pages)();
            let pages = pages.iter().map(first).collect();
            self.0.borrow_mut().push((job.printer, job.copies, pages));
        }
        inbox.printed(name, Ok(true));
    }
}

#[test]
fn prints_the_chosen_pages() {
    let disk = Disk::default();
    let file = ("song.musicxml".to_owned(), common::quartet(40).into_bytes());
    disk.0.borrow_mut().push(file);
    let paper = Paper::default();
    let mut window = open_with(Setup {
        files: Box::new(disk),
        printers: Some(Box::new(paper.clone())),
        ..setup("en", false)
    });
    press(&mut window, Modifiers::COMMAND, Key::O);
    press(&mut window, Modifiers::COMMAND, Key::P);
    click(&mut window, "OK");
    window.get_by_label("song went to the printer.");
    let all = paper.0.borrow_mut().pop().expect("a print");
    assert_eq!((all.0.as_str(), all.1), ("Laser", 1));
    assert!(all.2.len() > 2);

    press(&mut window, Modifiers::COMMAND, Key::P);
    click(&mut window, "This page");
    click(&mut window, "OK");
    let one = paper.0.borrow_mut().pop().expect("a print");
    assert_eq!(one.2, all.2[..1]);

    // It remembers the choice, so all pages are chosen again.
    press(&mut window, Modifiers::COMMAND, Key::P);
    window
        .get_by_role_and_label(Role::RadioButton, "All pages")
        .click();
    click(&mut window, "Last page first");
    click(&mut window, "OK");
    let reversed = paper.0.borrow_mut().pop().expect("a print");
    assert!(reversed.2.iter().eq(all.2.iter().rev()));
}

/// A disk that is slow to save: it keeps what it was asked for.
#[derive(Clone, Default)]
struct SlowDisk {
    disk: Disk,
    saves: Rc<RefCell<Vec<(String, Inbox)>>>,
}

impl Files for SlowDisk {
    fn choose(&self, kind: &str, extensions: &[&'static str], inbox: Inbox) {
        self.disk.choose(kind, extensions, inbox);
    }

    fn load(&self, path: &str, inbox: Inbox) {
        self.disk.load(path, inbox);
    }

    fn take_dropped(&self, file: egui::DroppedFileHandle, inbox: Inbox) {
        self.disk.take_dropped(file, inbox);
    }

    fn save_as(&self, name: &str, kinds: Vec<Kind>, write: Write, inbox: Inbox) {
        self.save(&format!("{name}.{}", kinds[0].extension), write, inbox);
    }

    fn save(&self, path: &str, _write: Write, inbox: Inbox) {
        self.saves.borrow_mut().push((path.to_owned(), inbox));
    }
}

#[test]
fn a_late_save_leaves_the_next_score_alone() {
    let slow = SlowDisk::default();
    let add = |name: &str| {
        let file = (name.to_owned(), score(4).into_bytes());
        slow.disk.0.borrow_mut().push(file);
    };
    let mut window = open_with(Setup {
        files: Box::new(slow.clone()),
        ..setup("en", false)
    });
    add("first.musicxml");
    press(&mut window, Modifiers::COMMAND, Key::O);
    press(&mut window, Modifiers::COMMAND, Key::S);
    add("second.musicxml");
    press(&mut window, Modifiers::COMMAND, Key::O);

    // The first score is only saved now.
    let (path, inbox) = slow.saves.borrow_mut().remove(0);
    assert_eq!(path, "first.melodia");
    inbox.saved(&path, Some(path.clone()), Ok(Vec::new()));
    window.run();

    // Saving the second one must not replace it.
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert_eq!(slow.saves.borrow()[0].0, "second.melodia");
}

#[test]
fn a_test_build_shows_its_number() {
    let window = open_with(Setup {
        test_build: Some("42"),
        ..setup("en", false)
    });
    window.get_by_label("Test build 42");
}

static SOUNDS: &[u8] = include_bytes!("../../melodia-audio/sounds/MuseScore_General_Lite.sf3");

fn open_with_sounds(language: &str, measures: usize) -> Window {
    let disk = Disk::default();
    disk.0
        .borrow_mut()
        .push(("a.musicxml".to_owned(), score(measures).into_bytes()));
    let mut window = open_with(Setup {
        files: Box::new(disk),
        sounds: Some(SOUNDS),
        ..setup(language, false)
    });
    press(&mut window, Modifiers::COMMAND, Key::O);
    window
}

#[test]
fn play_controls_need_sounds() {
    let window = open("en");
    assert!(window.query_by_label("Play").is_none());
}

#[test]
fn the_music_starts_from_a_chosen_measure() {
    let mut window = open_with_sounds("en", 8);
    let field = |window: &Window| window.get_by_role(Role::SpinButton).value();
    assert_eq!(field(&window).as_deref(), Some("1"));
    window.get_by_role(Role::SpinButton).click();
    window.run();
    type_over(&mut window, "5");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(field(&window).as_deref(), Some("5"));
    window.get_by_label("Beat 1");
    // The arrow keys go one measure further.
    window.get_by_role(Role::SpinButton).focus();
    window.run();
    press(&mut window, Modifiers::NONE, Key::ArrowUp);
    assert_eq!(field(&window).as_deref(), Some("6"));
    window.key_press(Key::Escape);
    window.run();
    click(&mut window, "Back to the start");
    assert_eq!(field(&window).as_deref(), Some("1"));
}

#[test]
fn the_score_goes_where_the_music_is() {
    let mut window = open_with_sounds("en", 200);
    let go_to = |window: &mut Window, measure| {
        window.get_by_role(Role::SpinButton).click();
        window.run();
        type_over(window, measure);
        press(window, Modifiers::NONE, Key::Enter);
        window.run();
    };
    let place = |window: &Window, page| window.get_by_label(page).rect().min;
    let start = place(&window, "Page 1 of 2");
    go_to(&mut window, "200");
    assert_eq!(place(&window, "Page 2 of 2"), start);
    // Someone may look elsewhere while the music stands still.
    press(&mut window, Modifiers::COMMAND, Key::Home);
    assert_eq!(place(&window, "Page 1 of 2"), start);
    go_to(&mut window, "199");
    assert_eq!(place(&window, "Page 2 of 2"), start);
    click(&mut window, "Back to the start");
    assert_eq!(place(&window, "Page 1 of 2"), start);
}

/// Without a sound card the music stops again, and a message says why.
#[test]
fn space_starts_the_music() {
    let mut window = open_with_sounds("fr", 8);
    window.get_by_label("Lecture");
    window.key_press(Key::Space);
    window.step();
    let plays = window.query_by_label("Pause").is_some();
    assert!(plays || window.query_by_label("Fermer").is_some());
}

#[test]
fn space_in_a_field_plays_nothing() {
    let mut window = open_with_sounds("en", 8);
    window.get_by_role(Role::SpinButton).focus();
    window.run();
    window.key_press(Key::Space);
    window.step();
    assert!(window.query_by_label("Pause").is_none());
}

#[test]
fn the_mixer_changes_the_score() {
    let mut window = open_with_sounds("en", 2);
    let volume = |window: &Window| {
        let slider = window.get_by_role_and_label(Role::Slider, "Volume of Flute");
        slider.accesskit_node().numeric_value()
    };
    let is_muted = |window: &Window| {
        let mute = window.get_by_label("Mute Flute").accesskit_node();
        mute.toggled() == Some(egui::accesskit::Toggled::True)
    };
    click(&mut window, "Mixer");
    click(&mut window, "Mute Flute");
    assert!(is_muted(&window));
    let slider = window.get_by_role_and_label(Role::Slider, "Volume of Flute");
    slider.focus();
    window.run();
    window.key_press(Key::ArrowRight);
    window.run();
    assert_eq!(volume(&window), Some(81.0));
    // One undo for a whole drag, which is heard before that.
    let slider = window.get_by_role_and_label(Role::Slider, "Volume of Flute");
    let (start, end) = (slider.rect().left_center(), slider.rect().center());
    window.drag_at(start);
    window.run();
    window.hover_at(end);
    window.run();
    window.drop_at(end);
    window.run();
    assert!(volume(&window) < Some(70.0));
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    window.run();
    assert_eq!(volume(&window), Some(81.0));
    click(&mut window, "Reset the mixer");
    assert_eq!(volume(&window), Some(80.0));
    assert!(!is_muted(&window));
}

#[test]
fn the_metronome_is_remembered() {
    let mut window = open_with_sounds("en", 2);
    click(&mut window, "Metronome");
    click(&mut window, "Click along with the music");
    let count_in = "Count in one measure before playing";
    window.get_by_label(count_in);
    let saved = window.state().as_ref().expect("the app").save();
    let mut window = open_with(Setup {
        saved: Some(saved),
        sounds: Some(SOUNDS),
        ..setup("en", false)
    });
    click(&mut window, "Metronome");
    let is_on = |name| {
        let choice = window.get_by_label(name).accesskit_node().toggled();
        choice == Some(egui::accesskit::Toggled::True)
    };
    assert!(is_on("Click along with the music"));
    assert!(!is_on(count_in));
}

#[test]
fn a_midi_keyboard_wakes_the_window() {
    let keys = Rc::new(RefCell::new(None));
    let kept = keys.clone();
    let mut window = open_with(Setup {
        keyboards: Some(Box::new(move |listener| {
            let (keyboards, played) = Keyboards::by_hand(listener);
            *kept.borrow_mut() = Some(played);
            keyboards
        })),
        ..setup("en", false)
    });
    window.run();
    assert!(!window.ctx.has_requested_repaint());
    keys.borrow_mut().as_mut().unwrap().send(&[0x90, 60, 80]);
    assert!(window.ctx.has_requested_repaint());
}

#[test]
fn the_wizard_makes_a_score() {
    let (mut window, disk) = open_disk("en", &[]);
    press(&mut window, Modifiers::COMMAND, Key::N);
    click(&mut window, "String quartet");
    click(&mut window, "Instruments");
    window.get_by_label("Violin 2");
    click(&mut window, "Titles");
    let title = window.get_by_role_and_label(Role::TextInput, "Title");
    title.click();
    window.run();
    window.event(egui::Event::Text("Été".to_owned()));
    window.run();
    // Enter goes on, and makes the score at the end.
    press(&mut window, Modifiers::NONE, Key::Enter);
    click(&mut window, "Minor");
    window.get_by_role_and_label(Role::ComboBox, "Key").click();
    window.run();
    click(&mut window, "D minor");
    click(&mut window, "Create");
    assert!(window.query_by_label("Create").is_none());

    press(&mut window, Modifiers::COMMAND, Key::S);
    let (name, contents) = disk.0.borrow_mut().pop().expect("a file");
    assert_eq!(name, "Été.melodia");
    let document = melodia_formats::read_melodia(&contents).expect("a score");
    let piece = &document.pieces[0];
    assert_eq!((piece.staves.len(), piece.measures.len()), (4, 32));
    assert_eq!(piece.key_at(piece.staves[0].id, 0).fifths, -1);
}

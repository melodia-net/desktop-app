//! Drives the window by the names a screen reader would hear.

mod common;

use common::{Disk, setup};
use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable},
};
use melodia_app::{App, Setup};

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
    disk.0.borrow_mut().extend_from_slice(files);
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
fn a_test_build_shows_its_number() {
    let window = open_with(Setup {
        test_build: Some("42"),
        ..setup("en", false)
    });
    window.get_by_label("Test build 42");
}

fn open_with_sounds(language: &str, measures: usize) -> Window {
    static SOUNDS: &[u8] = include_bytes!("../../melodia-audio/sounds/MuseScore_General_Lite.sf3");
    let disk = Disk::default();
    disk.0.borrow_mut().push(("a.musicxml", score(measures)));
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
fn instruments_can_be_switched_off() {
    let mut window = open_with_sounds("en", 2);
    click(&mut window, "Instruments");
    click(&mut window, "Flute");
    // The menu stays open for the next one.
    let flute = window.get_by_label("Flute");
    let heard = flute.accesskit_node().toggled();
    assert_eq!(heard, Some(egui::accesskit::Toggled::False));
}

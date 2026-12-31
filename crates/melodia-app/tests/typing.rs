//! Types lyrics and chord symbols into the score in the window.

mod common;

use common::{Disk, setup};
use egui::{Event, Key, Modifiers, Pos2, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use melodia_app::{App, Setup};
use melodia_formats::read_melodia;
use melodia_model::{Document, LyricConnection, LyricPlace, LyricSide};

type Window = Harness<'static, Option<App>>;

/// Opens a score of two measures with a quarter note on each beat.
fn open(language: &str) -> (Window, Disk) {
    let disk = Disk::default();
    let setup = Setup {
        files: Box::new(disk.clone()),
        ..setup(language, false)
    };
    let note = "<note><pitch><step>G</step><octave>4</octave></pitch>\
                <duration>1</duration><type>quarter</type></note>";
    let score = format!(
        "<score-partwise version='4.0'><part-list><score-part id='P1'><part-name>Voice\
         </part-name></score-part></part-list><part id='P1'><measure number='1'><attributes>\
         <divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time>\
         <clef><sign>G</sign><line>2</line></clef></attributes>{notes}</measure>\
         <measure number='2'>{notes}</measure></part></score-partwise>",
        notes = note.repeat(4)
    );
    let name = "song.musicxml".to_owned();
    disk.0.borrow_mut().push((name, score.into_bytes()));
    let builder = Harness::builder().with_size([1200.0, 800.0]);
    let mut window = common::open(builder, setup);
    press(&mut window, Modifiers::COMMAND, Key::O);
    (window, disk)
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run();
}

fn type_in(window: &mut Window, text: &str) {
    for letter in text.chars() {
        window.event(Event::Text(letter.to_string()));
        window.run();
    }
}

fn saved(window: &mut Window, disk: &Disk) -> Document {
    press(window, Modifiers::COMMAND, Key::S);
    let files = disk.0.borrow();
    let (_, contents) = files.last().expect("a file");
    read_melodia(contents).expect("a score")
}

/// The syllables of all lines, with what connects them.
fn words(document: &Document) -> String {
    let entries = document.pieces[0].entries();
    let words = entries.flat_map(|(_, _, entry)| &entry.lyrics);
    let words = words.map(|own| {
        let end = match own.connection {
            LyricConnection::End => "",
            LyricConnection::Hyphen => "-",
            LyricConnection::Extender => "_",
        };
        own.text.to_plain() + end
    });
    words.collect::<Vec<_>>().join(" ")
}

fn chords(document: &Document) -> String {
    let measures = document.pieces[0].measures.iter();
    let all = measures.flat_map(|measure| &measure.chords);
    let all = all.map(|own| melodia_edit::ChordName::from(own).to_string());
    all.collect::<Vec<_>>().join(" ")
}

/// A place in the first measure: over a note, some spaces under the top line.
#[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
fn at(window: &Window, document: &Document, note: usize, spaces: i32) -> Pos2 {
    let page = &melodia_engrave::layout(document)[0];
    let area = &page.measures[0];
    let staff = area.staves[0];
    let x = area.moments[note].1 + staff.space / 2;
    let y = staff.top + staff.space * spaces;
    let paper = window.get_by_label("Page 1 of 1").rect();
    let scale = f64::from(paper.width()) / page.width.to_inches();
    paper.min
        + egui::vec2(
            (x.to_inches() * scale) as f32,
            (y.to_inches() * scale) as f32,
        )
}

fn click_at(window: &mut Window, at: Pos2) {
    window.hover_at(at);
    window.run();
    for pressed in [true, false] {
        window.event(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    window.run();
    window.get_by_role(egui::accesskit::Role::TextInput);
}

fn choose(window: &mut Window, tool: &str) {
    window.get_by_label(tool).click();
    window.run();
}

#[test]
fn a_verse_from_the_first_note_on() {
    let (mut window, disk) = open("en");
    let document = saved(&mut window, &disk);
    choose(&mut window, "Lyrics");
    let first = at(&window, &document, 0, 7);
    click_at(&mut window, first);
    type_in(&mut window, "Al-le-lu-ia, sing  é");
    window.get_by_label("Syllable, verse 1");
    press(&mut window, Modifiers::NONE, Key::ArrowDown);
    window.get_by_label("Syllable, verse 2");
    type_in(&mut window, "end");
    press(&mut window, Modifiers::NONE, Key::Escape);
    let document = saved(&mut window, &disk);
    assert_eq!(words(&document), "Al- le- lu- ia, sing_ é end");

    // Each word is a step back, and the field shows what is left.
    press(&mut window, Modifiers::COMMAND, Key::Z);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    let document = saved(&mut window, &disk);
    assert_eq!(words(&document), "Al- le- lu- ia, sing_");
}

#[test]
fn a_word_is_typed_over_and_taken_away() {
    let (mut window, disk) = open("en");
    let document = saved(&mut window, &disk);
    choose(&mut window, "Lyrics");
    let place = at(&window, &document, 0, 7);
    click_at(&mut window, place);
    type_in(&mut window, "one two three ");
    let document = saved(&mut window, &disk);
    let place = at(&window, &document, 1, 2);
    click_at(&mut window, place);
    type_in(&mut window, "2");
    // The caret goes to the end, and on to the next word.
    press(&mut window, Modifiers::NONE, Key::ArrowRight);
    press(&mut window, Modifiers::NONE, Key::Backspace);
    press(&mut window, Modifiers::NONE, Key::Enter);
    let document = saved(&mut window, &disk);
    assert_eq!(words(&document), "one 2");
}

#[test]
fn words_that_are_pasted_go_under_one_note_each() {
    let (mut window, disk) = open("en");
    let document = saved(&mut window, &disk);
    choose(&mut window, "Lyrics");
    let place = at(&window, &document, 0, 7);
    click_at(&mut window, place);
    window.event(Event::Paste("Frè-re Jac-ques,\ndor-mez-vous".to_owned()));
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::Space);
    type_in(&mut window, "oh");
    let document = saved(&mut window, &disk);
    assert_eq!(
        words(&document),
        "Frè- re Jac- ques, dor- mez- vous\u{A0}oh"
    );
}

#[test]
fn chords_from_beat_to_beat() {
    let (mut window, disk) = open("en");
    let document = saved(&mut window, &disk);
    choose(&mut window, "Chord");
    let place = at(&window, &document, 0, -2);
    click_at(&mut window, place);
    type_in(&mut window, "C a-7 Dm7/G what ");
    // That is no chord, so the field stays.
    window.get_by_label_contains("A chord symbol starts with a letter");
    window.get_by_label("Chord symbol");
    press(&mut window, Modifiers::COMMAND, Key::A);
    type_in(&mut window, "G:0");
    press(&mut window, Modifiers::NONE, Key::ArrowDown);
    press(&mut window, Modifiers::NONE, Key::Enter);
    press(&mut window, Modifiers::NONE, Key::Tab);
    type_in(&mut window, "C:3");
    press(&mut window, Modifiers::NONE, Key::Enter);
    let document = saved(&mut window, &disk);
    assert_eq!(chords(&document), "C A-7 Dm7/G G7 Cmaj7");

    // Escape forgets a chord that is half typed.
    let place = at(&window, &document, 1, -2);
    click_at(&mut window, place);
    type_in(&mut window, "F");
    press(&mut window, Modifiers::NONE, Key::Escape);
    let document = saved(&mut window, &disk);
    assert_eq!(chords(&document), "C A-7 Dm7/G G7 Cmaj7");
}

fn choose_in_menu(window: &mut Window, item: &str) {
    let menu = window.get_all_by_label("Lyrics").next().expect("a menu");
    menu.click();
    window.run();
    window.get_by_label(item).click();
    window.run();
}

fn click_with(window: &mut Window, at: Pos2, modifiers: Modifiers) {
    window.hover_at(at);
    window.run();
    for pressed in [true, false] {
        let event = Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        };
        window.event_modifiers(event, modifiers);
    }
    window.run();
}

#[test]
fn words_of_the_lyrics_window_go_where_someone_clicks() {
    let (mut window, disk) = open("en");
    let document = saved(&mut window, &disk);
    choose(&mut window, "Lyrics");
    choose_in_menu(&mut window, "Lyrics Window");
    window.get_by_label("Words of verse 1").click();
    window.run();
    type_in(&mut window, "Glo-ri-a in ex");
    window.get_by_label("5 syllables without a note");
    window.get_by_label("Click Assignment").click();
    window.run();
    let place = at(&window, &document, 0, 7);
    click_with(&mut window, place, Modifiers::NONE);
    window.get_by_label("4 syllables without a note");
    let place = at(&window, &document, 1, 7);
    click_with(&mut window, place, Modifiers::COMMAND);
    let document = saved(&mut window, &disk);
    assert_eq!(words(&document), "Glo- ri- a in ex");
    click_with(&mut window, place, Modifiers::NONE);
    window.get_by_label_contains("No word is left");

    // The window shows what the score says, also after undo.
    press(&mut window, Modifiers::COMMAND, Key::Z);
    window.get_by_label("4 syllables without a note");
    press(&mut window, Modifiers::COMMAND, Key::Y);

    // Typing in the score shows in the window, and the other way round.
    window.get_by_label("Click Assignment").click();
    window.run();
    let place = at(&window, &document, 0, 7);
    click_with(&mut window, place, Modifiers::NONE);
    type_in(&mut window, "Hal-");
    let field = window.get_by_label("Words of verse 1");
    assert_eq!(field.value().as_deref(), Some("Hal-ri-a in ex"));
    choose_in_menu(&mut window, "Move Words Right from Here");
    let document = saved(&mut window, &disk);
    assert_eq!(words(&document), "Hal- ri- a in ex");
    let area = &melodia_engrave::layout(&document)[0].measures[0];
    assert_eq!(area.staves.len(), 1);
    let entries = document.pieces[0].entries();
    let bare = entries.map(|(_, _, entry)| entry.lyrics.is_empty());
    let bare: Vec<_> = bare.take(3).collect();
    assert_eq!(bare, [false, true, false]);
}

#[test]
fn a_syllable_gets_a_number_and_a_place() {
    let (mut window, disk) = open("en");
    let document = saved(&mut window, &disk);
    choose(&mut window, "Lyrics");
    let place = at(&window, &document, 1, 7);
    click_at(&mut window, place);
    type_in(&mut window, "Glo");
    let shift = Modifiers::COMMAND | Modifiers::SHIFT;
    press(&mut window, Modifiers::COMMAND, Key::OpenBracket);
    press(&mut window, shift, Key::CloseBracket);
    choose_in_menu(&mut window, "Include Lyric Number");
    let document = saved(&mut window, &disk);
    let mut entries = document.pieces[0].entries();
    let own = entries.find_map(|(_, _, entry)| entry.lyrics.first());
    let own = own.expect("a syllable");
    let place = LyricPlace {
        note: LyricSide::Right,
        text: LyricSide::Left,
    };
    assert_eq!(own.text.to_plain(), "Glo");
    assert_eq!((own.numbered, own.place), (true, Some(place)));

    choose_in_menu(&mut window, "Usual Place");
    let menu = window.get_all_by_label("Lyrics").next().expect("a menu");
    menu.click();
    window.run();
    window.get_by_label_contains("Auto-Number").click();
    window.run();
    window.get_by_label("Verses").click();
    window.run();
    let document = saved(&mut window, &disk);
    assert!(document.styles.lyrics.number_verses);
}

#[test]
fn lyrics_are_lowered_in_their_window() {
    let (mut window, disk) = open("en");
    let score = saved(&mut window, &disk);
    choose(&mut window, "Lyrics");
    let place = at(&window, &score, 1, 7);
    click_at(&mut window, place);
    type_in(&mut window, "la ");
    choose_in_menu(&mut window, "Lyrics Window");
    for (name, spaces) in [
        ("Everywhere", "1"),
        ("On this staff", "2"),
        ("In this system", "-0.5"),
    ] {
        window.get_by_role_and_label(Role::SpinButton, name).click();
        window.run();
        type_in(&mut window, spaces);
        press(&mut window, Modifiers::NONE, Key::Enter);
    }
    let score = saved(&mut window, &disk);
    let staff = &score.pieces[0].staves[0];
    let mut systems = score.layouts[0].pieces.values();
    let systems = systems.next().map(|own| own.systems.values());
    let mut systems = systems.expect("a system");
    let here = systems.find_map(|own| own.staves.get(&staff.id));
    let space = melodia_model::Length::from_evpu(24);
    let found = (score.styles.lyrics.lower, staff.lower_lyrics);
    assert_eq!(found, (space, space * 2));
    assert_eq!(here.expect("a staff").lower_lyrics, -space / 2);
}

#[test]
fn playback_can_leave_out_the_chord_symbols() {
    let (mut window, disk) = open("en");
    choose(&mut window, "Chord");
    let toggle = |window: &mut Window| {
        let menu = window.get_all_by_label("Chord").next();
        menu.expect("a menu").click();
        window.run();
        choose(window, "Play Chord Symbols");
    };
    toggle(&mut window);
    assert!(saved(&mut window, &disk).pieces[0].silent_chords);
    toggle(&mut window);
    assert!(!saved(&mut window, &disk).pieces[0].silent_chords);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert!(saved(&mut window, &disk).pieces[0].silent_chords);
}

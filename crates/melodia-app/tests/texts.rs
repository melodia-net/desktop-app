//! Writes, changes and moves texts on the pages in the window.

mod common;

use common::{Disk, setup};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use melodia_app::{App, Setup};
use melodia_formats::read_melodia;
use melodia_model::{
    Document, Element, Insert, Length, LineSide, PageSide, PageText, Text, TextContent,
};

type Window = Harness<'static, Option<App>>;

/// Opens a score of one measure with a title, for the Text tool.
fn open(language: &str) -> (Window, Disk) {
    let disk = Disk::default();
    let setup = Setup {
        files: Box::new(disk.clone()),
        ..setup(language, false)
    };
    let score = "<score-partwise version='4.0'><work><work-title>Romance</work-title></work>\
         <part-list><score-part id='P1'><part-name>Voice</part-name></score-part></part-list>\
         <part id='P1'><measure number='1'><attributes><divisions>1</divisions>\
         <time><beats>4</beats><beat-type>4</beat-type></time></attributes>\
         <note><rest/><duration>4</duration></note></measure></part></score-partwise>";
    let name = "song.musicxml".to_owned();
    disk.0.borrow_mut().push((name, score.into()));
    let builder = Harness::builder().with_size([1200.0, 1000.0]);
    // Quick enough for double-clicks.
    let builder = builder.with_step_dt(0.02).with_max_steps(100);
    let mut window = common::open(builder, setup);
    press(&mut window, Modifiers::COMMAND, Key::O);
    let tool = if language == "fr" { "Texte" } else { "Text" };
    window.get_by_label(tool).click();
    window.run();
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

fn button(window: &mut Window, at: Pos2, pressed: bool) {
    window.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

fn click(window: &mut Window, at: Pos2, count: usize) {
    window.hover_at(at);
    // Clicks on buttons a moment ago must not count.
    window.run_steps(30);
    for _ in 0..count {
        button(window, at, true);
        button(window, at, false);
    }
    window.run();
}

/// Where something in parts of the page's size is in the window.
fn on_page(window: &Window, x: f32, y: f32) -> Pos2 {
    let paper = window.get_by_label("Page 1 of 1").rect();
    paper.min + vec2(paper.width() * x, paper.height() * y)
}

/// The middle of a text on the first page.
#[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
fn middle_of(window: &Window, document: &Document, text: &PageText) -> Pos2 {
    let page = &melodia_engrave::layout(document)[0];
    let mut own = page.instructions.iter().filter_map(|instruction| {
        let is_own = instruction.element == Some(Element::Mark(text.id));
        let melodia_engrave::Shape::Glyphs(run) = &instruction.shape else {
            return None;
        };
        is_own.then_some(run)
    });
    let run = own.next().expect("letters");
    let at = run.glyphs[run.glyphs.len() / 2].at;
    let part = |at: Length, of: Length| (at.to_inches() / of.to_inches()) as f32;
    on_page(
        window,
        part(at.x, page.width),
        part(at.y - run.size / 4, page.height),
    )
}

fn choose(window: &mut Window, names: [&str; 2]) {
    let menu = window.get_all_by_label("Text").next();
    menu.expect("a menu").click();
    window.run();
    let [menu, item] = names;
    window.get_by_label_contains(menu).click();
    window.run();
    window.get_by_label_contains(item).click();
    window.run();
}

fn last(document: &Document) -> &PageText {
    document.layouts[0].texts.last().expect("a text")
}

#[test]
fn a_new_text_has_words_in_its_own_styles() {
    let (mut window, disk) = open("en");
    let at = on_page(&window, 0.3, 0.6);
    click(&mut window, at, 2);
    type_in(&mut window, "For ");
    let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    press(&mut window, ctrl_shift, Key::B);
    type_in(&mut window, "Clara");
    press(&mut window, Modifiers::NONE, Key::Enter);
    press(&mut window, ctrl_shift, Key::P);
    press(&mut window, Modifiers::COMMAND, Key::Quote);
    press(&mut window, Modifiers::NONE, Key::Escape);
    let document = saved(&mut window, &disk);
    let text = last(&document);
    assert_eq!(text.text.to_plain(), "For Clara\n");
    let [first, second, number] = text.text.runs.as_slice() else {
        panic!("{:?}", text.text);
    };
    assert_eq!((first.style.bold, second.style.bold), (None, Some(true)));
    assert_eq!(number.content, TextContent::Insert(Insert::PageNumber));
    assert_eq!(text.lines, Some(LineSide::Centre));
    assert_eq!((text.first_page, text.last_page), (1, Some(1)));

    // It stands where the click was.
    let there = middle_of(&window, &document, text);
    assert!((there.y - at.y).abs() < 6.0, "{there} is not near {at}");

    press(&mut window, Modifiers::COMMAND, Key::Z);
    let document = saved(&mut window, &disk);
    assert_ne!(last(&document).text.to_plain(), "For Clara\n");
}

#[test]
fn a_text_says_the_day_and_the_file() {
    let (mut window, disk) = open("en");
    let at = on_page(&window, 0.3, 0.6);
    click(&mut window, at, 2);
    type_in(&mut window, "Printed on ");
    choose(&mut window, ["Inserts", "Date"]);
    press(&mut window, Modifiers::NONE, Key::Escape);
    let document = saved(&mut window, &disk);
    let runs = &last(&document).text.runs;
    assert_eq!(runs[1].content, TextContent::Insert(Insert::Date));
}

#[test]
fn writing_over_the_title_changes_the_title_of_the_score() {
    let (mut window, disk) = open("en");
    let document = saved(&mut window, &disk);
    let title = document.layouts[0].texts[0].clone();
    assert_eq!(title.text, Text::insert(Insert::Title));
    let at = middle_of(&window, &document, &title);
    click(&mut window, at, 2);
    type_in(&mut window, "Nocturne");
    // A click elsewhere ends writing.
    let elsewhere = on_page(&window, 0.5, 0.8);
    click(&mut window, elsewhere, 1);
    let document = saved(&mut window, &disk);
    assert_eq!(document.pieces[0].info.title, "Nocturne");
    assert_eq!(document.layouts[0].texts[0], title);
}

#[test]
fn a_text_moves_changes_and_goes() {
    let (mut window, disk) = open("en");
    let document = saved(&mut window, &disk);
    let title = document.layouts[0].texts[0].clone();
    let from = middle_of(&window, &document, &title);
    window.hover_at(from);
    window.run();
    button(&mut window, from, true);
    window.run_steps(3);
    for step in [vec2(20.0, 10.0), vec2(60.0, 30.0)] {
        window.hover_at(from + step);
        window.run_steps(3);
    }
    button(&mut window, from + vec2(60.0, 30.0), false);
    window.run();
    let moved = saved(&mut window, &disk);
    let text = &moved.layouts[0].texts[0];
    let there = middle_of(&window, &moved, text);
    assert!((there - from - vec2(60.0, 30.0)).length() < 2.0, "{there}");

    press(&mut window, Modifiers::NONE, Key::ArrowDown);
    choose(&mut window, ["Style", "Italic"]);
    choose(&mut window, ["Place on the Page", "Right Margin"]);
    choose(&mut window, ["Pages", "All Pages"]);
    let changed = saved(&mut window, &disk);
    let new = &changed.layouts[0].texts[0];
    assert_eq!(new.offset.y - text.offset.y, Length::from_evpu(4));
    assert_eq!((new.side, new.last_page), (PageSide::Right, None));
    assert_eq!(new.text.runs[0].style.italic, Some(true));

    press(&mut window, Modifiers::NONE, Key::Delete);
    let without = saved(&mut window, &disk);
    assert!(
        without.layouts[0]
            .texts
            .iter()
            .all(|own| own.id != title.id)
    );
    for _ in 0..6 {
        press(&mut window, Modifiers::COMMAND, Key::Z);
    }
    assert_eq!(saved(&mut window, &disk).layouts, document.layouts);
}

#[test]
fn a_text_can_be_written_with_keys_alone() {
    let (mut window, disk) = open("fr");
    let menu = window.get_all_by_label("Texte").next();
    menu.expect("a menu").click();
    window.run();
    window.get_by_label("Nouveau texte").click();
    window.run();
    window.get_by_label("Texte sur la page");
    type_in(&mut window, "À Clara");
    let document = saved(&mut window, &disk);
    assert_eq!(last(&document).text, Text::plain("À Clara"));
}

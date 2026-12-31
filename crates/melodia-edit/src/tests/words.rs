//! Typing lyrics and chord symbols into the score.

use melodia_model::{LyricConnection, LyricLine};

use super::*;

pub(super) const VERSE: LyricLine = LyricLine::Verse(1);

/// The words of a line, each at its note: `-` after a hyphen, `_` after a word
/// that is held, `|` where such a line ends, and `.` without a syllable.
pub(super) fn sung(editor: &Editor, line: LyricLine) -> String {
    let piece = &editor.document().pieces[0];
    let entries = piece.entries().map(|(_, _, entry)| {
        let Some(own) = entry.lyrics.iter().find(|own| own.line == line) else {
            return ".".to_owned();
        };
        let text = own.text.to_plain();
        match own.connection {
            _ if text.is_empty() => "|".to_owned(),
            LyricConnection::End => text,
            LyricConnection::Hyphen => text + "-",
            LyricConnection::Extender => text + "_",
        }
    });
    entries.collect::<Vec<_>>().join(" ")
}

/// Types words from the first note on. Every space and hyphen goes on.
pub(super) fn sing(editor: &mut Editor, words: &str) -> LyricTyping {
    let entry = entry_at(editor, 0, 0);
    let mut typing = LyricTyping::start(editor.document(), entry, VERSE).unwrap();
    type_on(editor, &mut typing, words);
    typing
}

fn type_on(editor: &mut Editor, typing: &mut LyricTyping, words: &str) {
    let mut word = String::new();
    for letter in words.chars() {
        let go = match letter {
            ' ' => Go::Next,
            '-' => Go::Hyphen,
            letter => {
                word.push(letter);
                continue;
            }
        };
        typing.leave(editor, &word, go).unwrap();
        word.clear();
    }
    typing.leave(editor, &word, Go::Stay).unwrap();
}

#[test]
fn spaces_and_hyphens_go_from_note_to_note() {
    let mut editor = score("C4:4 -:4 D4:4 E4:4");
    write(&mut editor, 1, "F4:2 G4:2");
    sing(&mut editor, "Al-le-lu-ia, sing");
    assert_eq!(sung(&editor, VERSE), "Al- . le- lu- ia, sing");
    let steps = editor.undo_steps().len();
    editor.undo();
    assert_eq!(sung(&editor, VERSE), "Al- . le- lu- ia, .");
    assert_eq!(editor.undo_steps().len(), steps - 1);
}

#[test]
fn a_word_is_held_as_long_as_someone_presses_space() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    sing(&mut editor, "Oh   yes");
    assert_eq!(sung(&editor, VERSE), "Oh_ . . yes");

    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    sing(&mut editor, "Oh  ");
    // The line ends where typing did.
    assert_eq!(sung(&editor, VERSE), "Oh_ . | .");
    // Going on from there takes the end away again.
    let entry = entry_at(&editor, 0, 2);
    let mut typing = LyricTyping::start(editor.document(), entry, VERSE).unwrap();
    type_on(&mut editor, &mut typing, " yes");
    assert_eq!(sung(&editor, VERSE), "Oh_ . . yes");

    // Saving in between ends the line, and going on moves the end along.
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    let mut typing = sing(&mut editor, "Oh ");
    typing.leave(&mut editor, "", Go::Next).unwrap();
    assert_eq!(sung(&editor, VERSE), "Oh_ . . .");
    typing.leave(&mut editor, "", Go::Stay).unwrap();
    assert_eq!(sung(&editor, VERSE), "Oh_ . | .");
    typing.leave(&mut editor, "", Go::Next).unwrap();
    typing.leave(&mut editor, "", Go::Stay).unwrap();
    assert_eq!(sung(&editor, VERSE), "Oh_ . . |");
}

#[test]
fn a_hyphen_reaches_over_several_notes() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    sing(&mut editor, "Glo---ri");
    assert_eq!(sung(&editor, VERSE), "Glo- . . ri");
}

#[test]
fn a_word_that_is_only_looked_at_stays_as_it_is() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    sing(&mut editor, "Oh  sweet joy");
    let steps = editor.undo_steps().len();
    let entry = entry_at(&editor, 0, 1);
    let mut typing = LyricTyping::start(editor.document(), entry, VERSE).unwrap();
    for go in [Go::Right, Go::Left, Go::Left, Go::Right, Go::Stay] {
        let text = typing.text(editor.document());
        assert_eq!(typing.leave(&mut editor, &text, go), Ok(None));
    }
    assert_eq!(sung(&editor, VERSE), "Oh_ . sweet joy");
    assert_eq!(editor.undo_steps().len(), steps);
}

#[test]
fn a_syllable_where_a_word_was_held_shortens_it() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    sing(&mut editor, "Oh  sweet joy");
    let entry = entry_at(&editor, 0, 1);
    let mut typing = LyricTyping::start(editor.document(), entry, VERSE).unwrap();
    typing.leave(&mut editor, "my", Go::Stay).unwrap();
    assert_eq!(sung(&editor, VERSE), "Oh my sweet joy");
}

#[test]
fn tied_notes_are_sung_as_one() {
    let mut editor = score("C4:4 C4:4 D4:4 E4:4");
    edit_note(&mut editor, 0, NoteEdit::Tie(Some(Tie::default()))).unwrap();
    let second = entry_at(&editor, 0, 1);
    assert_eq!(LyricTyping::start(editor.document(), second, VERSE), None);
    sing(&mut editor, "Long note");
    assert_eq!(sung(&editor, VERSE), "Long_ . note .");

    let mut editor = score("C4:4 C4:4 D4:4 E4:4");
    edit_note(&mut editor, 0, NoteEdit::Tie(Some(Tie::default()))).unwrap();
    sing(&mut editor, "Long");
    assert_eq!(sung(&editor, VERSE), "Long_ . | .");
}

#[test]
fn verses_are_apart() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    let mut typing = sing(&mut editor, "one two");
    assert_eq!(typing.text(editor.document()), "two");
    typing.leave(&mut editor, "two", Go::LineDown).unwrap();
    assert_eq!(typing.line(), LyricLine::Verse(2));
    typing.leave(&mut editor, "deux", Go::LineUp).unwrap();
    assert_eq!(typing.text(editor.document()), "two");
    // There is none before the first.
    typing.leave(&mut editor, "", Go::LineUp).unwrap();
    assert_eq!(typing.line(), VERSE);
    assert_eq!(sung(&editor, VERSE), "one . . .");
    assert_eq!(sung(&editor, LyricLine::Verse(2)), ". deux . .");
}

#[test]
fn chords_are_read_as_finale_reads_them() {
    let all = [
        ("C", "C"),
        ("am7", "Am7"),
        ("bb", "Bb"),
        ("Bbmaj7", "Bbmaj7"),
        ("F#m7(b5)", "F#m7(b5)"),
        ("G,b9", "G,b9"),
        ("D/f#", "D/F#"),
        ("C6/9", "C6/9"),
        ("C6/9/E", "C6/9/E"),
        ("Bo7", "B°7"),
        ("B%7", "Bø7"),
        ("n.c.", "N.C."),
        ("E♭", "Eb"),
    ];
    for (typed, wanted) in all {
        assert_eq!(ChordName::read(typed).unwrap().to_string(), wanted);
        assert_eq!(ChordName::read(wanted).unwrap().to_string(), wanted);
    }
    for typed in ["", "H", "7", "é"] {
        assert_eq!(ChordName::read(typed), None, "{typed}");
    }
}

fn chords(editor: &Editor) -> String {
    let measures = editor.document().pieces[0].measures.iter();
    let all = measures.flat_map(|measure| &measure.chords);
    all.map(|own| format!("{}@{}", ChordName::from(own), own.at.to_f64()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn over(editor: &Editor, at: Fraction) -> ChordTyping {
    let place = place(editor, 0, at);
    let spot = ChordSpot {
        staff: place.staff,
        measure: place.measure,
        at,
    };
    ChordTyping::start(editor.document(), spot).unwrap()
}

#[test]
fn chords_go_from_note_or_beat_to_the_next() {
    let mut editor = score("C4:2 D4:8 E4:8 F4:4");
    let mut typing = over(&editor, Fraction::ZERO);
    for typed in ["C", "Am", "F", "", "G7"] {
        typing.leave(&mut editor, typed, Go::Next).unwrap();
    }
    assert_eq!(chords(&editor), "C@0 Am@0.25 F@0.5 G7@0.75");
    typing.leave(&mut editor, "C", Go::PreviousMeasure).unwrap();
    assert_eq!(typing.text(editor.document()), "C");
    typing.leave(&mut editor, "Cmaj7", Go::NextMeasure).unwrap();
    typing.leave(&mut editor, "", Go::Left).unwrap();
    assert_eq!(typing.text(editor.document()), "G7");
    typing.leave(&mut editor, "", Go::Left).unwrap();
    assert_eq!(chords(&editor), "Cmaj7@0 Am@0.25 F@0.5");
    let result = typing.leave(&mut editor, "what", Go::Next);
    assert_eq!(result, Err(Refusal::NotPossible));
}

#[test]
fn chords_are_typed_as_a_transposing_instrument_reads_them() {
    let mut document = Document::with_instrument("Clarinet", &[Clef::TREBLE], 1);
    document.pieces[0].instruments[0].transposition = Interval {
        steps: 1,
        semitones: 2,
    };
    let mut editor = Editor::new(document);
    let mut typing = over(&editor, Fraction::ZERO);
    typing.leave(&mut editor, "D/F#", Go::Stay).unwrap();
    assert_eq!(chords(&editor), "C/E@0");
    assert_eq!(typing.text(editor.document()), "D/F#");
    assert_eq!(typing.leave(&mut editor, "D/F#", Go::Stay), Ok(None));
}

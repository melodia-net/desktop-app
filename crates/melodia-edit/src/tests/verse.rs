//! Whole lines of lyrics, as in the Lyrics window.

use melodia_model::{LyricLine, StaffId};

use super::words::{VERSE, sing, sung};
use super::*;
use crate::{LyricVoice, verse_text};

fn voice(editor: &Editor) -> LyricVoice {
    LyricVoice::first(editor.document().pieces[0].staves[0].id)
}

fn text(editor: &Editor) -> String {
    verse_text(editor.document(), voice(editor), VERSE)
}

fn run(editor: &mut Editor, edit: WordEdit) -> Result<Done, Refusal> {
    editor.run(&Command::Words(edit))
}

fn write_text(editor: &mut Editor, text: &str) {
    let edit = WordEdit::Verse {
        voice: voice(editor),
        line: VERSE,
        text: text.to_owned(),
    };
    run(editor, edit).unwrap();
}

fn assign(editor: &mut Editor, note: usize, all: bool) -> Result<Done, Refusal> {
    let edit = WordEdit::Assign {
        entry: entry_at(editor, 0, note),
        line: VERSE,
        all,
        from: voice(editor),
    };
    run(editor, edit)
}

fn shift(editor: &mut Editor, note: usize, later: bool, to_gap: bool) {
    let edit = WordEdit::Shift {
        entry: entry_at(editor, 0, note),
        line: VERSE,
        later,
        to_gap,
    };
    run(editor, edit).unwrap();
}

#[test]
fn words_wait_until_someone_gives_them_a_note() {
    let mut editor = score("C4:4 -:4 D4:8 E4:8 F4:4");
    write_text(&mut editor, "Al-le-\nlu ia");
    assert_eq!(sung(&editor, VERSE), ". . . . .");
    assert_eq!(text(&editor), "Al-le-\nlu ia");
    assert_eq!(assign(&mut editor, 1, false), Err(Refusal::NotPossible));
    assign(&mut editor, 0, false).unwrap();
    assert_eq!(sung(&editor, VERSE), "Al- . . . .");
    assert_eq!(text(&editor), "Al-le-\nlu ia");
    assign(&mut editor, 2, true).unwrap();
    assert_eq!(sung(&editor, VERSE), "Al- . le- lu ia");
    assert_eq!(assign(&mut editor, 0, false), Err(Refusal::NothingToDo));
    editor.undo();
    editor.undo();
    editor.undo();
    assert_eq!(text(&editor), "");
}

#[test]
fn a_word_is_held_over_notes_that_are_left_out() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    write_text(&mut editor, "Oh yes");
    assign(&mut editor, 0, false).unwrap();
    assign(&mut editor, 2, false).unwrap();
    assert_eq!(sung(&editor, VERSE), "Oh_ . yes .");
    // The line itself ends at a rest.
    let mut editor = score("C4:4 D4:4 -:4 F4:4");
    write_text(&mut editor, "Oh yes");
    assign(&mut editor, 0, false).unwrap();
    assign(&mut editor, 3, false).unwrap();
    assert_eq!(sung(&editor, VERSE), "Oh_ . . yes");
}

#[test]
fn writing_in_the_text_moves_the_words_that_follow() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    sing(&mut editor, "one two three");
    write_text(&mut editor, "one and two three");
    assert_eq!(sung(&editor, VERSE), "one and two .");
    assert_eq!(text(&editor), "one and two three");
    assign(&mut editor, 3, false).unwrap();
    assert_eq!(sung(&editor, VERSE), "one and two three");
    write_text(&mut editor, "one two-three");
    assert_eq!(sung(&editor, VERSE), "one two- three .");
}

#[test]
fn a_hard_space_and_hyphen_stay_in_their_syllable() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    write_text(&mut editor, "do\u{A0}it well\u{2011}known");
    assign(&mut editor, 0, true).unwrap();
    assert_eq!(sung(&editor, VERSE), "do\u{A0}it well-known . .");
    assert_eq!(text(&editor), "do\u{A0}it well\u{2011}known");
}

#[test]
fn words_move_by_one_note() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    sing(&mut editor, "one two three");
    shift(&mut editor, 1, true, false);
    assert_eq!(sung(&editor, VERSE), "one . two three");
    shift(&mut editor, 0, true, true);
    assert_eq!(sung(&editor, VERSE), ". one two three");
    // What has no note left waits.
    shift(&mut editor, 2, true, false);
    assert_eq!(sung(&editor, VERSE), ". one . two");
    assert_eq!(text(&editor), "one two three");
    shift(&mut editor, 0, false, true);
    assert_eq!(sung(&editor, VERSE), "one . . two");
    shift(&mut editor, 2, false, false);
    assert_eq!(sung(&editor, VERSE), "one . two .");
}

#[test]
fn another_staff_gets_the_same_words() {
    let document = Document::with_instrument("Choir", &[Clef::TREBLE, Clef::BASS], 1);
    let staves: Vec<StaffId> = document.pieces[0].staves.iter().map(|own| own.id).collect();
    let measure = document.pieces[0].measures[0].id;
    let mut editor = Editor::new(document);
    for (staff, count, value) in [
        (staves[0], 4, NoteValue::Quarter),
        (staves[1], 2, NoteValue::Half),
    ] {
        let mut at = Fraction::ZERO;
        for _ in 0..count {
            let pitch = Pitch::new(Step::C, Alteration::NATURAL, 4);
            let entry = NewEntry::notes(value, &[pitch]);
            let place = Place::new(staff, measure, at);
            at += entry.duration.length();
            editor.run(&Command::Enter { place, entry }).unwrap();
        }
    }
    let (from, to) = (LyricVoice::first(staves[0]), LyricVoice::first(staves[1]));
    sing(&mut editor, "a-ve Ma-ri");
    let line = VERSE;
    run(&mut editor, WordEdit::Clone { from, to, line }).unwrap();
    assert_eq!(verse_text(editor.document(), to, VERSE), "a-Ma-");
    editor.undo();

    // Clicking its notes gives it all of the words too.
    let lower = &editor.document().pieces[0].measures[0].music[&staves[1]];
    let entry = lower.layers[0].first[0].id;
    let all = true;
    let edit = WordEdit::Assign {
        entry,
        line,
        all,
        from,
    };
    run(&mut editor, edit).unwrap();
    assert_eq!(verse_text(editor.document(), to, VERSE), "a-ve Ma-ri");
    assert_eq!(verse_text(editor.document(), from, LyricLine::Verse(2)), "");
}

#[test]
fn typing_in_the_text_is_one_step() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    let mut state = None;
    let saved = editor.state();
    editor.saved(saved);
    for text in ["L", "La", "La-"] {
        let edit = WordEdit::Verse {
            voice: voice(&editor),
            line: VERSE,
            text: text.to_owned(),
        };
        editor.run_on(&Command::Words(edit), state).unwrap();
        state = Some(editor.state());
    }
    editor.saved(state.unwrap());
    let edit = WordEdit::Verse {
        voice: voice(&editor),
        line: VERSE,
        text: "La-la".to_owned(),
    };
    editor.run_on(&Command::Words(edit), state).unwrap();
    assert!(editor.has_unsaved_changes());
    editor.undo();
    assert_eq!(text(&editor), "");
}

use melodia_model::NoteValue::N16th;

use super::*;
use SpeedyStroke::{
    AddNote, Change, Delete, First, Length, Move, Next, NextMeasure, Previous, PreviousMeasure,
    RemoveNote, Rest, Voice,
};

/// Writes with a new frame on an empty score.
fn speedy() -> (Editor, SpeedyEntry) {
    let editor = score("");
    let mut speedy = SpeedyEntry::default();
    speedy.start(&editor);
    (editor, speedy)
}

fn press(editor: &mut Editor, speedy: &mut SpeedyEntry, strokes: &[SpeedyStroke]) {
    for stroke in strokes {
        speedy.press(editor, *stroke).unwrap();
        check_order(editor.document());
    }
}

fn at(editor: &Editor, speedy: &SpeedyEntry) -> (usize, Fraction) {
    let frame = speedy.frame().unwrap();
    let piece = &editor.document().pieces[0];
    (piece.measure_index(frame.measure).unwrap(), frame.at)
}

#[test]
fn numbers_write_at_the_crossbar_and_go_on() {
    let (mut editor, mut speedy) = speedy();
    let all = [
        Length(Quarter),
        Move(1),
        Length(Quarter),
        Move(2),
        Length(Half),
        Move(-3),
        Length(Whole),
    ];
    press(&mut editor, &mut speedy, &all);
    assert_eq!(show(&editor, 0), "B4:4 C5:4 E5:2");
    assert_eq!(show(&editor, 1), "B4:1");
    assert_eq!(at(&editor, &speedy), (2, Fraction::ZERO));
    // The end of the piece moves along.
    press(&mut editor, &mut speedy, &[Length(Whole), Length(Whole)]);
    assert_eq!(editor.document().pieces[0].measures.len(), 5);
    editor.undo();
    speedy.refresh(&editor);
    assert_eq!(editor.document().pieces[0].measures.len(), 4);
    assert_eq!(at(&editor, &speedy), (3, Fraction::ZERO));
}

#[test]
fn numbers_change_the_entry_at_the_bar() {
    let (mut editor, mut speedy) = speedy();
    press(
        &mut editor,
        &mut speedy,
        &[Length(Quarter), Length(Quarter)],
    );
    let changes = [First, Length(Eighth), Length(Half), Length(Eighth)];
    press(&mut editor, &mut speedy, &changes);
    assert_eq!(show(&editor, 0), "B4:8 B4:2 B4:8");
    press(&mut editor, &mut speedy, &[Previous, Rest(Quarter)]);
    assert_eq!(show(&editor, 0), "B4:8 B4:2 -:4");
    // There is no room for more.
    press(&mut editor, &mut speedy, &[First]);
    let refused = speedy.press(&mut editor, Length(Whole));
    assert_eq!(refused, Err(Refusal::TooLong));
    press(&mut editor, &mut speedy, &[NextMeasure, PreviousMeasure]);
    assert_eq!(show(&editor, 0), "B4:8 B4:2 -:4 -:8");
}

#[test]
fn chords_grow_and_shrink_at_the_crossbar() {
    let (mut editor, mut speedy) = speedy();
    let chord = [Length(Quarter), Move(2), AddNote, Move(2), AddNote];
    press(&mut editor, &mut speedy, &chord);
    assert_eq!(show(&editor, 0), "B4+D5+F5:4");
    press(&mut editor, &mut speedy, &[Move(-2), RemoveNote]);
    assert_eq!(show(&editor, 0), "B4+F5:4");
    // A dot and a tie go to what was just written.
    let more = [Change(Stroke::Dot), Change(Stroke::Tie)];
    press(&mut editor, &mut speedy, &more);
    assert_eq!(show(&editor, 0), "B4+F5:4._");
    press(&mut editor, &mut speedy, &[Previous, Move(-4), RemoveNote]);
    assert_eq!(show(&editor, 0), "F5:4._");
    press(&mut editor, &mut speedy, &[RemoveNote]);
    assert_eq!(show(&editor, 0), "-:4.");
    press(&mut editor, &mut speedy, &[Change(Stroke::ToggleRest)]);
    assert_eq!(show(&editor, 0), "B4:4.");
}

#[test]
fn a_tuplet_is_filled_note_by_note() {
    let (mut editor, mut speedy) = speedy();
    let triplet = [
        SpeedyStroke::Tuplet(3),
        Length(Eighth),
        Move(1),
        Length(Eighth),
        Move(1),
        Length(Eighth),
        Length(Quarter),
    ];
    press(&mut editor, &mut speedy, &triplet);
    assert_eq!(show(&editor, 0), "(3 B4:8 C5:8 D5:8 D5:4");
    assert_eq!(at(&editor, &speedy), (0, Fraction::new(1, 2)));
}

#[test]
fn inserting_pushes_and_deleting_pulls() {
    let (mut editor, mut speedy) = speedy();
    press(&mut editor, &mut speedy, &[Length(Quarter), Move(1)]);
    press(&mut editor, &mut speedy, &[Length(Quarter), First, Move(3)]);
    press(
        &mut editor,
        &mut speedy,
        &[SpeedyStroke::Insert, Length(N16th)],
    );
    assert_eq!(show(&editor, 0), "E5:16 B4:4 C5:4");
    press(&mut editor, &mut speedy, &[Delete, Delete, Delete]);
    assert_eq!(show(&editor, 0), "");
}

#[test]
fn held_keys_are_written_with_a_number() {
    let (mut editor, mut speedy) = speedy();
    speedy.uses_midi = true;
    speedy.held = vec![pitch("C4"), pitch("E4")];
    press(&mut editor, &mut speedy, &[Length(Quarter)]);
    speedy.held.clear();
    press(&mut editor, &mut speedy, &[Length(Quarter)]);
    assert_eq!(show(&editor, 0), "C4+E4:4 -:4");
    speedy.held = vec![pitch("G4")];
    press(
        &mut editor,
        &mut speedy,
        &[First, Length(Half), Length(Half)],
    );
    assert_eq!(show(&editor, 0), "G4:2 G4:2");
}

#[test]
fn the_second_voice_starts_where_the_bar_is() {
    let (mut editor, mut speedy) = speedy();
    let voices = [Length(Quarter), Length(Half), Voice, Move(-4)];
    press(&mut editor, &mut speedy, &voices[..1]);
    press(&mut editor, &mut speedy, &voices[2..]);
    press(&mut editor, &mut speedy, &[Length(Eighth), Length(Eighth)]);
    press(&mut editor, &mut speedy, &[Voice, Move(4), Length(Half)]);
    assert_eq!(show(&editor, 0), "B4:4 B4:2");
    let piece = &editor.document().pieces[0];
    let second = &piece.measures[0].music[&piece.staves[0].id].layers[0].second;
    assert_eq!(second[0].at, Fraction::new(1, 4));
    assert_eq!(second[0].entries.len(), 2);
    press(&mut editor, &mut speedy, &[Next]);
}

#[test]
fn any_strokes_leave_a_sound_score() {
    let changes = [
        Stroke::Dot,
        Stroke::Tie,
        Stroke::Grace,
        Stroke::ToggleRest,
        Stroke::Accidental(Alteration::SHARP),
        Stroke::Beam,
        Stroke::FlipStem,
        Stroke::Respell,
        Stroke::TieBack,
    ];
    let walks = [
        Previous,
        Next,
        First,
        SpeedyStroke::Last,
        PreviousMeasure,
        NextMeasure,
        Voice,
        SpeedyStroke::Layer,
        SpeedyStroke::Insert,
        SpeedyStroke::Leave,
        AddNote,
        RemoveNote,
        Delete,
        SpeedyStroke::SlashedGrace,
    ];
    let values = [N16th, Eighth, Eighth, Quarter, Quarter, Half];
    for seed in 1..60 {
        let mut dice = Dice(seed * 6_151);
        let (mut editor, mut speedy) = speedy();
        let mut done = 0;
        for _ in 0..150 {
            let steps = i32::try_from(dice.roll(7)).unwrap() - 3;
            let stroke = match dice.roll(10) {
                _ if speedy.frame().is_none() => SpeedyStroke::Leave,
                0..4 => Length(dice.pick(&values).unwrap()),
                4 => Rest(dice.pick(&values).unwrap()),
                5 => Move(steps),
                6 => Change(dice.pick(&changes).unwrap()),
                7 => SpeedyStroke::Tuplet(u16::try_from(dice.roll(5) + 2).unwrap()),
                _ => dice.pick(&walks).unwrap(),
            };
            let before = editor.document().pieces.clone();
            match speedy.press(&mut editor, stroke) {
                Ok(_) => done += 1,
                Err(_) => assert_eq!(editor.document().pieces, before, "{stroke:?}"),
            }
            check_order(editor.document());
            if let Some(frame) = speedy.frame().filter(|frame| frame.entry.is_some()) {
                let found = look_up(editor.document(), frame.entry.unwrap());
                let (place, _) = found.expect("the bar is on an entry");
                assert_eq!((place.at, place.measure), (frame.at, frame.measure));
            }
            if dice.roll(12) == 0 && editor.undo().is_some() {
                speedy.refresh(&editor);
            }
        }
        assert!(done > 60, "only {done} strokes work");
    }
}

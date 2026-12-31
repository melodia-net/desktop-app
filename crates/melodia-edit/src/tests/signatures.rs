use melodia_model::{Ending, Position};

use super::*;

const ALTO: Clef = Clef::ALTO;
const BASS: Clef = Clef::BASS;
const TREBLE: Clef = Clef::TREBLE;

fn major(fifths: i8) -> KeySignature {
    let mode = Mode::Major;
    KeySignature { fifths, mode }
}

fn clef(editor: &mut Editor, from: (usize, i64, i64), extent: Extent, clef: Clef) {
    let staves = vec![editor.document().pieces[0].staves[0].id];
    let from = (measure_id(editor, from.0), Fraction::new(from.1, from.2));
    let command = Command::SetClef {
        staves,
        from,
        extent,
        clef,
    };
    editor.run(&command).unwrap();
}

/// The clef at the start and at the last moment of each measure.
fn clefs(editor: &Editor) -> Vec<(Clef, Clef)> {
    let piece = &editor.document().pieces[0];
    let at = |index, at| piece.clef_at(piece.staves[0].id, index, at);
    let ends = |index| (at(index, Fraction::ZERO), at(index, Fraction::new(9, 10)));
    (0..piece.measures.len()).map(ends).collect()
}

fn changes(editor: &Editor) -> usize {
    let measures = editor.document().pieces[0].measures.iter();
    let music = measures.flat_map(|measure| measure.music.values());
    music.map(|music| music.clefs.len()).sum()
}

#[test]
fn a_clef_holds_as_far_as_it_is_told() {
    let mut editor = score("C4:1");
    clef(&mut editor, (1, 0, 1), Extent::Next, BASS);
    assert_eq!(clefs(&editor)[0], (TREBLE, TREBLE));
    assert_eq!(clefs(&editor)[1..], [(BASS, BASS); 3]);

    // In the middle of a measure, and for one measure.
    clef(&mut editor, (1, 1, 2), Extent::Next, TREBLE);
    let third = Extent::Measure(measure_id(&editor, 2));
    clef(&mut editor, (2, 0, 1), third, ALTO);
    let expected = [
        (TREBLE, TREBLE),
        (BASS, TREBLE),
        (ALTO, ALTO),
        (TREBLE, TREBLE),
    ];
    assert_eq!(clefs(&editor), expected);

    // The first one is the staff's own.
    clef(&mut editor, (0, 0, 1), Extent::Next, BASS);
    assert_eq!(editor.document().pieces[0].staves[0].clef, BASS);
    assert_eq!(clefs(&editor)[0], (BASS, BASS));
    // The change to a bass clef says nothing any more.
    assert_eq!(changes(&editor), 3);
    clef(&mut editor, (0, 0, 1), Extent::End, TREBLE);
    assert_eq!(changes(&editor), 0);
    for _ in 0..5 {
        editor.undo();
    }
    assert_eq!(clefs(&editor), [(TREBLE, TREBLE); 4]);
    assert_eq!(show(&editor, 0), "C4:1");
}

fn key(editor: &mut Editor, from: usize, extent: Extent, key: KeySignature, notes: KeyNotes) {
    let from = measure_id(editor, from);
    let command = Command::SetKey {
        from,
        extent,
        key,
        notes,
    };
    editor.run(&command).unwrap();
}

fn keys(editor: &Editor) -> Vec<Option<i8>> {
    let measures = editor.document().pieces[0].measures.iter();
    measures
        .map(|measure| Some(measure.key?.key.fifths))
        .collect()
}

#[test]
fn notes_follow_a_new_key_as_they_are_told() {
    let music = "C4:4 F#4:4 B4:2";
    let up = KeyNotes::Transpose { up: true };
    let down = KeyNotes::Transpose { up: false };
    for (fifths, notes, expected) in [
        (2, up, "D4:4 G#4:4 C#5:2"),
        (2, down, "D3:4 G#3:4 C#4:2"),
        (-3, up, "Eb4:4 A4:4 D5:2"),
        (7, up, "C#4:4 F##4:4 B#4:2"),
        (-1, KeyNotes::KeepLines, "C4:4 F#4:4 Bb4:2"),
        (-5, KeyNotes::Respell, "C4:4 Gb4:4 Cb5:2"),
        (-5, KeyNotes::Keep, music),
    ] {
        let mut editor = score(music);
        key(&mut editor, 0, Extent::End, major(fifths), notes);
        assert_eq!(show(&editor, 0), expected, "{fifths} {notes:?}");
        editor.undo();
        assert_eq!(show(&editor, 0), music);
    }
}

#[test]
fn a_key_for_some_measures_gives_the_old_one_back() {
    let mut editor = score("C4:1");
    write(&mut editor, 1, "C4:1");
    write(&mut editor, 2, "C4:1");
    let first = note_at(&editor, 0, 0);
    let second = note_at(&editor, 1, 0);
    let tie = NoteEdit::Tie(Some(Tie::default()));
    let notes = vec![first, second];
    editor
        .run(&Command::EditNotes { notes, edit: tie })
        .unwrap();

    let last = Extent::Measure(measure_id(&editor, 1));
    let up = KeyNotes::Transpose { up: true };
    key(&mut editor, 1, last, major(2), up);
    assert_eq!(keys(&editor)[1..], [Some(2), Some(0), None]);
    // Notes of different pitch are not tied.
    assert_eq!(show(&editor, 0), "C4:1");
    assert_eq!(show(&editor, 1), "D4:1");
    assert_eq!(show(&editor, 2), "C4:1");
    key(&mut editor, 1, Extent::Next, major(0), KeyNotes::Keep);
    assert_eq!(keys(&editor)[1..], [None, None, None]);
}

fn time(
    editor: &mut Editor,
    from: usize,
    extent: Extent,
    (count, unit): (u16, NoteValue),
    rebar: bool,
) -> Result<Done, Refusal> {
    let from = measure_id(editor, from);
    editor.run(&Command::SetTime {
        from,
        extent,
        time: TimeSignature::new(count, unit),
        rebar,
    })
}

#[test]
fn music_is_barred_again() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    write(&mut editor, 1, "G4:1");
    let last = editor.document().pieces[0].measures.len() - 1;
    time(&mut editor, 0, Extent::End, (3, Quarter), true).unwrap();
    let shown: Vec<_> = (0..4).map(|measure| show(&editor, measure)).collect();
    assert_eq!(shown, ["C4:4 D4:4 E4:4", "F4:4 G4:2_", "G4:2 -:4", ""]);
    let measures = &editor.document().pieces[0].measures;
    assert_eq!(measures.len(), 4);
    assert_eq!(measures[last].barline, Barline::Final);
    editor.undo();
    assert_eq!(show(&editor, 1), "G4:1");

    // Without it, the measures keep their notes.
    time(&mut editor, 0, Extent::End, (3, Quarter), false).unwrap();
    assert_eq!(show(&editor, 1), "G4:1");

    // Nothing of what is too much gets lost later.
    time(&mut editor, 0, Extent::End, (2, Quarter), true).unwrap();
    let shown: Vec<_> = (0..4).map(|measure| show(&editor, measure)).collect();
    assert_eq!(shown, ["C4:4 D4:4", "E4:4 F4:4", "G4:2_", "G4:2"]);
}

#[test]
fn barring_again_makes_room_before_the_next_time() {
    let mut editor = score("C4:1");
    for measure in 1..4 {
        write(&mut editor, measure, "D4:1");
    }
    let second = Extent::Measure(measure_id(&editor, 1));
    time(&mut editor, 0, second, (2, Quarter), true).unwrap();
    let piece = &editor.document().pieces[0];
    let times: Vec<_> = piece.measures.iter().map(|own| own.time.clone()).collect();
    let (two, four) = (TimeSignature::new(2, Quarter), TimeSignature::default());
    assert_eq!(times, [Some(two), None, None, None, Some(four), None]);
    assert_eq!(show(&editor, 1), "C4:2");
    assert_eq!(show(&editor, 4), "D4:1");

    // A triplet cannot go over a barline.
    let mut editor = score("(3 C4:2 D4:2 E4:2");
    let result = time(&mut editor, 0, Extent::End, (3, Quarter), true);
    assert_eq!(result, Err(Refusal::NotPossible));
}

#[test]
fn signs_and_marks_stay_with_the_music() {
    let mut editor = score("C4:1");
    for measure in 1..4 {
        write(&mut editor, measure, "D4:1");
    }
    let mut document = (**editor.document()).clone();
    let id = document.ids.next();
    let piece = &mut document.pieces[0];
    let staff = piece.staves[0].id;
    piece.measures[1].repeat_start = true;
    piece.measures[1].key = Some(KeyChange {
        key: major(1),
        hidden: false,
    });
    piece.measures[1].staff_mut(staff).clefs = vec![melodia_model::ClefChange {
        at: Fraction::new(3, 4),
        clef: BASS,
        hidden: false,
    }];
    piece.measures[2].repeat_end = Some(2);
    piece.measures[2].ending = Some(Ending {
        id,
        passes: vec![1],
        text: None,
        measures: 1,
        closed: true,
    });
    let mut editor = Editor::new(document);
    time(&mut editor, 0, Extent::End, (2, Quarter), true).unwrap();
    let measures = &editor.document().pieces[0].measures;
    assert_eq!(measures.len(), 8);
    assert!(measures[2].repeat_start);
    assert_eq!(keys(&editor)[2], Some(1));
    let clefs = &measures[3].music[&staff].clefs;
    assert_eq!(clefs[0].at, Fraction::QUARTER);
    assert_eq!(measures[5].repeat_end, Some(2));
    assert_eq!(measures[4].ending.as_ref().unwrap().measures, 2);
    editor.undo();
    assert_eq!(editor.document().pieces[0].measures.len(), 4);
}

#[test]
fn a_line_that_reaches_out_keeps_its_moment() {
    let editor = score("C4:1");
    let mut document = (**editor.document()).clone();
    let id = document.ids.next();
    let piece = &mut document.pieces[0];
    let staff = piece.staves[0].id;
    let at = |measure: usize, at| {
        Anchor::Position(Position {
            staff,
            measure: piece.measures[measure].id,
            at,
        })
    };
    piece.lines = vec![Line {
        id,
        kind: LineKind::Crescendo,
        start: at(0, Fraction::new(3, 4)),
        end: at(3, Fraction::QUARTER),
        placement: Placement::Auto,
    }];
    let mut editor = Editor::new(document);
    let second = Extent::Measure(measure_id(&editor, 1));
    write(&mut editor, 1, "D4:1");
    time(&mut editor, 0, second, (2, Quarter), true).unwrap();
    let piece = &editor.document().pieces[0];
    let Anchor::Position(start) = piece.lines[0].start else {
        panic!();
    };
    assert_eq!(piece.measure_index(start.measure), Some(1));
    assert_eq!(start.at, Fraction::QUARTER);
}

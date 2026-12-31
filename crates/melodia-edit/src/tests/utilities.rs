use melodia_model::{ChordNote, ChordSymbol, Expression, MarkId, Scope};

use super::*;

fn all(editor: &Editor) -> Region {
    let piece = &editor.document().pieces[0];
    let last = piece.measures.len() - 1;
    Region {
        staves: piece.staves.iter().map(|staff| staff.id).collect(),
        from: (piece.measures[0].id, Fraction::ZERO),
        to: (piece.measures[last].id, piece.measure_length(last)),
    }
}

#[test]
fn a_region_moves_with_its_chords() {
    let mut document = Document::clone(score("C4:4 E4:4 B4:2").document());
    let staff = document.pieces[0].staves[0].id;
    let chord = ChordSymbol {
        id: document.ids.next(),
        staff,
        at: Fraction::ZERO,
        root: Some(ChordNote {
            step: Step::C,
            alteration: Alteration::NATURAL,
        }),
        suffix: "7".into(),
        bass: None,
    };
    document.pieces[0].measures[0].chords.push(chord);
    let mut editor = Editor::new(document);
    let root = |editor: &Editor| {
        let root = editor.document().pieces[0].measures[0].chords[0].root;
        root.map(|root| (root.step, root.alteration)).unwrap()
    };
    let transpose = |editor: &Editor, by, keep| Command::Transpose {
        region: all(editor),
        by,
        keep,
    };
    let third = Shift::Interval(MAJOR_THIRD);
    editor.run(&transpose(&editor, third, false)).unwrap();
    assert_eq!(show(&editor, 0), "E4:4 G#4:4 D#5:2");
    assert_eq!(root(&editor), (Step::E, Alteration::NATURAL));
    editor.undo();
    editor
        .run(&transpose(&editor, Shift::Steps(2), false))
        .unwrap();
    assert_eq!(show(&editor, 0), "E4:4 G4:4 D5:2");
    editor.undo();
    editor
        .run(&transpose(&editor, Shift::Steps(2), true))
        .unwrap();
    assert_eq!(show(&editor, 0), "C4+E4:4 E4+G4:4 B4+D5:2");
    assert_eq!(root(&editor), (Step::C, Alteration::NATURAL));
}

#[test]
fn notes_are_spelled_again() {
    let mut editor = score("C#4:4 Eb4:4 F4:2");
    let respell = |editor: &Editor, how| Command::Respell(all(editor), how);
    editor.run(&respell(&editor, Spelling::Flats)).unwrap();
    assert_eq!(show(&editor, 0), "Db4:4 Eb4:4 F4:2");
    editor.run(&respell(&editor, Spelling::Sharps)).unwrap();
    assert_eq!(show(&editor, 0), "C#4:4 D#4:4 F4:2");
    editor.run(&respell(&editor, Spelling::Key)).unwrap();
    assert_eq!(show(&editor, 0), "C#4:4 Eb4:4 F4:2");
}

#[test]
fn a_pickup_is_short_and_not_counted() {
    let quarter = Some(Fraction::new(1, 4));
    let pickup = |editor: &Editor, measure, length| Command::SetPickup {
        measure: measure_id(editor, measure),
        length,
    };
    let mut editor = score("C4:4 -:4 -:2");
    editor.run(&pickup(&editor, 0, quarter)).unwrap();
    assert_eq!(show(&editor, 0), "C4:4");
    let first = &editor.document().pieces[0].measures[0];
    assert!(first.unnumbered);
    assert_eq!(first.length, quarter);
    editor.run(&pickup(&editor, 0, None)).unwrap();
    assert_eq!(show(&editor, 0), "C4:4 -:4 -:2");
    let first = &editor.document().pieces[0].measures[0];
    assert!(!first.unnumbered && first.length.is_none());
    let too_long = editor.run(&pickup(&editor, 0, Some(Fraction::WHOLE)));
    assert_eq!(too_long, Err(Refusal::NotPossible));

    // Music that does not fit stays where it is.
    let mut editor = score("C4:4 D4:4 -:2");
    let count = editor.document().pieces[0].measures.len();
    editor.run(&pickup(&editor, 0, quarter)).unwrap();
    let piece = &editor.document().pieces[0];
    assert_eq!(piece.measures.len(), count + 1);
    assert_eq!(piece.measures[0].length, quarter);
    assert_eq!(show(&editor, 1), "C4:4 D4:4 -:2");

    // Neither does a mark that would be left behind go away.
    let mut document = Document::clone(score("C4:4 -:4 -:2").document());
    let staff = document.pieces[0].staves[0].id;
    let id: MarkId = document.ids.next();
    document.pieces[0].measures[0].expressions.push(Expression {
        id,
        scope: Scope::Staff(staff),
        at: Fraction::new(1, 2),
        kind: ExpressionKind::Expressive("dolce".into()),
        placement: Placement::Auto,
        hidden: false,
    });
    let mut editor = Editor::new(document);
    editor.run(&pickup(&editor, 0, quarter)).unwrap();
    assert_eq!(
        editor.document().pieces[0].measures[1].expressions[0].id,
        id
    );
}

#[test]
fn barlines_and_repeats_are_set() {
    let mut editor = score("C4:1");
    let edit = |editor: &Editor, edit| Command::EditMeasures {
        measures: vec![measure_id(editor, 0)],
        edit,
    };
    for change in [
        MeasureEdit::Barline(Barline::Double),
        MeasureEdit::RepeatStart(true),
        MeasureEdit::RepeatEnd(Some(2)),
        MeasureEdit::Numbered(false),
    ] {
        editor.run(&edit(&editor, change)).unwrap();
        assert_eq!(
            editor.run(&edit(&editor, change)),
            Err(Refusal::NothingToDo)
        );
    }
    let measure = &editor.document().pieces[0].measures[0];
    assert_eq!(measure.barline, Barline::Double);
    assert!(measure.repeat_start && measure.unnumbered);
    assert_eq!(measure.repeat_end, Some(2));
}

#[test]
fn layers_change_places_and_are_copied() {
    let mut editor = score("C4:4 E4:4 B4:2");
    let first = |editor: &Editor, layer: usize| {
        let measure = &editor.document().pieces[0].measures[0];
        let music = measure.music.values().next().unwrap();
        music.layers[layer].first.clone()
    };
    let before = Document::clone(editor.document());
    let notes = first(&editor, 0);
    let slur = NewLine {
        kind: LineKind::Slur(melodia_model::LineStyle::Solid),
        start: Anchor::Entry(notes[0].id),
        end: Anchor::Entry(notes[2].id),
        placement: Placement::Auto,
    };
    editor.run(&Command::Draw(vec![slur])).unwrap();
    let send = |editor: &Editor, to, copies| Command::SendLayers {
        region: all(editor),
        to,
        copies,
    };

    let copy = send(&editor, [Some(1), None, None, None], true);
    editor.run(&copy).unwrap();
    assert_eq!(first(&editor, 0), notes);
    let copied = first(&editor, 1);
    assert_eq!(copied.len(), 3);
    assert!(
        copied
            .iter()
            .all(|own| notes.iter().all(|old| old.id != own.id))
    );
    let lines = &editor.document().pieces[0].lines;
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1].end, Anchor::Entry(copied[2].id));

    let swap = send(&editor, [Some(1), Some(0), None, None], false);
    editor.run(&swap).unwrap();
    assert_eq!(
        (first(&editor, 0), first(&editor, 1)),
        (copied, notes.clone())
    );

    // Moving replaces what is there, with the slur that was on it.
    let onto = send(&editor, [None, Some(0), None, None], false);
    editor.run(&onto).unwrap();
    assert_eq!(first(&editor, 0), notes);
    assert!(first(&editor, 1).is_empty());
    assert_eq!(editor.document().pieces[0].lines.len(), 1);

    let twice = send(&editor, [None, Some(0), Some(0), None], false);
    assert!(editor.run(&twice).is_err());
    // The slur, the copy, the swap and the move.
    for _ in 0..4 {
        editor.undo();
    }
    assert_eq!(editor.document().pieces, before.pieces);
}

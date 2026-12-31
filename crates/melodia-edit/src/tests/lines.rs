use melodia_model::PedalStyle;

use super::*;

fn line(kind: LineKind, start: Anchor, end: Anchor) -> NewLine {
    NewLine {
        kind,
        start,
        end,
        placement: Placement::Auto,
    }
}

fn lines(editor: &Editor) -> &[Line] {
    &editor.document().pieces[0].lines
}

#[test]
fn slurs_join_notes() {
    let mut editor = score("C4:4 -:4 D4:2");
    write(&mut editor, 1, "E4:1");
    let note = |editor: &Editor, measure, index| Anchor::Entry(entry_at(editor, measure, index));
    let (first, rest) = (note(&editor, 0, 0), note(&editor, 0, 1));
    let (second, last) = (note(&editor, 0, 2), note(&editor, 1, 0));
    let slur = |start, end| Command::Draw(vec![line(LineKind::Slur(LineStyle::Solid), start, end)]);
    // Drawn backwards, it still goes forwards.
    editor.run(&slur(second, first)).unwrap();
    assert_eq!(
        (lines(&editor)[0].start, lines(&editor)[0].end),
        (first, second)
    );
    assert_eq!(editor.run(&slur(first, second)), Err(Refusal::NothingToDo));
    assert_eq!(editor.run(&slur(first, first)), Err(Refusal::NotPossible));
    assert_eq!(editor.run(&slur(first, rest)), Err(Refusal::NotPossible));

    let id = lines(&editor)[0].id;
    let edit = |edit| Command::EditMarks {
        marks: vec![id],
        edit,
    };
    editor.run(&edit(MarkEdit::Ends(None, Some(last)))).unwrap();
    editor
        .run(&edit(MarkEdit::Placement(Placement::Below)))
        .unwrap();
    let dashed = LineKind::Slur(LineStyle::Dashed);
    editor.run(&edit(MarkEdit::Line(dashed.clone()))).unwrap();
    let own = &lines(&editor)[0];
    assert_eq!((own.end, own.placement), (last, Placement::Below));
    assert_eq!(own.kind, dashed);
    editor.run(&Command::DeleteMarks(vec![id])).unwrap();
    assert!(lines(&editor).is_empty());
    editor.undo();
    assert_eq!(lines(&editor)[0].id, id);

    let Anchor::Entry(first) = first else {
        unreachable!()
    };
    // Rests are left out.
    let next = next_note(editor.document(), first).unwrap();
    assert_eq!(Anchor::Entry(next), second);
    let next = next_note(editor.document(), next).unwrap();
    assert_eq!(Anchor::Entry(next), last);
    assert_eq!(next_note(editor.document(), next), None);
}

#[test]
fn hairpins_go_from_moment_to_moment() {
    let mut editor = score("C4:4 D4:4 E4:2");
    write(&mut editor, 1, "E4:1");
    let staff = editor.document().pieces[0].staves[0].id;
    let at = |editor: &Editor, measure, quarters| {
        Anchor::Position(Position {
            staff,
            measure: measure_id(editor, measure),
            at: Fraction::new(quarters, 4),
        })
    };
    let (start, end) = (at(&editor, 0, 1), at(&editor, 0, 4));
    let draw = |start, end| Command::Draw(vec![line(LineKind::Crescendo, start, end)]);
    editor.run(&draw(start, end)).unwrap();
    assert_eq!(editor.run(&draw(start, start)), Err(Refusal::NotPossible));
    let outside = at(&editor, 0, 5);
    assert_eq!(editor.run(&draw(start, outside)), Err(Refusal::Gone));
    // The end of a note is where one under it alone would stop.
    let place = end_of(editor.document(), entry_at(&editor, 0, 1)).unwrap();
    assert_eq!(place.at, Fraction::new(1, 2));
}

#[test]
fn octave_lines_keep_notes_on_their_lines() {
    let mut editor = score("C4:4 D4:4 E4:2");
    let note = |editor: &Editor, measure, index| Anchor::Entry(entry_at(editor, measure, index));
    let (second, third) = (note(&editor, 0, 1), note(&editor, 0, 2));
    let octave = LineKind::Octave(1);
    editor
        .run(&Command::Draw(vec![line(octave, second, third)]))
        .unwrap();
    assert_eq!(show(&editor, 0), "C4:4 D5:4 E5:2");
    let id = lines(&editor)[0].id;
    let edit = |edit| Command::EditMarks {
        marks: vec![id],
        edit,
    };
    editor
        .run(&edit(MarkEdit::Ends(None, Some(second))))
        .unwrap();
    assert_eq!(show(&editor, 0), "C4:4 D5:4 E4:2");
    let two = LineKind::Octave(-2);
    editor.run(&edit(MarkEdit::Line(two))).unwrap();
    assert_eq!(show(&editor, 0), "C4:4 D2:4 E4:2");
    let pedal = LineKind::Pedal(PedalStyle::Symbols);
    editor.run(&edit(MarkEdit::Line(pedal))).unwrap();
    assert_eq!(show(&editor, 0), "C4:4 D4:4 E4:2");
}

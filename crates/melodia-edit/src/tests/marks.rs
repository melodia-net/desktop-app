use melodia_model::{Dynamic, MarkId, Scope, Tempo, Tremolo};

use super::*;
fn shown(editor: &Editor) -> Vec<(MarkId, String)> {
    let all = crate::marks(editor.document()).map(|(id, mark)| {
        let text = match mark {
            Mark::Articulation(entry, mark) => {
                let entry = entry_at_id(editor, entry);
                format!("{:?} on {entry}", mark.kind)
            }
            Mark::Line(line) => format!("{:?}", line.kind),
            Mark::Expression(_, mark) => format!("{:?} at {}", mark.kind, mark.at),
        };
        (id, text)
    });
    all.collect()
}

fn entry_at_id(editor: &Editor, id: EntryId) -> usize {
    let mut entries = editor.document().pieces[0].entries();
    entries.position(|(_, _, entry)| entry.id == id).unwrap()
}

fn texts(editor: &Editor) -> Vec<String> {
    shown(editor).into_iter().map(|(_, text)| text).collect()
}

#[test]
fn articulations_go_on_notes_once() {
    let mut editor = score("C4:4 -:4 D4:2");
    let entries: Vec<_> = (0..3).map(|index| entry_at(&editor, 0, index)).collect();
    let articulate = |entries: &[EntryId], marks: &[ArticulationKind]| Command::Articulate {
        entries: entries.to_vec(),
        marks: marks.to_vec(),
        placement: Placement::Auto,
    };
    let both = [ArticulationKind::Accent, ArticulationKind::Staccato];
    editor.run(&articulate(&entries, &both)).unwrap();
    let expected = [
        "Accent on 0",
        "Staccato on 0",
        "Accent on 2",
        "Staccato on 2",
    ];
    assert_eq!(texts(&editor), expected);
    let again = editor.run(&articulate(&entries, &both[..1]));
    assert_eq!(again, Err(Refusal::NothingToDo));
    let on_rest = editor.run(&articulate(&entries[1..2], &both));
    assert_eq!(on_rest, Err(Refusal::NotPossible));

    // They change, move and go away by themselves.
    let ids: Vec<_> = shown(&editor).into_iter().map(|(id, _)| id).collect();
    let edit = |marks: &[MarkId], edit| Command::EditMarks {
        marks: marks.to_vec(),
        edit,
    };
    let tenuto = MarkEdit::Articulation(ArticulationKind::Tenuto, Placement::Auto);
    editor.run(&edit(&ids[..1], tenuto)).unwrap();
    let to = MarkEdit::Attach(Anchor::Entry(entries[2]));
    editor.run(&edit(&ids[..1], to)).unwrap();
    let to = MarkEdit::Attach(Anchor::Entry(entries[1]));
    assert_eq!(editor.run(&edit(&ids[..1], to)), Err(Refusal::NotPossible));
    editor
        .run(&Command::DeleteMarks(ids[2..].to_vec()))
        .unwrap();
    assert_eq!(texts(&editor), ["Staccato on 0", "Tenuto on 2"]);
    let gone = editor.run(&Command::DeleteMarks(ids[2..].to_vec()));
    assert_eq!(gone, Err(Refusal::Gone));
    for _ in 0..4 {
        editor.undo();
    }
    assert!(texts(&editor).is_empty());

    let edit = EntryEdit::Tremolo(Some(Tremolo::Repeated(3)));
    editor.run(&Command::EditEntries { entries, edit }).unwrap();
    let entries = editor.document().pieces[0].entries();
    let tremolos: Vec<_> = entries
        .map(|(_, _, entry)| entry.tremolo.is_some())
        .collect();
    assert_eq!(tremolos, [true, false, true]);
}

#[test]
fn expressions_go_where_they_are_put() {
    let mut editor = score("C4:4 D4:4 E4:2");
    let staff = editor.document().pieces[0].staves[0].id;
    let at = |editor: &Editor, measure, eighths| Corner {
        staff,
        measure: measure_id(editor, measure),
        at: Fraction::new(eighths, 8),
    };
    let forte = ExpressionKind::Dynamic {
        dynamic: Dynamic::F,
        words: None,
    };
    let express = |places, kind: &ExpressionKind| Command::Express {
        places,
        expression: kind.clone().into(),
    };
    let places = vec![at(&editor, 0, 4), at(&editor, 0, 0)];
    editor.run(&express(places, &forte)).unwrap();
    let tempo = ExpressionKind::Tempo(Tempo {
        words: Some("Allegro".into()),
        ..Tempo::default()
    });
    editor
        .run(&express(vec![at(&editor, 0, 0)], &tempo))
        .unwrap();
    let all = &editor.document().pieces[0].measures[0].expressions;
    let places: Vec<_> = all.iter().map(|own| (own.at, own.scope)).collect();
    let (start, half) = (Fraction::ZERO, Fraction::new(1, 2));
    let own = Scope::Staff(staff);
    assert_eq!(places, [(start, own), (start, Scope::Piece), (half, own)]);
    let outside = editor.run(&express(vec![at(&editor, 0, 8)], &forte));
    assert_eq!(outside, Err(Refusal::Gone));

    let ids: Vec<_> = shown(&editor).into_iter().map(|(id, _)| id).collect();
    let place = at(&editor, 1, 2);
    let to = Anchor::Position(Position {
        staff,
        measure: place.measure,
        at: place.at,
    });
    let edit = |edit, marks| Command::EditMarks { marks, edit };
    editor
        .run(&edit(MarkEdit::Attach(to), vec![ids[2]]))
        .unwrap();
    let above = MarkEdit::Placement(Placement::Above);
    editor.run(&edit(above, vec![ids[0], ids[2]])).unwrap();
    let piano = ExpressionKind::Dynamic {
        dynamic: Dynamic::P,
        words: Some("dolce".into()),
    };
    let piano = MarkEdit::Expression(piano.into());
    // A mark of the whole score comes to the first staff.
    editor.run(&edit(piano, vec![ids[1]])).unwrap();
    let measures = &editor.document().pieces[0].measures;
    assert_eq!(measures[0].expressions[1].scope, own);
    assert_eq!(measures[0].expressions[0].placement, Placement::Above);
    assert_eq!(measures[1].expressions[0].id, ids[2]);
    assert_eq!(measures[1].expressions[0].at, Fraction::new(1, 4));
}

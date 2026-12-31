use std::sync::Arc;

use super::*;

/// A region of the first staff, from a moment to another.
fn region(editor: &Editor, from: (usize, i64, i64), to: (usize, i64, i64)) -> Region {
    let moment = |(measure, over, under)| (measure_id(editor, measure), Fraction::new(over, under));
    Region {
        staves: vec![editor.document().pieces[0].staves[0].id],
        from: moment(from),
        to: moment(to),
    }
}

fn copy(editor: &Editor, from: (usize, i64, i64), to: (usize, i64, i64)) -> Arc<Clip> {
    let region = region(editor, from, to);
    Arc::new(Clip::copy(editor.document(), &region).unwrap())
}

fn corner(editor: &Editor, measure: usize, at: (i64, i64)) -> Corner {
    let place = place(editor, measure, Fraction::new(at.0, at.1));
    Corner {
        staff: place.staff,
        measure: place.measure,
        at: place.at,
    }
}

fn paste(editor: &mut Editor, clip: &Arc<Clip>, measure: usize, at: (i64, i64)) {
    let at = corner(editor, measure, at);
    let clip = Arc::clone(clip);
    editor.run(&Command::Paste { clip, at }).unwrap();
    check_order(editor.document());
}

fn insert(editor: &mut Editor, clip: &Arc<Clip>, measure: usize, at: (i64, i64)) {
    let at = corner(editor, measure, at);
    let clip = Arc::clone(clip);
    editor.run(&Command::InsertClip { clip, at }).unwrap();
    check_order(editor.document());
}

fn slur(editor: &mut Editor, from: usize, to: usize) {
    let (start, end) = (entry_at(editor, 0, from), entry_at(editor, 0, to));
    let mut document = Document::clone(editor.document());
    let id = document.ids.next();
    document.pieces[0].lines.push(Line {
        id,
        kind: LineKind::Slur(LineStyle::default()),
        start: Anchor::Entry(start),
        end: Anchor::Entry(end),
        placement: Placement::default(),
    });
    *editor = Editor::new(document);
}

#[test]
fn a_measure_can_be_pasted_with_its_slur() {
    let mut editor = score("C4:4 (3 D4:8 E4:8 F4:8 G4:2");
    slur(&mut editor, 0, 4);
    let clip = copy(&editor, (0, 0, 1), (0, 1, 1));
    paste(&mut editor, &clip, 2, (0, 1));
    assert_eq!(show(&editor, 2), show(&editor, 0));
    let lines = &editor.document().pieces[0].lines;
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1].start, Anchor::Entry(entry_at(&editor, 2, 0)));
    assert_ne!(entry_at(&editor, 2, 0), entry_at(&editor, 0, 0));
    editor.undo();
    assert_eq!(show(&editor, 2), "");
    assert_eq!(editor.document().pieces[0].lines.len(), 1);
}

#[test]
fn notes_that_reach_over_the_barline_are_tied() {
    let mut editor = score("C4:2 D4:2");
    let clip = copy(&editor, (0, 0, 1), (0, 1, 1));
    paste(&mut editor, &clip, 1, (1, 4));
    assert_eq!(show(&editor, 1), "-:4 C4:2 D4:4_");
    assert_eq!(show(&editor, 2), "D4:4 -:4 -:2");
    // At the end, the piece grows.
    paste(&mut editor, &clip, 3, (1, 2));
    assert_eq!(show(&editor, 3), "-:2 C4:2");
    assert_eq!(show(&editor, 4), "D4:2 -:2");
    assert_eq!(editor.document().pieces[0].measures.len(), 5);
}

#[test]
fn pasting_replaces_only_as_much_as_was_copied() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    write(&mut editor, 1, "G4:1");
    let clip = copy(&editor, (0, 1, 4), (0, 3, 4));
    paste(&mut editor, &clip, 1, (0, 1));
    assert_eq!(show(&editor, 1), "D4:4 E4:4 -:2");
    paste(&mut editor, &clip, 0, (1, 2));
    assert_eq!(show(&editor, 0), "C4:4 D4:4 D4:4 E4:4");
}

#[test]
fn clearing_leaves_rests() {
    let mut editor = score("C4:4 (3 D4:8 E4:8 F4:8 G4:2");
    slur(&mut editor, 0, 1);
    let part = region(&editor, (0, 1, 4), (0, 1, 2));
    editor.run(&Command::Clear(part)).unwrap();
    assert_eq!(show(&editor, 0), "C4:4 -:4 G4:2");
    assert!(editor.document().pieces[0].lines.is_empty());
    let whole = region(&editor, (0, 0, 1), (0, 1, 1));
    editor.run(&Command::Clear(whole.clone())).unwrap();
    assert_eq!(show(&editor, 0), "");
    let nothing = editor.run(&Command::Clear(whole));
    assert_eq!(nothing, Err(Refusal::NothingToDo));
}

#[test]
fn inserted_notes_move_the_rest_along() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    write(&mut editor, 1, "G4:1");
    slur(&mut editor, 0, 3);
    let clip = copy(&editor, (0, 0, 1), (0, 1, 4));
    insert(&mut editor, &clip, 0, (1, 2));
    assert_eq!(show(&editor, 0), "C4:4 D4:4 C4:4 E4:4");
    assert_eq!(show(&editor, 1), "F4:4 G4:4_ G4:2_");
    assert_eq!(show(&editor, 2), "G4:4 -:4 -:2");
    // The slur still goes to the same note.
    let lines = &editor.document().pieces[0].lines;
    assert_eq!(lines[0].end, Anchor::Entry(entry_at(&editor, 1, 0)));
    editor.undo();
    assert_eq!(show(&editor, 1), "G4:1");
}

#[test]
fn whole_measures_are_inserted_as_measures() {
    let mut editor = score("C4:1");
    write(&mut editor, 1, "D4:1");
    let clip = copy(&editor, (0, 0, 1), (1, 1, 1));
    insert(&mut editor, &clip, 1, (0, 1));
    let all: Vec<_> = (0..6).map(|index| show(&editor, index)).collect();
    assert_eq!(all, ["C4:1", "C4:1", "D4:1", "D4:1", "", ""]);
}

#[test]
fn a_selection_grows_by_notes_measures_and_staves() {
    let editor = score("C4:4 (3 D4:8 E4:8 F4:8 G4:2");
    let document = editor.document();
    let start = Stretch::at(document, corner(&editor, 0, (1, 3))).unwrap();
    // Inside a triplet, all of it is selected.
    assert_eq!(
        (start.from, start.to),
        (Fraction::new(1, 4), Fraction::new(1, 2))
    );
    let mut selection = Selection::new(start);
    let mut grow = |how| {
        selection = selection.extended(document, how)?;
        let region = selection.region(document)?;
        let index = |id| document.pieces[0].measure_index(id).unwrap();
        let (from, to) = (region.from, region.to);
        Some(((index(from.0), from.1), (index(to.0), to.1)))
    };
    let (zero, one) = (Fraction::ZERO, Fraction::WHOLE);
    let quarter = Fraction::new(1, 4);
    assert_eq!(grow(Extend::Right), Some(((0, quarter), (0, one))));
    assert_eq!(grow(Extend::Right), Some(((0, quarter), (1, one))));
    assert_eq!(grow(Extend::MeasureRight), Some(((0, zero), (2, one))));
    assert_eq!(grow(Extend::Down), None);
    assert_eq!(grow(Extend::End), Some(((0, zero), (3, one))));
}

#[test]
fn an_inserted_measure_keeps_its_time() {
    let mut editor = score("C4:4 D4:4 E4:4");
    let mut document = Document::clone(editor.document());
    let measures = &mut document.pieces[0].measures;
    measures[0].time = Some(TimeSignature::new(3, Quarter));
    measures[1].time = Some(TimeSignature::new(4, Quarter));
    editor = Editor::new(document);
    write(&mut editor, 2, "F4:1");
    let clip = copy(&editor, (0, 0, 1), (0, 3, 4));
    insert(&mut editor, &clip, 2, (0, 1));
    let piece = &editor.document().pieces[0];
    let lengths: Vec<_> = (0..5).map(|index| piece.measure_length(index)).collect();
    let (three, four) = (Fraction::new(3, 4), Fraction::WHOLE);
    assert_eq!(lengths, [three, four, three, four, four]);
    assert_eq!(show(&editor, 2), "C4:4 D4:4 E4:4");
    assert_eq!(show(&editor, 3), "F4:1");
}

/// All music of a measure without its identities.
fn music(editor: &Editor, measure: usize) -> Vec<(usize, Fraction, Vec<melodia_model::Entry>)> {
    let piece = &editor.document().pieces[0];
    let Some(music) = piece.measures[measure].music.get(&piece.staves[0].id) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for (index, layer) in music.layers.iter().enumerate() {
        for (at, entries) in layer.passages().filter(|(_, own)| !own.is_empty()) {
            let mut entries = entries.to_vec();
            for entry in &mut entries {
                entry.id = 0.into();
                entry.notes.iter_mut().for_each(|note| note.id = 0.into());
                let marks = entry.articulations.iter_mut();
                marks.for_each(|mark| mark.id = 0.into());
            }
            all.push((index, at, entries));
        }
    }
    all
}

#[test]
fn a_pasted_measure_is_the_same_whatever_is_in_it() {
    for seed in 1..40 {
        let mut dice = Dice(seed * 104_729);
        let mut editor = score("C4:4 D4:4 (3 E4:8 F4:8 G4:8 A4:4");
        for _ in 0..40 {
            if let Some(command) = random_command(&editor, &mut dice)
                // Measures of different length can't hold the same.
                && !matches!(command, Command::SetTime { .. } | Command::SetPickup { .. })
            {
                let _ = editor.run(&command);
                check_order(editor.document());
            }
        }
        let count = editor.document().pieces[0].measures.len();
        for index in 0..count {
            // Paste fills measures up, so the original has to be full too.
            let fill = (0..4).map(|layer| Place {
                layer,
                ..place(&editor, index, Fraction::ZERO)
            });
            let _ = editor.run(&Command::FillWithRests(fill.collect()));
            let clip = copy(&editor, (index, 0, 1), (index, 1, 1));
            let to = (index + 1) % count;
            let at = corner(&editor, to, (0, 1));
            let done = editor.run(&Command::Paste { clip, at });
            assert!(matches!(done, Ok(_) | Err(Refusal::NothingToDo)));
            check_order(editor.document());
            assert_eq!(music(&editor, to), music(&editor, index), "seed {seed}");
        }
    }
}

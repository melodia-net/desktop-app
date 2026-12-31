use melodia_model::{
    Element, Handle, Layout, LayoutId, Length, MarkId, MeasureId, Offset, SystemSettings,
    SystemStart, Text,
};

use super::*;

/// A flute and a piano with twelve measures.
fn duo() -> Editor {
    let mut document = Document::with_instrument("Flute", &[Clef::TREBLE], 12);
    let ids = &mut document.ids;
    document.pieces[0].add_instrument(ids, "Piano", &[Clef::TREBLE, Clef::BASS]);
    Editor::new(document)
}

fn measures(editor: &Editor) -> Vec<MeasureId> {
    let measures = editor.document().pieces[0].measures.iter();
    measures.map(|measure| measure.id).collect()
}

fn score(editor: &Editor) -> LayoutId {
    editor.document().layouts[0].id
}

fn run(editor: &mut Editor, edit: LayoutEdit) -> Result<Done, Refusal> {
    let layout = score(editor);
    editor.run(&Command::EditLayout { layout, edit })
}

fn settings(editor: &Editor, measure: MeasureId) -> SystemSettings {
    let document = editor.document();
    let own = document.layouts[0].pieces.get(&document.pieces[0].id);
    let settings = own.and_then(|own| own.systems.get(&measure).cloned());
    settings.unwrap_or_default()
}

/// Which measures start a system or a page, by their number.
fn starts(editor: &Editor) -> Vec<(usize, SystemStart, bool)> {
    let all = measures(editor).into_iter().enumerate();
    all.map(|(index, id)| (index, settings(editor, id)))
        .filter(|(_, own)| own.start != SystemStart::Auto)
        .map(|(index, own)| (index, own.start, own.locked))
        .collect()
}

/// Undoes everything, does it again and compares.
fn goes_both_ways(editor: &mut Editor, before: &Document) {
    let after = editor.document().clone();
    let mut steps = 0;
    while editor.undo().is_some() {
        steps += 1;
    }
    assert_eq!(editor.document().pieces, before.pieces);
    assert_eq!(editor.document().layouts, before.layouts);
    for _ in 0..steps {
        editor.redo();
    }
    assert_eq!(*editor.document(), after);
}

/// The parts there are, and one for every instrument without.
fn generated(document: &Document) -> Vec<PartEdit> {
    let new = missing_parts(document, &there(document)).into_iter();
    let new = new.map(|part| PartEdit { layout: None, part });
    parts(document).into_iter().chain(new).collect()
}

fn there(document: &Document) -> Vec<NewPart> {
    parts(document).into_iter().map(|one| one.part).collect()
}

#[test]
fn every_instrument_gets_a_part() {
    let mut editor = duo();
    let before = Document::clone(editor.document());
    let all = generated(editor.document());
    editor.run(&Command::SetParts(all)).unwrap();
    let names = |editor: &Editor| -> Vec<String> {
        let layouts = editor.document().layouts.iter();
        layouts.map(|layout| layout.name.to_plain()).collect()
    };
    assert_eq!(names(&editor), ["Score", "Flute", "Piano"]);
    let piece = &editor.document().pieces[0];
    let own = &editor.document().layouts[2].pieces[&piece.id];
    let staves = [piece.staves[1].id, piece.staves[2].id];
    assert_eq!(own.staves.as_deref(), Some(staves.as_slice()));
    // Nobody is left without one.
    assert_eq!(
        missing_parts(editor.document(), &there(editor.document())),
        []
    );
    let same = Command::SetParts(parts(editor.document()));
    assert_eq!(editor.run(&same), Err(Refusal::NothingToDo));

    let mut all = parts(editor.document());
    all.reverse();
    all[1].part.name = Text::from("Piccolo");
    editor.run(&Command::SetParts(all.clone())).unwrap();
    assert_eq!(names(&editor), ["Score", "Piano", "Piccolo"]);
    all.remove(0);
    editor.run(&Command::SetParts(all.clone())).unwrap();
    assert_eq!(names(&editor), ["Score", "Piccolo"]);
    // The score is not one of the parts.
    all[0].layout = Some(score(&editor));
    assert_eq!(
        editor.run(&Command::SetParts(all.clone())),
        Err(Refusal::NotPossible)
    );
    all[0].layout = None;
    all[0].part.staves[0].1.clear();
    assert_eq!(
        editor.run(&Command::SetParts(all)),
        Err(Refusal::NotPossible)
    );
    goes_both_ways(&mut editor, &before);
}

#[test]
fn parts_with_one_name_are_told_apart() {
    let mut document = Document::with_instrument("Violin", &[Clef::TREBLE], 1);
    for name in ["Violin", ""] {
        document.pieces[0].add_instrument(&mut document.ids, name, &[Clef::TREBLE]);
    }
    let parts = missing_parts(&document, &[]);
    let names: Vec<_> = parts.iter().map(|part| part.name.to_plain()).collect();
    assert_eq!(names, ["Violin", "Violin 2", "1"]);
}

#[test]
fn measures_are_fitted_locked_and_freed() {
    let mut editor = duo();
    let before = Document::clone(editor.document());
    let all = measures(&editor);
    let fit = |from: usize, to: usize, count| LayoutEdit::FitMeasures {
        from: all[from],
        to: all[to],
        count,
    };
    let system = SystemStart::System;
    run(&mut editor, fit(0, 7, 3)).unwrap();
    let locked = [(0, system, true), (3, system, true), (6, system, true)];
    assert_eq!(
        starts(&editor),
        [&locked[..], &[(8, system, false)]].concat()
    );

    // A measure moves to the system before. Pages stay where they were turned.
    run(&mut editor, LayoutEdit::Break(all[3], SystemStart::Page)).unwrap();
    let moved = LayoutEdit::Systems {
        starts: vec![all[0], all[4]],
        until: Some(all[6]),
    };
    run(&mut editor, moved).unwrap();
    let places: Vec<_> = starts(&editor).iter().map(|own| own.0).collect();
    assert_eq!(places, [0, 4, 6, 8]);

    run(&mut editor, LayoutEdit::Unlock(vec![all[6]])).unwrap();
    let places: Vec<_> = starts(&editor).iter().map(|own| own.0).collect();
    assert_eq!(places, [0, 4]);

    run(&mut editor, LayoutEdit::Break(all[9], SystemStart::Page)).unwrap();
    run(&mut editor, LayoutEdit::Redo).unwrap();
    assert_eq!(starts(&editor), [(9, SystemStart::Page, false)]);
    assert_eq!(
        run(&mut editor, LayoutEdit::Redo),
        Err(Refusal::NothingToDo)
    );
    assert_eq!(run(&mut editor, fit(5, 2, 1)), Err(Refusal::NotPossible));
    goes_both_ways(&mut editor, &before);
}

#[test]
fn a_system_that_is_resized_starts_where_it_did() {
    let mut editor = duo();
    let all = measures(&editor);
    let resize = |size| LayoutEdit::System(vec![all[4]], SystemEdit::Size(size));
    run(&mut editor, resize(Some(80))).unwrap();
    let own = settings(&editor, all[4]);
    assert_eq!((own.size, own.start), (Some(80), SystemStart::System));
    let refused = run(&mut editor, resize(Some(0)));
    assert_eq!(refused, Err(Refusal::NotPossible));

    let staff = editor.document().pieces[0].staves[1].id;
    let hide = SystemEdit::StaffVisible(staff, Some(false));
    run(&mut editor, LayoutEdit::System(vec![all[0]], hide)).unwrap();
    assert_eq!(settings(&editor, all[0]).staves.len(), 1);
    let show = SystemEdit::StaffVisible(staff, None);
    run(&mut editor, LayoutEdit::System(vec![all[0]], show)).unwrap();
    assert_eq!(settings(&editor, all[0]), SystemSettings::default());
}

#[test]
fn breaks_outlive_the_measure_they_are_at() {
    let mut editor = duo();
    let before = Document::clone(editor.document());
    let all = measures(&editor);
    let blank = LayoutEdit::BlankPages {
        before: Some(all[4]),
        count: 1,
    };
    run(&mut editor, blank).unwrap();
    let indent = SystemEdit::IndentLeft(Some(Length::from_mm(9)));
    run(&mut editor, LayoutEdit::System(vec![all[0]], indent)).unwrap();
    editor
        .run(&Command::DeleteMeasures(vec![all[4], all[5]]))
        .unwrap();
    assert_eq!(starts(&editor), [(4, SystemStart::Page, false)]);
    let new = settings(&editor, all[6]);
    assert_eq!(new.blank_pages, 1);

    // What was set for the first system stays there.
    let insert = Command::InsertMeasures {
        before: all[0],
        count: 2,
    };
    editor.run(&insert).unwrap();
    let first = measures(&editor)[0];
    assert!(settings(&editor, first).indent_left.is_some());
    assert_eq!(settings(&editor, all[0]), SystemSettings::default());
    goes_both_ways(&mut editor, &before);
}

#[test]
fn what_is_moved_in_a_part_can_follow_the_score_again() {
    let mut editor = duo();
    write(&mut editor, 0, "C4:4 D4:4");
    let all = generated(editor.document());
    editor.run(&Command::SetParts(all)).unwrap();
    let before = Document::clone(editor.document());
    let entry = editor.document().pieces[0].entries().next().unwrap().2.id;
    let stem = Element::Stem(entry);
    let by = |evpu| Offset {
        x: Length::ZERO,
        y: Length::from_evpu(evpu),
    };
    let steps = editor.undo_steps().len();
    let [score, part] = [0, 1].map(|index| editor.document().layouts[index].id);
    let mut shift = |layout, edit| editor.run(&Command::EditLayout { layout, edit });
    let to = |offset| LayoutEdit::Move(stem, Handle::End, offset);
    shift(score, to(Some(by(12)))).unwrap();
    shift(part, to(Some(by(0)))).unwrap();
    let moved = |editor: &Editor, index: usize| {
        let document = editor.document();
        document.adjustment(&document.layouts[index], stem, Handle::End)
    };
    assert_eq!(
        [0, 1].map(|index| moved(&editor, index)),
        [12, 0].map(|y| Some(by(y)))
    );

    let relink = Command::EditLayout {
        layout: part,
        edit: LayoutEdit::PutBack(vec![stem]),
    };
    editor.run(&relink).unwrap();
    assert_eq!(moved(&editor, 1), Some(by(12)));
    assert_eq!(editor.run(&relink), Err(Refusal::NothingToDo));
    while editor.undo_steps().len() > steps {
        editor.undo();
    }
    assert_eq!(**editor.document(), before);
}

#[test]
fn commands_that_go_to_a_layout_and_back_can_be_undone() {
    let mut editor = duo();
    let before = Document::clone(editor.document());
    let layout = score(&editor);
    let name = |name: &str| Command::EditLayout {
        layout,
        edit: LayoutEdit::Name(Text::from(name)),
    };
    let all = [
        name("A"),
        Command::SetParts(generated(&before)),
        name("Score"),
    ];
    editor.run_all(&all).unwrap();
    let is_score = |layout: &Layout| layout.name.to_plain() == "Score";
    assert!(is_score(&editor.document().layouts[0]));
    editor.undo();
    assert_eq!(editor.document().layouts, before.layouts);
}

#[test]
fn a_set_width_goes_when_the_notes_change() {
    let mut editor = duo();
    let all = measures(&editor);
    let width = LayoutEdit::MeasureWidth(all[..2].to_vec(), Some(Length::from_evpu(500)));
    run(&mut editor, width).unwrap();
    let widths = |editor: &Editor| {
        let document = editor.document();
        let own = &document.layouts[0].pieces[&document.pieces[0].id];
        own.measure_widths.keys().copied().collect::<Vec<_>>()
    };
    let before = Document::clone(editor.document());
    let entry = NewEntry::notes(Quarter, &[Pitch::new(Step::C, Alteration::NATURAL, 4)]);
    let place = place(&editor, 0, Fraction::ZERO);
    let done = editor.run(&Command::Enter { place, entry }).unwrap();
    assert_eq!(widths(&editor), [all[1]]);
    // The other pages stay as they are.
    assert_eq!(done.changed, Changed::Measures([all[0]].into()));
    let after = Document::clone(editor.document());
    editor.undo();
    assert_eq!(editor.document().layouts, before.layouts);
    editor.redo();
    assert_eq!(**editor.document(), after);
}

#[test]
fn texts_come_change_and_go() {
    let mut document = (**duo().document()).clone();
    document.add_usual_texts();
    let mut editor = Editor::new(document.clone());
    let ids = |editor: &Editor| -> Vec<MarkId> {
        let texts = editor.document().layouts[0].texts.iter();
        texts.map(|text| text.id).collect()
    };
    let usual = ids(&editor);

    let mut new = editor.document().layouts[0].texts[0].clone();
    new.text = Text::plain("For Clara");
    run(&mut editor, LayoutEdit::AddText(new.clone())).expect("a new text");
    let own = *ids(&editor).last().expect("the new text");
    assert!(!usual.contains(&own));

    new.id = own;
    new.last_page = None;
    run(&mut editor, LayoutEdit::Text(new.clone())).expect("on all pages");
    assert_eq!(editor.document().layouts[0].texts.last(), Some(&new));
    // Backwards is no range of pages.
    (new.first_page, new.last_page) = (3, Some(2));
    let refused = run(&mut editor, LayoutEdit::Text(new.clone()));
    assert_eq!(refused, Err(Refusal::NotPossible));

    run(&mut editor, LayoutEdit::DeleteTexts(vec![own, usual[0]])).expect("two less");
    assert_eq!(ids(&editor), usual[1..]);
    new.last_page = None;
    assert_eq!(run(&mut editor, LayoutEdit::Text(new)), Err(Refusal::Gone));

    let piece = &editor.document().pieces[0];
    let mut info = piece.info.clone();
    info.title = "Romance".to_owned();
    let named = Command::Info(piece.id, info);
    editor.run(&named).expect("a title");
    assert_eq!(editor.document().pieces[0].info.title, "Romance");
    goes_both_ways(&mut editor, &document);
}

#[test]
fn indents_leave_room_for_the_music() {
    let mut editor = duo();
    let before = Document::clone(editor.document());
    let all = measures(&editor);
    let starts = vec![all[0], all[4]];
    for edit in [
        SystemEdit::IndentLeft(Some(Length::from_mm(500))),
        SystemEdit::Distance(Some(Length::from_mm(5000))),
    ] {
        let edit = LayoutEdit::System(starts.clone(), edit);
        assert_eq!(run(&mut editor, edit), Err(Refusal::NotPossible));
        assert_eq!(**editor.document(), before);
    }
    // Music may reach into the margins.
    let edit = SystemEdit::IndentLeft(Some(Length::from_mm(-9)));
    run(&mut editor, LayoutEdit::System(starts, edit)).unwrap();
    goes_both_ways(&mut editor, &before);
}

#[test]
fn what_was_moved_is_found_by_where_it_is() {
    let mut editor = duo();
    write(&mut editor, 0, "C4:4 D4:4 E4:4 F4:4");
    write(&mut editor, 1, "G4:4");
    editor
        .run(&Command::SetParts(generated(editor.document())))
        .unwrap();
    let document = editor.document();
    let entries: Vec<_> = document.pieces[0].entries().map(|own| own.2.id).collect();
    let part = document.layouts[1].id;
    let bars = measures(&editor);
    let staff = document.pieces[0].staves[0].id;
    let all = [
        Element::Stem(entries[1]),
        Element::Stem(entries[4]),
        Element::MeasureNumber(bars[0]),
    ];
    let offset = Offset {
        x: Length::ZERO,
        y: Length::from_evpu(8),
    };
    for element in all {
        let edit = LayoutEdit::Move(element, Handle::End, Some(offset));
        let command = Command::EditLayout { layout: part, edit };
        editor.run(&command).unwrap();
    }
    let document = editor.document();
    assert_eq!(moved(document, part, None), all.into());
    assert!(moved(document, document.layouts[0].id, None).is_empty());
    let region = |index: usize| Region {
        staves: vec![staff],
        from: (bars[index], Fraction::ZERO),
        to: (bars[index], Fraction::new(1, 1)),
    };
    let first = moved(document, part, Some(&region(0)));
    assert_eq!(first, [all[0], all[2]].into());
    let second = moved(document, part, Some(&region(1)));
    assert_eq!(second, [all[1]].into());
}

use melodia_model::{
    Expression, ExpressionKind, Family, GroupSymbol, InstrumentId, KeySignature, LyricLine,
    NewInstrument, NewScore, NewTempo, PageFormat, PieceInfo, Position, Scope, Sound,
    StaffAttributes, StaffId, Text, WaitingLyrics,
};

use super::*;

fn instrument(name: &str, clefs: &[Clef], family: Family) -> NewInstrument {
    NewInstrument {
        name: name.to_owned(),
        short_name: name[..2].to_owned(),
        clefs: clefs.to_vec(),
        lines: 5,
        transposition: Interval::UNISON,
        sound: Sound::Program(0),
        family,
    }
}

/// Flute, oboe, piano, violin, viola and cello.
fn ensemble() -> Editor {
    let one = |name, family| instrument(name, &[Clef::TREBLE], family);
    let new = NewScore {
        info: PieceInfo::default(),
        instruments: vec![
            one("Flute", Family::Woodwind),
            one("Oboe", Family::Woodwind),
            instrument("Piano", &[Clef::TREBLE, Clef::BASS], Family::Keyboard),
            one("Violin", Family::Strings),
            one("Viola", Family::Strings),
            one("Cello", Family::Strings),
        ],
        key: KeySignature::default(),
        time: TimeSignature::new(4, Quarter),
        pickup: None,
        tempo: NewTempo::default(),
        measures: 2,
        page: PageFormat::default(),
    };
    Editor::new(new.document())
}

fn id(editor: &Editor, name: &str) -> InstrumentId {
    let mut all = editor.document().pieces[0].instruments.iter();
    all.find(|one| one.name.to_plain() == name).unwrap().id
}

fn staves(editor: &Editor, name: &str) -> Vec<StaffId> {
    let mut all = editor.document().pieces[0].instruments.iter();
    let found = all.find(|one| one.name.to_plain() == name);
    found.unwrap().staves.clone()
}

/// The first letters of the instruments, with brackets `[ ]` and braces `{ }`
/// where they stand.
fn layout(editor: &Editor) -> String {
    let piece = &editor.document().pieces[0];
    let mut text = String::new();
    for staff in &piece.staves {
        let signs = |ends: bool| {
            let groups = piece.groups.iter();
            let at_end = groups
                .filter(move |group| (if ends { group.last } else { group.first }) == staff.id);
            at_end.map(move |group| match (group.symbol, ends) {
                (GroupSymbol::Bracket, false) => '[',
                (GroupSymbol::Bracket, true) => ']',
                (_, false) => '{',
                (_, true) => '}',
            })
        };
        text.extend(signs(false));
        let name = piece.instrument_of(staff.id).unwrap().name.to_plain();
        text.push_str(&name[..2]);
        text.extend(signs(true));
    }
    text
}

#[track_caller]
fn is_undone(editor: &mut Editor, before: &Document) {
    editor.undo().unwrap();
    // New identities are not given back.
    assert_eq!(editor.document().pieces, before.pieces);
    assert_eq!(editor.document().layouts, before.layouts);
}

#[test]
fn a_new_instrument_shares_the_bracket_of_its_family() {
    let mut editor = ensemble();
    assert_eq!(layout(&editor), "[FlOb]{PiPi}[ViViCe]");
    let before = editor.document().clone();
    let piece = before.pieces[0].id;
    let mut add = |name, at, family, beside: Option<&str>| {
        let beside = beside.map(|name| id(&editor, name));
        let clefs: &[Clef] = if name == "Harp" {
            &[Clef::TREBLE, Clef::BASS]
        } else {
            &[Clef::TREBLE]
        };
        let instrument = instrument(name, clefs, family);
        let command = Command::AddInstrument {
            piece,
            at,
            instrument,
            beside,
        };
        editor.run(&command).unwrap();
        layout(&editor)
    };
    let family = Family::Woodwind;
    assert_eq!(
        add("Bassoon", 2, family, Some("Oboe")),
        "[FlObBa]{PiPi}[ViViCe]"
    );
    assert_eq!(
        add("Harp", 4, Family::Keyboard, Some("Piano")),
        "[FlObBa]{PiPi}{HaHa}[ViViCe]"
    );
    assert_eq!(
        add("Timpani", 0, Family::Percussion, None),
        "Ti[FlObBa]{PiPi}{HaHa}[ViViCe]"
    );
    assert_eq!(
        add("Drum", 1, Family::Percussion, Some("Timpani")),
        "[TiDr][FlObBa]{PiPi}{HaHa}[ViViCe]"
    );
    for _ in 0..3 {
        editor.undo().unwrap();
    }
    is_undone(&mut editor, &before);
}

#[test]
fn an_instrument_goes_with_everything_on_its_staves() {
    let mut editor = ensemble();
    let measures: Vec<_> = editor.document().pieces[0].measures.clone();
    let [upper, lower] = staves(&editor, "Piano")[..] else {
        panic!("two staves");
    };
    let flute = staves(&editor, "Flute")[0];
    let mut entries = Vec::new();
    for (measure, staff) in [(0, flute), (0, upper), (1, upper)] {
        let place = Place {
            staff,
            ..place(&editor, measure, Fraction::ZERO)
        };
        let entry = read("C5:2");
        let done = editor.run(&Command::Enter { place, entry }).unwrap();
        entries.push(done.entry.unwrap());
    }
    // Slurs, a hairpin, a dynamic and a note across staves.
    let mut document = Document::clone(editor.document());
    let ids = &mut document.ids;
    let line = |ids: &mut melodia_model::Ids, start, end| Line {
        id: ids.next(),
        kind: LineKind::Slur(LineStyle::Solid),
        start,
        end,
        placement: Placement::Auto,
    };
    let at = |staff, measure: usize| {
        Anchor::Position(Position {
            staff,
            measure: measures[measure].id,
            at: Fraction::ZERO,
        })
    };
    let kept = line(ids, at(flute, 0), at(flute, 1));
    let gone = [
        line(ids, Anchor::Entry(entries[1]), Anchor::Entry(entries[2])),
        line(ids, at(flute, 0), at(lower, 1)),
    ];
    let piece = &mut document.pieces[0];
    piece.lines = [vec![kept.clone()], gone.to_vec()].concat();
    let mark = |ids: &mut melodia_model::Ids, scope| Expression {
        id: ids.next(),
        scope,
        at: Fraction::ZERO,
        kind: ExpressionKind::Technique(Text::plain("dolce")),
        placement: Placement::Auto,
        hidden: false,
    };
    let marks = [Scope::Piece, Scope::Staff(flute), Scope::Staff(lower)];
    let marks = marks.map(|scope| mark(ids, scope));
    piece.measures[1].expressions = marks.to_vec();
    piece.measures[0].staff_mut(flute).layers[0].first[0].notes[0].cross_staff = Some(upper);
    let words = |staff| WaitingLyrics {
        staff,
        layer: 0,
        second: false,
        line: LyricLine::Verse(1),
        text: "A-men".to_owned(),
    };
    piece.waiting_lyrics = vec![words(flute), words(lower)];
    let mut editor = Editor::new(document.clone());

    let remove = Command::RemoveInstruments(vec![id(&editor, "Piano")]);
    editor.run(&remove).unwrap();
    assert_eq!(layout(&editor), "[FlOb][ViViCe]");
    let piece = &editor.document().pieces[0];
    assert_eq!(piece.lines, [kept]);
    assert_eq!(piece.measures[1].expressions, marks[..2]);
    assert_eq!(piece.waiting_lyrics, [words(flute)]);
    let first = &piece.measures[0].music;
    assert!(!first.contains_key(&upper));
    assert_eq!(first[&flute].layers[0].first[0].notes[0].cross_staff, None);
    is_undone(&mut editor, &document);
}

#[test]
fn a_bracket_shrinks_with_its_instruments() {
    let mut editor = ensemble();
    let remove = Command::RemoveInstruments(vec![id(&editor, "Cello"), id(&editor, "Oboe")]);
    editor.run(&remove).unwrap();
    assert_eq!(layout(&editor), "Fl{PiPi}[ViVi]");
    let names = ["Flute", "Piano", "Violin", "Viola"];
    let all = names.map(|name| id(&editor, name)).to_vec();
    let result = editor.run(&Command::RemoveInstruments(all));
    assert_eq!(result.unwrap_err(), Refusal::NotPossible);
    assert_eq!(layout(&editor), "Fl{PiPi}[ViVi]");
}

#[test]
fn an_instrument_moves_with_its_staves_and_changes_groups() {
    let mut editor = ensemble();
    let before = editor.document().clone();
    let mut step = |name, to| {
        let instrument = id(&editor, name);
        editor
            .run(&Command::MoveInstrument { instrument, to })
            .unwrap();
        layout(&editor)
    };
    // Within its bracket, into another one, and out of it.
    assert_eq!(step("Flute", 1), "[ObFl]{PiPi}[ViViCe]");
    assert_eq!(step("Flute", 3), "Ob{PiPi}[ViFlViCe]");
    assert_eq!(step("Piano", 5), "Ob[ViFlViCe]{PiPi}");
    assert_eq!(step("Cello", 0), "CeOb[ViFlVi]{PiPi}");
    for _ in 0..3 {
        editor.undo().unwrap();
    }
    is_undone(&mut editor, &before);
    let instrument = id(&editor, "Flute");
    let result = editor.run(&Command::MoveInstrument { instrument, to: 6 });
    assert_eq!(result.unwrap_err(), Refusal::NotPossible);
}

#[test]
fn an_instrument_becomes_another_one() {
    let mut editor = ensemble();
    let before = editor.document().clone();
    let instrument = id(&editor, "Violin");
    let mut clarinet = self::instrument("Clarinet", &[Clef::TREBLE], Family::Woodwind);
    clarinet.transposition = Interval {
        steps: 1,
        semitones: 2,
    };
    let edit = InstrumentEdit::Become(clarinet);
    editor
        .run(&Command::EditInstrument { instrument, edit })
        .unwrap();
    let piece = &editor.document().pieces[0];
    assert_eq!(piece.instruments[3].transposition.steps, 1);
    assert_eq!(piece.instruments[3].name, Text::plain("Clarinet"));
    is_undone(&mut editor, &before);
}

#[test]
fn a_staff_gets_another_clef_and_other_lines() {
    let mut editor = ensemble();
    let staff = staves(&editor, "Cello")[0];
    let run = |editor: &mut Editor, edit| editor.run(&Command::EditStaff { staff, edit });
    run(&mut editor, StaffEdit::Clef(Clef::BASS)).unwrap();
    let mut attributes = StaffAttributes {
        lines: 1,
        ..StaffAttributes::default()
    };
    run(&mut editor, StaffEdit::Attributes(attributes.clone())).unwrap();
    let now = editor.document().pieces[0].staff(staff).unwrap();
    assert_eq!((now.clef, now.attributes.lines), (Clef::BASS, 1));
    attributes.size = 0;
    let result = run(&mut editor, StaffEdit::Attributes(attributes));
    assert_eq!(result.unwrap_err(), Refusal::NotPossible);
    let result = run(&mut editor, StaffEdit::Clef(Clef::BASS));
    assert_eq!(result.unwrap_err(), Refusal::NothingToDo);
}

#[test]
fn the_score_and_its_parts_follow_the_instruments() {
    let mut editor = ensemble();
    let parts = missing_parts(editor.document(), &[]);
    let parts = parts
        .into_iter()
        .map(|part| PartEdit { layout: None, part });
    editor.run(&Command::SetParts(parts.collect())).unwrap();
    let piece = editor.document().pieces[0].id;
    let all: Vec<StaffId> = (editor.document().pieces[0].staves.iter())
        .map(|staff| staff.id)
        .collect();
    let score = editor.document().layouts[0].id;
    let edit = LayoutEdit::Staves(piece, Some(all.clone()));
    let layout = Command::EditLayout {
        layout: score,
        edit,
    };
    editor.run(&layout).unwrap();
    let shown = |editor: &Editor| {
        let score = &editor.document().layouts[0];
        score.pieces[&piece].staves.clone().unwrap()
    };

    let before = editor.document().clone();
    let gone = Command::RemoveInstruments(vec![id(&editor, "Oboe")]);
    editor.run(&gone).unwrap();
    let names = editor.document().layouts.iter().skip(1);
    let names: Vec<String> = names.map(|part| part.name.to_plain()).collect();
    assert_eq!(names, ["Flute", "Piano", "Violin", "Viola", "Cello"]);
    assert_eq!(shown(&editor), [&all[..1], &all[2..]].concat());
    is_undone(&mut editor, &before);

    editor
        .run(&Command::AddInstrument {
            piece,
            at: 1,
            instrument: instrument("Harp", &[Clef::TREBLE, Clef::BASS], Family::Keyboard),
            beside: None,
        })
        .unwrap();
    let harp = staves(&editor, "Harp");
    assert_eq!(shown(&editor), [&all[..1], &harp, &all[1..]].concat());
    is_undone(&mut editor, &before);

    let to_top = Command::MoveInstrument {
        instrument: id(&editor, "Cello"),
        to: 0,
    };
    editor.run(&to_top).unwrap();
    assert_eq!(shown(&editor), [&all[6..], &all[..6]].concat());
    is_undone(&mut editor, &before);
}

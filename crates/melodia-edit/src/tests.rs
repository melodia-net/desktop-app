use melodia_model::NoteValue::{Eighth, Half, Quarter, Whole};
use melodia_model::{
    Alteration, Anchor, ArticulationKind, Barline, Clef, Document, Duration, Ending, EntryId,
    ExpressionKind, Fraction, Grace, Interval, KeyChange, KeySignature, Line, LineKind, LineStyle,
    MeasureId, Mode, NoteId, NoteValue, Pitch, Placement, Position, StemDirection, Step, Tie,
    TimeSignature, Tuplet, timed,
};

use super::*;

mod clip;
mod lines;
mod marks;
mod pages;
mod signatures;
mod simple;
mod speedy;
mod utilities;
mod words;

/// A score of one staff with four measures, which starts with some music.
///
/// Music is written like `C4:4 D4:8. -:8 (3 E4:8 F4:8 G4:8`: a pitch or a dash
/// for a rest, then the length. `(3` starts a triplet of the next length.
fn score(music: &str) -> Editor {
    let mut editor = Editor::new(Document::with_instrument("", &[Clef::TREBLE], 4));
    write(&mut editor, 0, music);
    editor
}

fn write(editor: &mut Editor, measure: usize, music: &str) {
    let mut at = Fraction::ZERO;
    let mut in_tuplet = None;
    for word in music.split(' ').filter(|word| !word.is_empty()) {
        if word == "(3" {
            in_tuplet = Some(3);
            continue;
        }
        let entry = read(word);
        let mut length = entry.duration.length();
        let place = place(editor, measure, at);
        let command = if in_tuplet == Some(3) {
            let tuplet = triplet(entry.duration.value);
            Command::EnterTuplet {
                place,
                tuplet,
                entry,
            }
        } else {
            Command::Enter { place, entry }
        };
        editor.run(&command).unwrap();
        if let Some(left) = in_tuplet {
            length = length * Fraction::new(2, 3);
            in_tuplet = (left > 1).then_some(left - 1);
        }
        at += length;
    }
}

const MAJOR_THIRD: Interval = Interval {
    steps: 2,
    semitones: 4,
};

fn triplet(unit: NoteValue) -> Tuplet {
    Tuplet::new(3, 2, unit)
}

fn read(word: &str) -> NewEntry {
    let (name, length) = word.split_once(':').unwrap();
    let dots = length.matches('.').count();
    let value: i64 = length.trim_end_matches('.').parse().unwrap();
    let value = Duration::from_length(Fraction::new(1, value))
        .unwrap()
        .value;
    let duration = Duration::dotted(value, u8::try_from(dots).unwrap());
    if name == "-" {
        return NewEntry::rest(duration);
    }
    NewEntry::notes(duration, &[pitch(name)])
}

fn pitch(name: &str) -> Pitch {
    let step = "CDEFGAB".find(&name[..1]).unwrap();
    let alteration = match &name[1..name.len() - 1] {
        "#" => Alteration::SHARP,
        "b" => Alteration::FLAT,
        _ => Alteration::NATURAL,
    };
    let octave = name[name.len() - 1..].parse().unwrap();
    Pitch::new(Step::ALL[step], alteration, octave)
}

fn measure_id(editor: &Editor, measure: usize) -> MeasureId {
    editor.document().pieces[0].measures[measure].id
}

fn place(editor: &Editor, measure: usize, at: Fraction) -> Place {
    let staff = editor.document().pieces[0].staves[0].id;
    Place::new(staff, measure_id(editor, measure), at)
}

/// The first voice of a measure in the same words as [`score`]. A tuplet only
/// shows in where the notes start.
fn show(editor: &Editor, measure: usize) -> String {
    let words: Vec<_> = first_voice(editor, measure).iter().map(word).collect();
    words.join(" ")
}

fn first_voice(editor: &Editor, measure: usize) -> &[melodia_model::Entry] {
    let piece = &editor.document().pieces[0];
    let music = piece.measures[measure].music.get(&piece.staves[0].id);
    music.map_or(&[], |music| &music.layers[0].first)
}

fn word(entry: &melodia_model::Entry) -> String {
    let notes: Vec<_> = entry.notes.iter().map(|note| name(note.pitch)).collect();
    let tie = entry.notes.iter().any(|note| note.tie.is_some());
    let name = if notes.is_empty() {
        "-".to_owned()
    } else {
        notes.join("+")
    };
    let grace = if entry.grace.is_some() { "~" } else { "" };
    let start = if entry.tuplets.is_empty() { "" } else { "(3 " };
    let tie = if tie { "_" } else { "" };
    let value = Fraction::WHOLE / entry.duration.value.length();
    let dots = ".".repeat(usize::from(entry.duration.dots));
    format!("{start}{grace}{name}:{}{dots}{tie}", value.numerator())
}

fn name(pitch: Pitch) -> String {
    let sign = ["bb", "b", "", "#", "##"]
        [usize::try_from(pitch.alteration.in_quarter_tones() / 2 + 2).unwrap()];
    format!("{:?}{sign}{}", pitch.step, pitch.octave)
}

fn entry_at(editor: &Editor, measure: usize, index: usize) -> EntryId {
    first_voice(editor, measure)[index].id
}

fn note_at(editor: &Editor, measure: usize, index: usize) -> NoteId {
    first_voice(editor, measure)[index].notes[0].id
}

fn enter(editor: &mut Editor, at: (i64, i64), word: &str) -> Result<Done, Refusal> {
    let place = place(editor, 0, Fraction::new(at.0, at.1));
    let entry = read(word);
    editor.run(&Command::Enter { place, entry })
}

fn edit(editor: &mut Editor, index: usize, edit: EntryEdit) -> Result<Done, Refusal> {
    let entries = vec![entry_at(editor, 0, index)];
    editor.run(&Command::EditEntries { entries, edit })
}

fn edit_note(editor: &mut Editor, index: usize, edit: NoteEdit) -> Result<Done, Refusal> {
    let notes = vec![note_at(editor, 0, index)];
    editor.run(&Command::EditNotes { notes, edit })
}

#[test]
fn notes_follow_each_other() {
    let editor = score("C4:4 D4:8. E4:16 F4:2");
    assert_eq!(show(&editor, 0), "C4:4 D4:8. E4:16 F4:2");
}

#[test]
fn entering_later_fills_the_time_before_with_rests() {
    let mut editor = score("");
    enter(&mut editor, (5, 8), "C4:8").unwrap();
    assert_eq!(show(&editor, 0), "-:2 -:8 C4:8");
}

#[test]
fn entering_over_music_keeps_what_follows_in_time() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    enter(&mut editor, (1, 4), "G4:8").unwrap();
    assert_eq!(show(&editor, 0), "C4:4 G4:8 -:8 E4:4 F4:4");
    enter(&mut editor, (1, 4), "A4:4.").unwrap();
    assert_eq!(show(&editor, 0), "C4:4 A4:4. -:8 F4:4");
}

#[test]
fn entering_inside_a_long_note_shortens_it() {
    let mut editor = score("C4:1");
    enter(&mut editor, (5, 8), "D4:8").unwrap();
    assert_eq!(show(&editor, 0), "C4:2_ C4:8 D4:8 -:4");
}

#[test]
fn a_measure_takes_no_more_than_it_holds() {
    let mut editor = score("C4:2 D4:4");
    let before = editor.document().pieces.clone();
    assert_eq!(enter(&mut editor, (3, 4), "E4:2"), Err(Refusal::TooLong));
    assert_eq!(enter(&mut editor, (1, 1), "E4:4"), Err(Refusal::TooLong));
    let longer = EntryEdit::Duration(Whole.into());
    assert_eq!(edit(&mut editor, 0, longer), Err(Refusal::TooLong));
    assert_eq!(editor.document().pieces, before);
    assert_eq!(editor.undo_steps().len(), 2);
}

#[test]
fn a_longer_note_moves_the_rest_and_only_pushes_out_rests() {
    let mut editor = score("C4:4 D4:4 -:2");
    edit(&mut editor, 0, EntryEdit::Duration(Half.into())).unwrap();
    assert_eq!(show(&editor, 0), "C4:2 D4:4 -:4");
    let longer = EntryEdit::Duration(Duration::dotted(Half, 1));
    edit(&mut editor, 0, longer).unwrap();
    assert_eq!(show(&editor, 0), "C4:2. D4:4");
}

#[test]
fn deleting_closes_the_gap_and_rests_fill_the_end_later() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    let second = entry_at(&editor, 0, 1);
    editor.run(&Command::Delete(vec![second])).unwrap();
    assert_eq!(show(&editor, 0), "C4:4 E4:4 F4:4");
    let voice = place(&editor, 0, Fraction::ZERO);
    editor.run(&Command::FillWithRests(vec![voice])).unwrap();
    assert_eq!(show(&editor, 0), "C4:4 E4:4 F4:4 -:4");
    let fill = Command::FillWithRests(vec![voice, place(&editor, 1, Fraction::ZERO)]);
    assert_eq!(editor.run(&fill), Err(Refusal::NothingToDo));
}

#[test]
fn a_triplet_stays_full() {
    let mut editor = score("(3 C4:8 D4:8 E4:8 F4:4");
    assert_eq!(show(&editor, 0), "(3 C4:8 D4:8 E4:8 F4:4");
    // A quarter inside takes the time of two eighths.
    enter(&mut editor, (1, 12), "G4:4").unwrap();
    assert_eq!(show(&editor, 0), "(3 C4:8 G4:4 F4:4");
    assert_eq!(enter(&mut editor, (1, 12), "G4:2"), Err(Refusal::TooLong));
    let long = entry_at(&editor, 0, 1);
    editor.run(&Command::Delete(vec![long])).unwrap();
    assert_eq!(show(&editor, 0), "(3 C4:8 -:8 -:8 F4:4");
    // The triplet still begins when its first note goes.
    editor.undo();
    let first = entry_at(&editor, 0, 0);
    editor.run(&Command::Delete(vec![first])).unwrap();
    assert_eq!(show(&editor, 0), "(3 G4:4 -:8 F4:4");
    editor.run(&Command::Delete(vec![long])).unwrap();
    assert_eq!(show(&editor, 0), "F4:4");
}

#[test]
fn a_note_that_was_entered_can_start_a_triplet() {
    let mut editor = score("C4:4 D4:8");
    let entry = entry_at(&editor, 0, 1);
    let tuplet = triplet(Eighth);
    editor.run(&Command::StartTuplet { entry, tuplet }).unwrap();
    assert_eq!(show(&editor, 0), "C4:4 (3 D4:8 -:8 -:8");
    enter(&mut editor, (1, 3), "E4:8").unwrap();
    enter(&mut editor, (5, 12), "F4:8").unwrap();
    assert_eq!(show(&editor, 0), "C4:4 (3 D4:8 E4:8 F4:8");
}

#[test]
fn grace_notes_take_no_time_and_belong_to_the_next_note() {
    let mut editor = score("C4:4 D4:4 E4:4 F4:4");
    let mut entry = read("G4:8");
    entry.grace = Some(Grace { slashed: true });
    let place = place(&editor, 0, Fraction::new(1, 4));
    editor.run(&Command::Enter { place, entry }).unwrap();
    assert_eq!(show(&editor, 0), "C4:4 ~G4:8 D4:4 E4:4 F4:4");
    // Another first note leaves it alone. Another second note does too.
    enter(&mut editor, (0, 1), "A4:4").unwrap();
    enter(&mut editor, (1, 4), "B4:4").unwrap();
    assert_eq!(show(&editor, 0), "A4:4 ~G4:8 B4:4 E4:4 F4:4");
    // Back to an ordinary note, it finds no room.
    let ordinary = EntryEdit::Grace(None);
    assert_eq!(edit(&mut editor, 1, ordinary), Err(Refusal::TooLong));
}

#[test]
fn chords_grow_and_shrink() {
    let mut editor = score("C4:4 -:4");
    let entry = entry_at(&editor, 0, 0);
    let pitches = vec![pitch("G4"), pitch("E4"), pitch("C4")];
    let done = editor.run(&Command::AddNotes { entry, pitches }).unwrap();
    assert_eq!(show(&editor, 0), "C4+E4+G4:4 -:4");
    let middle = done.note.unwrap();
    editor.run(&Command::DeleteNotes(vec![middle])).unwrap();
    assert_eq!(show(&editor, 0), "C4+G4:4 -:4");
    let notes = first_voice(&editor, 0)[0].notes.iter();
    let notes = notes.map(|note| note.id).collect();
    editor.run(&Command::DeleteNotes(notes)).unwrap();
    assert_eq!(show(&editor, 0), "-:4");
}

#[test]
fn tied_notes_move_together() {
    let mut editor = score("C4:4 C4:4 C4:2");
    let tie = NoteEdit::Tie(Some(Tie::default()));
    edit_note(&mut editor, 0, tie).unwrap();
    edit_note(&mut editor, 1, tie).unwrap();
    edit_note(&mut editor, 0, NoteEdit::Semitones(1)).unwrap();
    assert_eq!(show(&editor, 0), "C#4:4_ C#4:4_ C#4:2");
    // Both chosen, they still move once.
    let notes = vec![note_at(&editor, 0, 0), note_at(&editor, 0, 1)];
    let edit = NoteEdit::Steps(1);
    editor.run(&Command::EditNotes { notes, edit }).unwrap();
    assert_eq!(show(&editor, 0), "D4:4_ D4:4_ D4:2");
}

#[test]
fn notes_have_limits() {
    let mut editor = score("C#4:4");
    edit_note(&mut editor, 0, NoteEdit::Semitones(1)).unwrap();
    assert_eq!(show(&editor, 0), "C##4:4");
    for edit in [
        NoteEdit::Semitones(1),
        NoteEdit::Octaves(9),
        NoteEdit::Octaves(-8),
    ] {
        assert_eq!(edit_note(&mut editor, 0, edit), Err(Refusal::OutOfRange));
    }
}

fn with_key(editor: Editor, fifths: i8, transposition: Interval) -> Editor {
    let mut document = (**editor.document()).clone();
    let key = KeySignature {
        fifths,
        mode: Mode::Major,
    };
    document.pieces[0].measures[0].key = Some(KeyChange { key, hidden: false });
    document.pieces[0].instruments[0].transposition = transposition;
    Editor::new(document)
}

#[test]
fn a_click_means_the_note_that_the_key_and_the_measure_say() {
    let editor = with_key(score("F4:4 C#4:4"), 1, Interval::UNISON);
    let read = |at: (i64, i64), line| {
        let place = place(&editor, 0, Fraction::new(at.0, at.1));
        name(pitch_at(editor.document(), place, line).unwrap())
    };
    // F is sharp in this key, until a natural says otherwise.
    assert_eq!(read((0, 1), 31), "F#4");
    assert_eq!(read((1, 4), 31), "F4");
    assert_eq!(read((1, 4), 38), "F#5");
    assert_eq!(read((1, 4), 28), "C4");
    assert_eq!(read((1, 2), 28), "C#4");
}

#[test]
fn a_transposing_instrument_is_entered_as_it_reads() {
    let clarinet = Interval {
        steps: 1,
        semitones: 2,
    };
    let mut editor = with_key(score("D4:4"), 6, clarinet);
    // It sounds in F sharp major and is written in A flat major.
    let place = place(&editor, 0, Fraction::new(1, 4));
    let a_flat = pitch_at(editor.document(), place, 33).unwrap();
    assert_eq!(name(a_flat), "Gb4");
    // The written E gets a flat, so it sounds a tone below E flat.
    edit_note(&mut editor, 0, NoteEdit::Alteration(Alteration::FLAT)).unwrap();
    assert_eq!(show(&editor, 0), "Db4:4");
}

#[test]
fn notes_under_an_octave_line_are_entered_as_written() {
    let editor = score("C5:4 D5:4 E5:2");
    let mut document = (**editor.document()).clone();
    let id = document.ids.next();
    document.pieces[0].lines.push(Line {
        id,
        kind: LineKind::Octave(1),
        start: Anchor::Entry(entry_at(&editor, 0, 0)),
        end: Anchor::Entry(entry_at(&editor, 0, 1)),
        placement: Placement::Auto,
    });
    let read = |at| {
        let place = place(&editor, 0, Fraction::new(at, 4));
        name(pitch_at(&document, place, 28).unwrap())
    };
    assert_eq!(
        (read(0), read(1), read(2)),
        ("C5".into(), "C5".into(), "C4".into())
    );
}

fn with_slur(editor: Editor, from: usize, to: usize) -> Editor {
    let mut document = (**editor.document()).clone();
    let id = document.ids.next();
    document.pieces[0].lines.push(Line {
        id,
        kind: LineKind::Slur(LineStyle::Solid),
        start: Anchor::Entry(entry_at(&editor, 0, from)),
        end: Anchor::Entry(entry_at(&editor, 0, to)),
        placement: Placement::Auto,
    });
    Editor::new(document)
}

#[test]
fn a_slur_goes_with_its_notes_and_comes_back() {
    let mut editor = with_slur(score("C4:4 D4:4 E4:4"), 0, 1);
    let lines = |editor: &Editor| editor.document().pieces[0].lines.len();
    // Another note in the same place keeps it.
    enter(&mut editor, (1, 4), "F4:4").unwrap();
    assert_eq!(lines(&editor), 1);
    let entries = vec![entry_at(&editor, 0, 1)];
    editor.run(&Command::Delete(entries)).unwrap();
    assert_eq!(lines(&editor), 0);
    editor.undo();
    assert_eq!(lines(&editor), 1);
}

#[test]
fn only_the_measures_that_changed_are_named() {
    let mut editor = score("C4:4");
    let first = measure_id(&editor, 0);
    let done = enter(&mut editor, (1, 4), "D4:4").unwrap();
    assert_eq!(done.changed, Changed::Measures([first].into()));
    let piece_of = first;
    let add = Command::AddMeasures { piece_of, count: 1 };
    assert_eq!(editor.run(&add).unwrap().changed, Changed::Everything);
}

#[test]
fn a_final_barline_stays_at_the_end() {
    let mut editor = score("");
    let barlines = |editor: &Editor| -> Vec<bool> {
        let measures = editor.document().pieces[0].measures.iter();
        measures
            .map(|measure| measure.barline == Barline::Final)
            .collect()
    };
    let piece_of = measure_id(&editor, 0);
    editor
        .run(&Command::AddMeasures { piece_of, count: 2 })
        .unwrap();
    assert_eq!(barlines(&editor), [false, false, false, false, false, true]);
    let last = (1..6).map(|index| measure_id(&editor, index)).collect();
    editor.run(&Command::DeleteMeasures(last)).unwrap();
    assert_eq!(barlines(&editor), [true]);
    let only = Command::DeleteMeasures(vec![piece_of]);
    assert_eq!(editor.run(&only), Err(Refusal::NotPossible));
}

#[test]
fn time_and_key_outlive_their_measure() {
    let editor = with_key(score(""), 3, Interval::UNISON);
    let mut document = (**editor.document()).clone();
    document.pieces[0].measures[0].time = Some(TimeSignature::new(3, Quarter));
    let mut editor = Editor::new(document);
    let start = |editor: &Editor| {
        let first = &editor.document().pieces[0].measures[0];
        (first.time.clone(), first.key)
    };
    let before = start(&editor);
    let measure = measure_id(&editor, 0);
    editor.run(&Command::DeleteMeasures(vec![measure])).unwrap();
    assert_eq!(start(&editor), before);
    let before_all = measure_id(&editor, 0);
    let insert = Command::InsertMeasures {
        before: before_all,
        count: 2,
    };
    editor.run(&insert).unwrap();
    assert_eq!(start(&editor), before);
    assert_eq!(editor.document().pieces[0].measures[2].key, None);
}

#[test]
fn an_ending_keeps_to_its_measures() {
    let mut document = (**score("").document()).clone();
    let id = document.ids.next();
    document.pieces[0].measures[1].ending = Some(Ending {
        id,
        passes: vec![1],
        text: None,
        measures: 2,
        closed: true,
    });
    let mut editor = Editor::new(document);
    let endings = |editor: &Editor| -> Vec<u16> {
        let measures = editor.document().pieces[0].measures.iter();
        let length = |ending: &Ending| ending.measures;
        measures
            .map(|measure| measure.ending.as_ref().map_or(0, length))
            .collect()
    };
    let before = measure_id(&editor, 2);
    let insert = Command::InsertMeasures { before, count: 1 };
    editor.run(&insert).unwrap();
    assert_eq!(endings(&editor), [0, 3, 0, 0, 0]);
    let first = measure_id(&editor, 1);
    editor.run(&Command::DeleteMeasures(vec![first])).unwrap();
    assert_eq!(endings(&editor), [0, 2, 0, 0]);
    editor.run(&Command::DeleteMeasures(vec![before])).unwrap();
    assert_eq!(endings(&editor), [0, 1, 0]);
}

#[test]
fn a_second_voice_starts_where_it_is_needed() {
    let mut editor = score("C5:1");
    let mut place = place(&editor, 0, Fraction::new(1, 2));
    place.second = true;
    let entry = read("E4:4");
    editor.run(&Command::Enter { place, entry }).unwrap();
    place.at = Fraction::new(3, 4);
    let entry = read("F4:4");
    let done = editor.run(&Command::Enter { place, entry }).unwrap();
    let layer = |editor: &Editor| {
        let music = &editor.document().pieces[0].measures[0].music[&place.staff];
        music.layers[0].clone()
    };
    let second = layer(&editor).second;
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].at, Fraction::new(1, 2));
    let entries = vec![second[0].entries[0].id, done.entry.unwrap()];
    editor.run(&Command::Delete(entries)).unwrap();
    assert!(layer(&editor).second.is_empty());
}

#[test]
fn unsaved_changes_are_known() {
    let mut editor = score("");
    assert!(!editor.has_unsaved_changes());
    enter(&mut editor, (0, 1), "C4:4").unwrap();
    let state = editor.state();
    enter(&mut editor, (1, 4), "D4:4").unwrap();
    // The disk was slow, and the score has moved on.
    editor.saved(state);
    assert!(editor.has_unsaved_changes());
    editor.undo();
    assert!(!editor.has_unsaved_changes());
    editor.undo();
    enter(&mut editor, (0, 1), "C4:4").unwrap();
    assert!(editor.has_unsaved_changes());
}

#[test]
fn mixing_shows_nothing_and_can_be_undone() {
    let mut editor = score("");
    let instrument = editor.document().pieces[0].instruments[0].id;
    let mix = melodia_model::Mix {
        muted: true,
        ..Default::default()
    };
    let command = Command::Mix { instrument, mix };
    assert!(editor.run(&command).unwrap().changed.is_unseen());
    assert_eq!(editor.run(&command), Err(Refusal::NothingToDo));
    let now = |editor: &Editor| editor.document().pieces[0].instruments[0].mix;
    assert_eq!(now(&editor), mix);
    assert!(editor.undo().unwrap().is_unseen());
    assert_eq!(now(&editor), melodia_model::Mix::default());
    editor.redo();
    assert_eq!(now(&editor), mix);
}

/// Numbers that look random and are the same in every run.
struct Dice(u32);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        usize::try_from(self.0).unwrap() % sides
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> Option<T> {
        (!from.is_empty()).then(|| from[self.roll(from.len())])
    }
}

fn random_command(editor: &Editor, dice: &mut Dice) -> Option<Command> {
    let piece = &editor.document().pieces[0];
    let index = dice.roll(piece.measures.len());
    let measure = index;
    let entries: Vec<_> = piece.entries().map(|(_, _, entry)| entry.id).collect();
    let all_notes = piece.entries().flat_map(|(_, _, entry)| &entry.notes);
    let notes: Vec<_> = all_notes.map(|note| note.id).collect();
    let at = Fraction::new(i64::try_from(dice.roll(16)).unwrap(), 16);
    let mut place = place(editor, measure, at);
    // Often the start of an entry that is there, also in a tuplet.
    let timed = timed(Fraction::ZERO, first_voice(editor, measure));
    let starts: Vec<_> = timed.iter().map(|entry| entry.at).collect();
    if dice.roll(3) > 0 {
        place.at = dice.pick(&starts).unwrap_or(at);
    }
    place.layer = [0, 0, 0, 1][dice.roll(4)];
    place.second = dice.roll(5) == 0;
    let values = [NoteValue::N16th, Eighth, Quarter, Half, Whole];
    let duration = Duration::dotted(dice.pick(&values)?, u8::from(dice.roll(4) == 0));
    let line = 25 + i32::try_from(dice.roll(14)).unwrap();
    let pitch = pitch_at(editor.document(), place, line)?;
    let mut entry = NewEntry::notes(duration, &[pitch]);
    if dice.roll(6) == 0 {
        entry = NewEntry::rest(duration);
    } else if dice.roll(6) == 0 {
        entry.grace = Some(Grace { slashed: false });
    }
    entry.tie = dice.roll(4) == 0;
    let tuplet = triplet(duration.value);
    let chosen = dice.pick(&entries);
    let note = dice.pick(&notes);
    let measure = measure_id(editor, measure);
    let edits = [
        EntryEdit::Duration(duration),
        EntryEdit::Grace(None),
        EntryEdit::Rest,
        EntryEdit::Hidden(true),
    ];
    let note_edits = [
        NoteEdit::Pitch(pitch),
        NoteEdit::Steps(-2),
        NoteEdit::Semitones(1),
        NoteEdit::Respell,
        NoteEdit::Tie(Some(Tie::default())),
    ];
    let staves = vec![place.staff];
    let last = dice.roll(piece.measures.len() - index) + index;
    let eighths = |dice: &mut Dice| Fraction::new(i64::try_from(dice.roll(9)).unwrap(), 8);
    let region = Region {
        staves,
        from: (measure, eighths(dice).min(piece.measure_length(index))),
        to: (piece.measures[last].id, piece.measure_length(last)),
    };
    let at = Corner {
        staff: place.staff,
        measure: piece.measures[dice.roll(piece.measures.len())].id,
        at: eighths(dice).min(Fraction::new(7, 8)),
    };
    let extents = [
        Extent::Next,
        Extent::End,
        Extent::Measure(region.to.0),
        Extent::Moment(region.to.0, at.at),
    ];
    let extent = dice.pick(&extents)?;
    // Scores would soon be very long.
    let may_grow = piece.measures.len() < 12;
    let clip = Clip::copy(editor.document(), &region)
        .filter(|_| may_grow)
        .map(std::sync::Arc::new);
    let marks: Vec<_> = crate::marks(editor.document()).map(|(id, _)| id).collect();
    let mark = dice.pick(&marks);
    Some(match dice.roll(39) {
        23 | 24 => Command::Articulate {
            entries: vec![chosen?],
            marks: vec![
                [ArticulationKind::Staccato, ArticulationKind::Accent][dice.roll(2)].clone(),
            ],
            placement: Placement::Auto,
        },
        25 => Command::Express {
            places: vec![at],
            expression: ExpressionKind::Expressive("dolce".into()).into(),
        },
        28..=30 => Command::Draw(vec![NewLine {
            kind: [
                LineKind::Slur(LineStyle::Solid),
                LineKind::Octave(1),
                LineKind::Trill,
            ][dice.roll(3)]
            .clone(),
            start: Anchor::Entry(chosen?),
            end: Anchor::Entry(dice.pick(&entries)?),
            placement: Placement::Auto,
        }]),
        32 | 33 => Command::Transpose {
            region,
            by: [Shift::Steps(2), Shift::Interval(MAJOR_THIRD)][dice.roll(2)],
            keep: dice.roll(3) == 0,
        },
        37 | 38 => Command::SendLayers {
            region,
            to: dice.pick(&[
                [Some(1), Some(0), None, None],
                [Some(1), None, None, None],
                [None, Some(0), None, None],
            ])?,
            copies: dice.roll(2) == 0,
        },
        34 => Command::Respell(region, dice.pick(&[Spelling::Key, Spelling::Flats])?),
        35 => Command::SetPickup {
            measure,
            length: dice.pick(&[None, Some(Fraction::new(1, 4))])?,
        },
        36 => Command::EditMeasures {
            measures: vec![measure],
            edit: MeasureEdit::Numbered(dice.roll(2) == 0),
        },
        31 => Command::EditMarks {
            marks: vec![mark?],
            edit: MarkEdit::Ends(None, chosen.map(Anchor::Entry)),
        },
        26 => Command::DeleteMarks(vec![mark?]),
        27 => Command::EditMarks {
            marks: vec![mark?],
            edit: [
                MarkEdit::Placement(Placement::Above),
                MarkEdit::Attach(Anchor::Entry(chosen?)),
                MarkEdit::Attach(Anchor::Position(Position {
                    staff: at.staff,
                    measure: at.measure,
                    at: at.at,
                })),
            ][dice.roll(3)]
            .clone(),
        },
        20 => Command::SetClef {
            staves: vec![at.staff],
            from: (at.measure, at.at),
            extent,
            clef: dice.pick(&[Clef::TREBLE, Clef::BASS, Clef::ALTO])?,
        },
        21 => Command::SetKey {
            from: measure,
            extent,
            key: KeySignature {
                fifths: [-4, -1, 0, 2, 5][dice.roll(5)],
                mode: Mode::Major,
            },
            notes: dice.pick(&[
                KeyNotes::Transpose { up: true },
                KeyNotes::Transpose { up: false },
                KeyNotes::Keep,
                KeyNotes::Respell,
                KeyNotes::KeepLines,
            ])?,
        },
        22 => Command::SetTime {
            from: measure,
            extent,
            time: TimeSignature::new(
                2 + u16::from(dice.roll(4) > 0) + u16::from(dice.roll(3) > 0),
                Quarter,
            ),
            rebar: true,
        },
        16 | 17 => Command::Paste { clip: clip?, at },
        18 => Command::InsertClip { clip: clip?, at },
        19 => Command::Clear(region),
        0..5 => Command::Enter { place, entry },
        5 => Command::Insert { place, entry },
        6 => Command::EnterTuplet {
            place,
            tuplet,
            entry,
        },
        7 => Command::StartTuplet {
            entry: chosen?,
            tuplet,
        },
        8 => Command::Delete(vec![chosen?]),
        9 => Command::DeleteNotes(vec![note?]),
        10 => Command::AddNotes {
            entry: chosen?,
            pitches: vec![pitch],
        },
        11 => Command::EditEntries {
            entries: vec![chosen?],
            edit: dice.pick(&edits)?,
        },
        12 | 13 => Command::EditNotes {
            notes: vec![note?],
            edit: dice.pick(&note_edits)?,
        },
        14 => Command::FillWithRests(vec![place]),
        _ => [
            Command::InsertMeasures {
                before: measure,
                count: 1,
            },
            Command::DeleteMeasures(vec![measure]),
        ][dice.roll(2)]
        .clone(),
    })
}

fn check_order(document: &Document) {
    let piece = &document.pieces[0];
    let mut seen = std::collections::BTreeSet::new();
    for (mark, _) in crate::marks(document) {
        assert!(seen.insert(mark.number()), "an identity is used twice");
    }
    for (index, measure) in piece.measures.iter().enumerate() {
        let length = piece.measure_length(index);
        for layer in measure.music.values().flat_map(|music| &music.layers) {
            let mut free_from = Fraction::ZERO;
            for passage in &layer.second {
                assert!(passage.at >= free_from, "two passages overlap");
                let last = timed(passage.at, &passage.entries).pop().unwrap();
                free_from = last.at + last.length;
            }
            for (start, entries) in layer.passages() {
                let read = crate::nodes::Group::read(entries.to_vec());
                assert_eq!(read.write(), entries);
                let last = timed(start, entries).pop().unwrap();
                assert!(last.at + last.length <= length, "a measure is too full");
                for entry in entries {
                    assert!(seen.insert(entry.id.number()), "an identity is used twice");
                    for note in &entry.notes {
                        assert!(seen.insert(note.id.number()), "an identity is used twice");
                    }
                }
            }
        }
    }
}

#[test]
fn anything_can_be_undone_and_done_again() {
    for seed in 1..40 {
        let mut dice = Dice(seed * 7919);
        let mut editor = with_slur(score("C4:4 D4:4 (3 E4:8 F4:8 G4:8 A4:4"), 0, 3);
        let mut states = vec![editor.document().pieces.clone()];
        for _ in 0..150 {
            let Some(command) = random_command(&editor, &mut dice) else {
                continue;
            };
            let before = editor.document().pieces.clone();
            match editor.run(&command) {
                Ok(_) => states.push(editor.document().pieces.clone()),
                Err(_) => assert_eq!(editor.document().pieces, before, "{command:?}"),
            }
            check_order(editor.document());
        }
        assert!(states.len() > 60, "too few commands work");
        for state in states.iter().rev().skip(1) {
            editor.undo().unwrap();
            assert_eq!(&editor.document().pieces, state);
        }
        assert_eq!(editor.undo(), None);
        for state in &states[1..] {
            editor.redo().unwrap();
            assert_eq!(&editor.document().pieces, state);
        }
        assert_eq!(editor.redo(), None);
    }
}

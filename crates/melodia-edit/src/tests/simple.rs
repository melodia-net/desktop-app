use NoteValue::N16th;

use super::*;

struct Writer {
    editor: Editor,
    simple: SimpleEntry,
}

impl Writer {
    fn new(music: &str) -> Self {
        let editor = Editor::new(score(music).document().clone());
        let mut simple = SimpleEntry::default();
        simple.start(&editor);
        Self { editor, simple }
    }

    fn press(&mut self, stroke: Stroke) -> Result<Reaction, Refusal> {
        self.simple.press(&mut self.editor, stroke)
    }

    fn type_all(&mut self, strokes: &[Stroke]) {
        for stroke in strokes {
            self.press(*stroke).unwrap();
        }
    }

    /// Types the names of notes.
    fn letters(&mut self, names: &str) {
        for name in names.chars() {
            self.press(Stroke::Letter(step(name))).unwrap();
        }
    }

    fn click(
        &mut self,
        measure: usize,
        entry: Option<usize>,
        line: i32,
    ) -> Result<Reaction, Refusal> {
        let place = place(&self.editor, measure, Fraction::ZERO);
        let entry = entry.map(|index| entry_at(&self.editor, measure, index));
        let (staff, measure) = (place.staff, place.measure);
        self.simple
            .click(&mut self.editor, staff, measure, entry, line)
    }

    fn undo(&mut self) {
        self.editor.undo().unwrap();
        self.simple.refresh(&self.editor);
    }

    fn shows(&self, measures: &[&str]) {
        for (index, expected) in measures.iter().enumerate() {
            assert_eq!(show(&self.editor, index), *expected, "measure {index}");
        }
    }

    fn caret(&self) -> (usize, Fraction) {
        let place = self.simple.caret().unwrap().place;
        let piece = &self.editor.document().pieces[0];
        (piece.measure_index(place.measure).unwrap(), place.at)
    }
}

fn step(name: char) -> Step {
    Step::ALL["CDEFGAB".find(name).unwrap()]
}

#[test]
fn a_tune_is_typed_from_an_empty_score() {
    let mut writer = Writer::new("");
    // Ode to Joy. From the middle line, the nearest E is the high one.
    writer.press(Stroke::Move(-4)).unwrap();
    writer.letters("EEFGGFEDCCDEE");
    writer.press(Stroke::Dot).unwrap();
    writer.press(Stroke::Length(Eighth)).unwrap();
    writer.letters("D");
    writer.press(Stroke::Length(Half)).unwrap();
    writer.letters("D");
    writer.shows(&[
        "E4:4 E4:4 F4:4 G4:4",
        "G4:4 F4:4 E4:4 D4:4",
        "C4:4 C4:4 D4:4 E4:4",
        "E4:4. D4:8 D4:2",
    ]);
    // The last measure is full, so there is a new one to go on in.
    assert_eq!(writer.caret(), (4, Fraction::ZERO));
    assert_eq!(writer.editor.document().pieces[0].measures.len(), 5);
    writer.undo();
    assert_eq!(writer.editor.document().pieces[0].measures.len(), 4);
    assert_eq!(writer.caret(), (3, Fraction::new(1, 2)));
}

#[test]
fn a_letter_goes_to_the_nearest_note() {
    let mut writer = Writer::new("");
    writer.letters("BECG");
    writer.shows(&["B4:4 E5:4 C5:4 G4:4"]);
    writer.press(Stroke::Move(7)).unwrap();
    writer.letters("A");
    assert_eq!(show(&writer.editor, 1), "A5:4");
}

#[test]
fn the_note_just_entered_can_still_be_changed() {
    let mut writer = Writer::new("");
    writer.letters("C");
    writer.type_all(&[
        Stroke::Accidental(Alteration::SHARP),
        Stroke::ChangeLength(Eighth),
        Stroke::Dot,
        Stroke::Length(N16th),
    ]);
    assert_eq!(writer.caret(), (0, Fraction::new(3, 16)));
    writer.letters("D");
    writer.press(Stroke::MoveNote(-7)).unwrap();
    writer.letters("E");
    writer.shows(&["C#5:8. D4:16 E4:16"]);
}

#[test]
fn chords_are_built_from_the_note() {
    let mut writer = Writer::new("");
    writer.letters("G");
    // Two thirds on top of each other, and an octave below the last note.
    writer.type_all(&[
        Stroke::Interval(2),
        Stroke::Interval(2),
        Stroke::Interval(-7),
    ]);
    writer.shows(&["D4+G4+B4+D5:4"]);
    writer.press(Stroke::AddLetter(Step::E)).unwrap();
    writer.press(Stroke::Tie).unwrap();
    writer.shows(&["D4+E4+G4+B4+D5:4_"]);
    writer.press(Stroke::Tie).unwrap();
    writer.press(Stroke::Delete).unwrap();
    writer.shows(&["D4+G4+B4+D5:4"]);
}

#[test]
fn leaving_a_measure_fills_it_with_rests() {
    let mut writer = Writer::new("");
    writer.letters("CD");
    writer.press(Stroke::NextMeasure).unwrap();
    writer.shows(&["C5:4 D5:4 -:2", ""]);
    writer.letters("E");
    writer.simple.finish(&mut writer.editor);
    writer.shows(&["C5:4 D5:4 -:2", "E5:4 -:4 -:2"]);
}

#[test]
fn arrows_walk_through_the_notes() {
    let mut writer = Writer::new("");
    writer.letters("CDE");
    writer.press(Stroke::Previous).unwrap();
    assert_eq!(writer.simple.caret(), None);
    // Without the caret, a letter changes the note.
    writer.press(Stroke::Previous).unwrap();
    writer.letters("F");
    writer.shows(&["C5:4 F5:4 E5:4"]);
    // Enter brings the caret back, and it writes over what is there.
    writer.press(Stroke::Enter).unwrap();
    writer.letters("GA");
    writer.shows(&["C5:4 G5:4 A5:4"]);
    writer.type_all(&[Stroke::Previous, Stroke::Next]);
    assert_eq!(writer.caret(), (0, Fraction::new(3, 4)));
    assert_eq!(writer.press(Stroke::Next), Err(Refusal::NothingToDo));
}

#[test]
fn a_triplet_is_typed_after_its_first_note() {
    let mut writer = Writer::new("");
    writer.press(Stroke::Length(Eighth)).unwrap();
    writer.letters("C");
    writer.press(Stroke::Tuplet).unwrap();
    writer.letters("DEF");
    writer.shows(&["(3 C5:8 D5:8 E5:8 F5:8"]);
    assert_eq!(writer.caret(), (0, Fraction::new(3, 8)));
}

#[test]
fn clicks_fill_a_triplet() {
    let mut writer = Writer::new("");
    writer.simple.value = Eighth;
    writer.simple.extras.tuplet = true;
    writer.click(0, None, 32).unwrap();
    writer.click(0, Some(1), 33).unwrap();
    writer.click(0, Some(2), 34).unwrap();
    writer.click(0, None, 30).unwrap();
    writer.shows(&["(3 G4:8 A4:8 B4:8 (3 E4:8 -:8 -:8"]);
}

#[test]
fn clicks_beside_the_notes_write_over_rests() {
    let mut writer = Writer::new("-:1");
    writer.click(0, None, 32).unwrap();
    writer.shows(&["G4:4 -:4 -:2"]);
    writer.click(0, None, 33).unwrap();
    writer.shows(&["G4:4 A4:4 -:2"]);
}

#[test]
fn deleting_with_the_caret_goes_back() {
    let mut writer = Writer::new("");
    writer.letters("CDE");
    writer.press(Stroke::Delete).unwrap();
    writer.press(Stroke::Delete).unwrap();
    writer.letters("G");
    writer.shows(&["C5:4 G5:4"]);
    writer.undo();
    writer.undo();
    writer.shows(&["C5:4 D5:4"]);
    assert_eq!(writer.caret(), (0, Fraction::new(1, 2)));
}

#[test]
fn rests_and_other_toggles() {
    let mut writer = Writer::new("");
    writer.press(Stroke::Rest).unwrap();
    writer.press(Stroke::RestOf(Eighth)).unwrap();
    writer.press(Stroke::Length(Eighth)).unwrap();
    writer.letters("C");
    writer.shows(&["-:4 -:8 C5:8"]);
    writer.press(Stroke::ToggleRest).unwrap();
    writer.shows(&["-:4 -:8 -:8"]);
    writer.press(Stroke::ToggleRest).unwrap();
    writer.shows(&["-:4 -:8 C5:8"]);
    // C is above the middle line, so its stem goes down by itself.
    writer.press(Stroke::FlipStem).unwrap();
    let stem = |writer: &Writer| first_voice(&writer.editor, 0)[2].stem;
    assert_eq!(stem(&writer), StemDirection::Up);
    writer.press(Stroke::FlipStem).unwrap();
    assert_eq!(stem(&writer), StemDirection::Down);
    writer.press(Stroke::AutoStem).unwrap();
    assert_eq!(stem(&writer), StemDirection::Auto);
}

#[test]
fn a_note_is_tied_back_to_the_one_before() {
    let mut writer = Writer::new("");
    writer.letters("CC");
    writer.press(Stroke::TieBack).unwrap();
    writer.shows(&["C5:4_ C5:4"]);
    writer.letters("D");
    assert_eq!(writer.press(Stroke::TieBack), Err(Refusal::NotPossible));
}

#[test]
fn clicks_write_where_they_land() {
    let mut writer = Writer::new("");
    writer.click(0, None, 32).unwrap();
    // On the same moment, another line makes a chord.
    writer.click(0, Some(0), 34).unwrap();
    writer.shows(&["G4+B4:4"]);
    writer.simple.value = Half;
    writer.click(0, Some(0), 32).unwrap();
    writer.shows(&["G4+B4:2"]);
    writer.simple.value = Quarter;
    writer.click(1, None, 30).unwrap();
    writer.shows(&["G4+B4:2 -:2", "E4:4"]);
    // On a rest, a note takes its place.
    writer.simple.extras.accidental = Some(Alteration::FLAT);
    writer.click(0, Some(1), 31).unwrap();
    writer.shows(&["G4+B4:2 Fb4:4 -:4", "E4:4 -:4 -:2"]);
    let (entry, note) = (
        entry_at(&writer.editor, 0, 0),
        note_at(&writer.editor, 0, 0),
    );
    writer
        .simple
        .erase(&mut writer.editor, entry, Some(note))
        .unwrap();
    writer.shows(&["B4:2 Fb4:4 -:4"]);
    writer
        .simple
        .erase(&mut writer.editor, entry, None)
        .unwrap();
    writer.shows(&["Fb4:4 -:4"]);
}

#[test]
fn a_click_that_does_not_fit_changes_nothing() {
    let mut writer = Writer::new("C4:4 D4:4 E4:4 F4:4");
    assert_eq!(writer.click(0, None, 32), Err(Refusal::TooLong));
    writer.simple.value = Half;
    assert_eq!(writer.click(0, Some(1), 32), Err(Refusal::TooLong));
    writer.shows(&["C4:4 D4:4 E4:4 F4:4"]);
}

#[test]
fn another_layer_starts_at_the_same_moment() {
    let mut writer = Writer::new("C5:1");
    writer.simple.choose_layer(1);
    writer.press(Stroke::Length(Half)).unwrap();
    writer.letters("E");
    let piece = &writer.editor.document().pieces[0];
    let music = piece.measures[0].music.values().next().unwrap();
    assert_eq!(music.layers[1].first.len(), 1);
    assert_eq!(music.layers[0].first.len(), 1);
}

#[test]
fn any_strokes_leave_a_sound_score() {
    let strokes = [
        Stroke::Letter(Step::C),
        Stroke::Letter(Step::G),
        Stroke::Letter(Step::D),
        Stroke::AddLetter(Step::E),
        Stroke::Enter,
        Stroke::Rest,
        Stroke::Length(Eighth),
        Stroke::Length(Quarter),
        Stroke::Length(Half),
        Stroke::ChangeLength(Eighth),
        Stroke::Dot,
        Stroke::Interval(2),
        Stroke::Accidental(Alteration::SHARP),
        Stroke::Semitones(-1),
        Stroke::Respell,
        Stroke::Move(3),
        Stroke::MoveNote(-1),
        Stroke::Previous,
        Stroke::Next,
        Stroke::PreviousMeasure,
        Stroke::NextMeasure,
        Stroke::Above,
        Stroke::Below,
        Stroke::Tie,
        Stroke::TieBack,
        Stroke::Tuplet,
        Stroke::Grace,
        Stroke::ToggleRest,
        Stroke::FlipStem,
        Stroke::Beam,
        Stroke::Hide,
        Stroke::Delete,
    ];
    for seed in 1..40 {
        let mut dice = Dice(seed * 104_729);
        let mut writer = Writer::new("C4:4 D4:4 (3 E4:8 F4:8 G4:8 A4:4");
        let start = writer.editor.document().pieces.clone();
        for _ in 0..400 {
            let before = writer.editor.document().pieces.clone();
            if dice.roll(12) == 0 {
                if writer.editor.undo().is_some() {
                    writer.simple.refresh(&writer.editor);
                }
            } else if let Err(refusal) = writer.press(dice.pick(&strokes).unwrap()) {
                assert_eq!(writer.editor.document().pieces, before, "{refusal:?}");
            }
            check_order(writer.editor.document());
            let simple = &writer.simple;
            let document = writer.editor.document();
            let entry = simple
                .entry()
                .map(|id| document.pieces[0].entry(id).unwrap());
            let has_note = |note| entry.unwrap().notes.iter().any(|other| other.id == note);
            assert!(simple.note().is_none_or(has_note));
        }
        while writer.editor.undo().is_some() {}
        assert_eq!(writer.editor.document().pieces, start);
    }
}

#[test]
fn keys_of_a_midi_keyboard_become_notes() {
    let mut writer = Writer::new("");
    writer
        .simple
        .play(&mut writer.editor, &[67, 60, 64])
        .unwrap();
    // A letter goes on from the top note.
    writer.letters("A");
    writer.press(Stroke::Dot).unwrap();
    writer.simple.play(&mut writer.editor, &[61]).unwrap();
    writer.shows(&["C4+E4+G4:4 A4:4. C#4:4"]);
    writer.undo();
    writer.simple.extras.rest = true;
    writer.simple.play(&mut writer.editor, &[61]).unwrap();
    writer.shows(&["C4+E4+G4:4 A4:4. -:4"]);
    writer.press(Stroke::Leave).unwrap();
    let nowhere = writer.simple.play(&mut writer.editor, &[61]);
    assert_eq!(nowhere, Err(Refusal::NotPossible));

    // The key decides between sharps and flats. It sounds in F sharp major, but
    // is read in A flat major.
    let clarinet = Interval {
        steps: 1,
        semitones: 2,
    };
    writer.editor = with_key(score(""), 6, clarinet);
    writer.simple = SimpleEntry::default();
    writer.simple.start(&writer.editor);
    writer.simple.play(&mut writer.editor, &[66]).unwrap();
    writer.shows(&["Gb4:4"]);

    let mut document = (**writer.editor.document()).clone();
    document.pieces[0].instruments[0].sound = melodia_model::Sound::Percussion;
    writer.editor = Editor::new(document);
    let drum = writer.simple.play(&mut writer.editor, &[36]);
    assert_eq!(drum, Err(Refusal::NotPossible));
}

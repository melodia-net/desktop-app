//! Plays small pieces and looks at the notes that come out.

use std::time::Duration;

use melodia_model::{
    Alteration, Anchor, ArpeggioDirection, Articulation, ArticulationKind, ChordNote, ChordSymbol,
    Clef, Document, Dynamic, Entry, EntryId, Expression, ExpressionKind, FermataLength, Fraction,
    Grace, Line, LineKind, LineStyle, Note, NoteValue, PedalStyle, Pitch, Placement, Scope, Sound,
    Step, Tempo, Text, Tie, TimeSignature, Tremolo,
};
use melodia_play::{
    CLICK, CLICK_KEYS, Event, Performance, Place, Swing, count_in, perform, perform_with, try_notes,
};

/// A piece for one instrument at 120 quarter notes a minute, so that a quarter
/// note takes 500 milliseconds.
struct Score(Document);

impl Score {
    fn new(measures: usize) -> Self {
        let clefs = [Clef::TREBLE, Clef::BASS];
        Self(Document::with_instrument("Piano", &clefs, measures))
    }

    fn for_violin(measures: usize) -> Self {
        let mut document = Document::with_instrument("Violin", &[Clef::TREBLE], measures);
        document.pieces[0].instruments[0].sound = Sound::Program(40);
        Self(document)
    }

    /// Adds a note, with C5 as 0, and lets the caller change it.
    fn add(
        &mut self,
        staff: usize,
        measure: usize,
        step: Step,
        value: NoteValue,
        change: impl FnOnce(&mut Entry),
    ) -> EntryId {
        let (id, note) = (self.0.ids.next(), self.0.ids.next());
        let pitch = Pitch::new(step, Alteration::NATURAL, 5);
        let mut entry = Entry::chord(id, value, vec![Note::new(note, pitch)]);
        change(&mut entry);
        let piece = &mut self.0.pieces[0];
        let staff = piece.staves[staff].id;
        let layer = &mut piece.measures[measure].staff_mut(staff).layers[0];
        layer.first.push(entry);
        id
    }

    fn mark(&mut self, staff: usize, measure: usize, at: Fraction, kind: ExpressionKind) {
        let id = self.0.ids.next();
        let scope = Scope::Staff(self.0.pieces[0].staves[staff].id);
        let expression = Expression {
            id,
            scope,
            at,
            kind,
            placement: Placement::default(),
            hidden: false,
        };
        self.0.pieces[0].measures[measure]
            .expressions
            .push(expression);
    }

    fn line(&mut self, kind: LineKind, start: EntryId, end: EntryId) {
        let id = self.0.ids.next();
        self.0.pieces[0].lines.push(Line {
            id,
            kind,
            start: Anchor::Entry(start),
            end: Anchor::Entry(end),
            placement: Placement::default(),
        });
    }

    fn articulate(&mut self, entry: &mut Entry, kind: ArticulationKind) {
        entry.articulations.push(Articulation {
            id: self.0.ids.next(),
            kind,
            placement: Placement::default(),
            joins_below: false,
        });
    }

    fn play(&self) -> Performance {
        perform(&self.0.pieces[0], |_| true).performance
    }

    /// Key, start, length and velocity of every note, with times in
    /// milliseconds.
    fn notes(&self) -> Vec<(u8, u64, u64, u8)> {
        let performance = self.play();
        let mut notes = Vec::new();
        for (index, event) in performance.events().iter().enumerate() {
            let Event::NoteOn { key, velocity } = event.event else {
                continue;
            };
            let end = performance.events()[index..]
                .iter()
                .find(|other| other.part == event.part && other.event == Event::NoteOff { key });
            let end = end.expect("every note ends");
            notes.push((key, ms(event.time), ms(end.time - event.time), velocity));
        }
        notes
    }
}

fn ms(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).expect("short")
}

fn dynamic(dynamic: Dynamic) -> ExpressionKind {
    ExpressionKind::Dynamic {
        dynamic,
        words: None,
    }
}

#[test]
fn notes_follow_the_rhythm() {
    let mut score = Score::new(2);
    score.add(0, 0, Step::C, NoteValue::Half, |_| {});
    score.add(0, 0, Step::D, NoteValue::Half, |_| {});
    score.add(1, 1, Step::E, NoteValue::Quarter, |_| {});
    let expected = [(72, 0, 950, 75), (74, 1000, 950, 75), (76, 2000, 468, 75)];
    assert_eq!(score.notes(), expected);
}

#[test]
fn only_chosen_staves_are_heard() {
    let mut score = Score::new(1);
    score.add(0, 0, Step::C, NoteValue::Whole, |_| {});
    score.add(1, 0, Step::E, NoteValue::Whole, |_| {});
    let piece = &score.0.pieces[0];
    let left = piece.staves[1].id;
    let performance = perform(piece, |staff| staff == left).performance;
    assert_eq!(performance.parts().len(), 1);
    assert_eq!(performance.events().len(), 2);
}

#[test]
fn tied_notes_are_struck_once() {
    let tie = |entry: &mut Entry| entry.notes[0].tie = Some(Tie::default());
    let mut score = Score::new(2);
    score.add(0, 0, Step::C, NoteValue::Whole, tie);
    score.add(0, 1, Step::C, NoteValue::Quarter, |_| {});
    score.add(0, 1, Step::C, NoteValue::Quarter, |_| {});
    let expected = [(72, 0, 2450, 75), (72, 2500, 468, 75)];
    assert_eq!(score.notes(), expected);
}

#[test]
fn articulations_and_slurs_change_the_length() {
    let mut score = Score::new(1);
    let first = score.add(0, 0, Step::C, NoteValue::Quarter, |_| {});
    let last = score.add(0, 0, Step::D, NoteValue::Quarter, |_| {});
    score.line(LineKind::Slur(LineStyle::Solid), first, last);
    let mut marked = |kind| {
        let mut articulated = Entry::rest(score.0.ids.next(), NoteValue::Quarter);
        score.articulate(&mut articulated, kind);
        let marks = articulated.articulations;
        score.add(0, 0, Step::E, NoteValue::Quarter, |entry| {
            entry.articulations = marks;
        });
    };
    marked(ArticulationKind::Staccato);
    marked(ArticulationKind::Accent);
    let expected = [
        (72, 0, 500, 75),
        (74, 500, 468, 75),
        (76, 1000, 250, 75),
        (76, 1500, 468, 91),
    ];
    assert_eq!(score.notes(), expected);
}

#[test]
fn a_dynamic_between_the_staves_is_for_both_hands() {
    let mut score = Score::new(1);
    score.add(0, 0, Step::C, NoteValue::Whole, |_| {});
    score.add(1, 0, Step::E, NoteValue::Whole, |_| {});
    score.mark(0, 0, Fraction::ZERO, dynamic(Dynamic::Pp));
    let velocities: Vec<u8> = score.notes().iter().map(|note| note.3).collect();
    assert_eq!(velocities, [36, 36]);
}

#[test]
fn a_piano_crescendo_strikes_harder() {
    let mut score = Score::new(2);
    score.mark(0, 0, Fraction::ZERO, dynamic(Dynamic::P));
    let first = score.add(0, 0, Step::C, NoteValue::Half, |_| {});
    let last = score.add(0, 0, Step::D, NoteValue::Half, |_| {});
    score.mark(0, 1, Fraction::ZERO, dynamic(Dynamic::F));
    score.add(0, 1, Step::E, NoteValue::Half, |_| {});
    score.line(LineKind::Crescendo, first, last);
    let velocities: Vec<u8> = score.notes().iter().map(|note| note.3).collect();
    assert_eq!(velocities, [49, 68, 88]);
    assert!(
        !score
            .play()
            .events()
            .iter()
            .any(|event| is_volume(event.event))
    );
}

fn is_volume(event: Event) -> bool {
    matches!(event, Event::Volume { .. })
}

#[test]
fn a_violin_crescendo_grows_within_a_note() {
    let mut score = Score::for_violin(3);
    score.mark(0, 0, Fraction::ZERO, dynamic(Dynamic::P));
    let first = score.add(0, 1, Step::C, NoteValue::Whole, |_| {});
    score.mark(0, 2, Fraction::ZERO, dynamic(Dynamic::F));
    score.add(0, 2, Step::D, NoteValue::Whole, |_| {});
    score.line(LineKind::Crescendo, first, first);
    // Struck as loud as it will get, but turned down at first.
    let velocities: Vec<u8> = score.notes().iter().map(|note| note.3).collect();
    assert_eq!(velocities, [88, 88]);
    let performance = score.play();
    let volumes: Vec<(u64, u8)> = performance
        .events()
        .iter()
        .filter_map(|event| match event.event {
            Event::Volume { level } => Some((ms(event.time), level)),
            _ => None,
        })
        .collect();
    assert_eq!(volumes[0], (2000, 78));
    assert!(volumes.is_sorted(), "{volumes:?}");
    // The end is at the second note at the latest.
    let (time, level) = volumes[volumes.len() - 1];
    assert!(time <= 4000 && level == 127, "{volumes:?}");
}

#[test]
fn a_last_note_dies_away_softly() {
    let mut score = Score::for_violin(1);
    let only = score.add(0, 0, Step::C, NoteValue::Whole, |_| {});
    score.line(LineKind::Diminuendo, only, only);
    let performance = score.play();
    let levels = performance.events().iter().map(|event| event.event);
    let mut levels = levels.filter_map(|event| match event {
        Event::Volume { level } => Some(level),
        _ => None,
    });
    assert!(levels.next_back().unwrap() < 120);
}

#[test]
fn only_the_end_of_a_tied_note_is_short() {
    let mut score = Score::new(2);
    score.add(0, 0, Step::C, NoteValue::Whole, |entry| {
        entry.notes[0].tie = Some(Tie::default());
    });
    let mark = Articulation {
        id: score.0.ids.next(),
        kind: ArticulationKind::Staccato,
        placement: Placement::default(),
        joins_below: false,
    };
    score.add(0, 1, Step::C, NoteValue::Quarter, |entry| {
        entry.articulations.push(mark);
    });
    assert_eq!(score.notes(), [(72, 0, 2250, 75)]);
}

#[test]
fn another_voice_does_not_break_a_tie() {
    let mut score = Score::new(2);
    let half = score.add(1, 0, Step::C, NoteValue::Half, |_| {});
    let quarter = score.add(1, 0, Step::C, NoteValue::Quarter, |_| {});
    assert_ne!(half, quarter);
    let piece = &mut score.0.pieces[0];
    let (treble, bass) = (piece.staves[0].id, piece.staves[1].id);
    let other = std::mem::take(&mut piece.measures[0].staff_mut(bass).layers[0]);
    piece.measures[0].staff_mut(treble).layers[1] = other;
    score.add(0, 0, Step::C, NoteValue::Whole, |entry| {
        entry.notes[0].tie = Some(Tie::default());
    });
    score.add(0, 1, Step::C, NoteValue::Half, |_| {});
    // The second voice strikes the key again, the second measure does not.
    let starts: Vec<u64> = score.notes().iter().map(|note| note.1).collect();
    assert_eq!(starts, [0, 1000]);
}

#[test]
fn closing_grace_notes_come_before_the_barline() {
    let mut score = Score::new(2);
    score.add(0, 0, Step::C, NoteValue::Whole, |_| {});
    score.add(0, 0, Step::B, NoteValue::Eighth, |entry| {
        entry.grace = Some(Grace { slashed: true });
    });
    let notes = score.notes();
    assert_eq!((notes[1].0, notes[1].1), (83, 1937));
}

#[test]
fn a_repeat_lifts_the_pedal() {
    let mut score = Score::new(1);
    let only = score.add(0, 0, Step::C, NoteValue::Quarter, |_| {});
    let last = score.add(0, 0, Step::D, NoteValue::Whole, |entry| {
        entry.duration.value = NoteValue::Half;
    });
    score.line(LineKind::Pedal(PedalStyle::Symbols), only, last);
    score.0.pieces[0].measures[0].repeat_end = Some(2);
    let first = score.notes()[0];
    assert_eq!((first.1, first.2), (0, 1500));
}

#[test]
fn a_mark_for_one_hand_leaves_the_others_shared() {
    let mut score = Score::new(3);
    for measure in 0..3 {
        for staff in 0..2 {
            score.add(staff, measure, Step::C, NoteValue::Whole, |_| {});
        }
    }
    score.mark(0, 0, Fraction::ZERO, dynamic(Dynamic::Pp));
    score.mark(0, 1, Fraction::ZERO, dynamic(Dynamic::P));
    score.mark(1, 1, Fraction::ZERO, dynamic(Dynamic::F));
    score.mark(0, 2, Fraction::ZERO, dynamic(Dynamic::Mf));
    let mut velocities: Vec<_> = score.notes().iter().map(|note| (note.1, note.3)).collect();
    velocities.sort_unstable();
    let expected = [
        (0, 36),
        (0, 36),
        (2000, 49),
        (2000, 88),
        (4000, 75),
        (4000, 75),
    ];
    assert_eq!(velocities, expected);
}

#[test]
fn a_grace_note_before_a_crescendo_is_soft() {
    let mut score = Score::for_violin(2);
    score.mark(0, 0, Fraction::ZERO, dynamic(Dynamic::P));
    score.add(0, 1, Step::B, NoteValue::Eighth, |entry| {
        entry.grace = Some(Grace { slashed: true });
    });
    let first = score.add(0, 1, Step::C, NoteValue::Whole, |_| {});
    score.line(LineKind::Crescendo, first, first);
    let performance = score.play();
    let events = performance.events();
    assert!(is_volume(events[0].event), "{events:?}");
    assert_eq!(events[0].time, events[1].time);
}

#[test]
fn the_pedal_holds_notes() {
    let mut score = Score::new(1);
    let first = score.add(0, 0, Step::C, NoteValue::Quarter, |_| {});
    let last = score.add(0, 0, Step::D, NoteValue::Quarter, |_| {});
    score.add(1, 0, Step::E, NoteValue::Quarter, |_| {});
    score.add(0, 0, Step::F, NoteValue::Quarter, |_| {});
    score.line(LineKind::Pedal(PedalStyle::Symbols), first, last);
    let ends: Vec<(u8, u64)> = score
        .notes()
        .iter()
        .map(|note| (note.0, note.1 + note.2))
        .collect();
    assert_eq!(ends, [(72, 1000), (76, 1000), (74, 1000), (77, 1468)]);
}

#[test]
fn grace_notes_come_before_the_beat_where_there_is_room() {
    let grace = |entry: &mut Entry| entry.grace = Some(Grace { slashed: true });
    let mut score = Score::new(2);
    score.add(0, 0, Step::D, NoteValue::Eighth, grace);
    score.add(0, 0, Step::C, NoteValue::Whole, |_| {});
    score.add(0, 1, Step::D, NoteValue::Eighth, grace);
    score.add(0, 1, Step::C, NoteValue::Whole, |_| {});
    let starts: Vec<(u8, u64)> = score.notes().iter().map(|note| (note.0, note.1)).collect();
    // A thirty-second note at this tempo takes 62.5 milliseconds.
    assert_eq!(starts, [(74, 0), (72, 62), (74, 1937), (72, 2000)]);
}

#[test]
fn a_tremolo_repeats_its_note() {
    let mut score = Score::new(1);
    score.add(0, 0, Step::C, NoteValue::Quarter, |entry| {
        entry.tremolo = Some(Tremolo::Repeated(2));
    });
    let starts: Vec<u64> = score.notes().iter().map(|note| note.1).collect();
    assert_eq!(starts, [0, 125, 250, 375]);
}

#[test]
fn strings_pluck_until_arco() {
    let mut score = Score::for_violin(3);
    let words = |words| ExpressionKind::Technique(Text::plain(words));
    score.mark(0, 1, Fraction::ZERO, words("pizz."));
    score.mark(0, 2, Fraction::ZERO, words("arco"));
    for measure in 0..3 {
        score.add(0, measure, Step::C, NoteValue::Whole, |_| {});
    }
    let performance = score.play();
    let sounds = performance.events().iter().filter_map(|event| {
        let is_struck = matches!(event.event, Event::NoteOn { .. });
        is_struck.then(|| performance.parts()[event.part].sound.program)
    });
    assert_eq!(sounds.collect::<Vec<_>>(), [40, 45, 40]);
}

#[test]
fn drums_play_their_own_keys_and_cues_are_silent() {
    let mut score = Score::new(1);
    score.0.pieces[0].instruments[0].sound = Sound::Percussion;
    score.add(0, 0, Step::C, NoteValue::Quarter, |_| {});
    score.add(0, 0, Step::C, NoteValue::Quarter, |entry| {
        entry.notes[0].drum = Some(56);
    });
    score.add(0, 0, Step::C, NoteValue::Quarter, |entry| {
        entry.silent = true
    });
    let keys: Vec<u8> = score.notes().iter().map(|note| note.0).collect();
    assert_eq!(keys, [38, 56]);
}

#[test]
fn notes_can_be_tried_on_their_own() {
    let mut score = Score::new(1);
    score.add(0, 0, Step::C, NoteValue::Quarter, |_| {});
    let piece = &mut score.0.pieces[0];
    let staff = piece.staves[0].id;
    let entries = &piece.measures[0].music[&staff].layers[0].first;
    let mut notes = vec![entries[0].notes[0].clone(); 2];
    notes[1].pitch.step = Step::E;
    let keys = |piece: &melodia_model::Piece, notes: &[melodia_model::Note]| {
        let performance = try_notes(piece, staff, notes);
        let events = performance.events().iter();
        let keys = events.filter_map(|event| match event.event {
            Event::NoteOn { key, .. } => Some(key),
            _ => None,
        });
        (performance.parts()[0].sound.bank, keys.collect::<Vec<u8>>())
    };
    assert_eq!(keys(piece, &notes), (0, vec![72, 76]));
    piece.instruments[0].sound = Sound::Percussion;
    assert_eq!(keys(piece, &notes[..1]), (128, vec![38]));
}

#[test]
fn rests_at_the_end_count() {
    let mut score = Score::new(4);
    score.add(0, 0, Step::C, NoteValue::Whole, |_| {});
    let piece = &score.0.pieces[0];
    let all = perform(piece, |_| true);
    assert_eq!(all.performance.end(), all.timeline.end());
    let none = perform(piece, |_| false);
    assert_eq!(none.performance.end(), Duration::from_secs(8));
}

/// The clicks of a part, with their moments and whether they start a measure.
fn clicks(performance: &Performance) -> Vec<(u64, bool)> {
    let part = performance.parts().len() - 1;
    assert_eq!(performance.parts()[part].sound, CLICK);
    let events = performance.events().iter();
    let clicks = events.filter_map(|event| match event.event {
        Event::NoteOn { key, .. } if event.part == part => {
            Some((ms(event.time), key == CLICK_KEYS[0]))
        }
        _ => None,
    });
    clicks.collect()
}

#[test]
fn a_metronome_counts_the_beats() {
    let mut score = Score::new(2);
    let piece = &mut score.0.pieces[0];
    // An upbeat of an eighth note, before a measure of 6/8.
    piece.measures[0].time = Some(TimeSignature::new(6, NoteValue::Eighth));
    piece.measures[0].length = Some(Fraction::new(1, 8));
    let silent = perform(piece, |_| true).with_metronome(piece, false);
    assert_eq!(clicks(&silent.performance), []);
    let heard = perform(piece, |_| true).with_metronome(piece, true);
    assert_eq!(clicks(&heard.performance), [(250, true), (1000, false)]);
    assert_eq!(heard.performance.end(), heard.timeline.end());

    let count = |measure, at| {
        let place = Place { measure, at };
        let moment = heard.timeline.moment(place).unwrap();
        let count = count_in(piece, &heard.performance, &heard.timeline, place, moment);
        (clicks(&count), ms(count.end()))
    };
    let measure = vec![(0, true), (750, false)];
    assert_eq!(count(1, Fraction::ZERO), (measure, 1500));
    // The upbeat is counted up to, as is a place within a measure.
    let more = vec![(0, true), (750, false), (1500, true), (2250, false)];
    assert_eq!(count(0, Fraction::ZERO), (more.clone(), 2750));
    // The last click is cut off by the music.
    assert_eq!(count(1, Fraction::new(49, 128)), (more, 2265));

    // A long measure goes on counting, and a fermata does not slow it down.
    let mut score = Score::new(1);
    let id = score.0.ids.next();
    score.add(0, 0, Step::C, NoteValue::Whole, |entry| {
        entry.articulations.push(Articulation {
            id,
            kind: ArticulationKind::Fermata(FermataLength::Normal),
            placement: Placement::Auto,
            joins_below: false,
        });
    });
    let piece = &mut score.0.pieces[0];
    piece.measures[0].length = Some(Fraction::new(5, 4));
    let heard = perform(piece, |_| true).with_metronome(piece, true);
    assert_eq!(clicks(&heard.performance).len(), 5);
    let place = Place {
        measure: 0,
        at: Fraction::ZERO,
    };
    let count = count_in(
        piece,
        &heard.performance,
        &heard.timeline,
        place,
        Duration::ZERO,
    );
    assert_eq!(ms(count.end()), 2000);
}

#[test]
fn a_roll_over_two_staves_starts_at_the_bottom() {
    let starts = |joins_below| {
        let mut score = Score::new(1);
        for staff in [0, 1] {
            let mark = Articulation {
                id: score.0.ids.next(),
                kind: ArticulationKind::Arpeggio(ArpeggioDirection::Unmarked),
                placement: Placement::default(),
                joins_below: joins_below && staff == 0,
            };
            score.add(staff, 0, Step::C, NoteValue::Whole, |entry| {
                entry.articulations.push(mark);
            });
        }
        let notes = score.notes();
        notes.iter().map(|note| note.1).collect::<Vec<_>>()
    };
    assert_eq!(starts(false), [0, 0]);
    let joined = starts(true);
    assert!(joined.contains(&0) && joined.iter().any(|&start| start > 0));
}

#[test]
fn eighth_notes_swing_where_the_score_says_so() {
    let mut score = Score::for_violin(2);
    let eighths = |score: &mut Score, measure, values: &[NoteValue]| {
        for value in values {
            score.add(0, measure, Step::C, *value, |_| {});
        }
    };
    use NoteValue::{Eighth, N16th, Quarter};
    let mixed = [Eighth, Quarter, Eighth, Eighth, N16th, N16th, Quarter];
    eighths(&mut score, 0, &mixed);
    // A tremolo stands for two eighth notes.
    score.add(0, 1, Step::C, Quarter, |entry| {
        entry.tremolo = Some(Tremolo::Repeated(1));
    });
    let starts = |score: &Score, swing| {
        let all = perform_with(&score.0.pieces[0], |_| true, swing);
        let events = all.performance.events().iter();
        let on = events.filter(|event| matches!(event.event, Event::NoteOn { .. }));
        on.map(|event| ms(event.time)).collect::<Vec<_>>()
    };
    let straight = [0, 250, 750, 1000, 1250, 1375, 1500, 2000, 2250];
    assert_eq!(starts(&score, None), straight);
    // The quarter note with sixteenths stays as it is.
    let hard = [0, 375, 875, 1000, 1250, 1375, 1500, 2000, 2375];
    assert_eq!(starts(&score, Some(Swing::Hard)), hard);

    let words = |words| {
        ExpressionKind::Tempo(Tempo {
            words: Some(Text::plain(words)),
            ..Tempo::default()
        })
    };
    score.mark(
        0,
        0,
        Fraction::ZERO,
        words("Straight-ahead swing, cup mutes"),
    );
    score.mark(0, 0, Fraction::new(1, 4), words("Straight mute"));
    score.mark(0, 1, Fraction::ZERO, words("Straight 8ths"));
    let swung = [0, 333, 833, 1000, 1250, 1375, 1500, 2000, 2250];
    assert_eq!(starts(&score, None), swung);
    assert_eq!(starts(&score, Some(Swing::Straight)), straight);
    // Each note still ends before the next one.
    let first = score.notes()[0];
    assert!((300..=333).contains(&first.2), "{first:?}");
}

#[test]
fn chord_symbols_sound_until_the_next_one() {
    let mut score = Score::for_violin(2);
    let staff = score.0.pieces[0].staves[0].id;
    let mut chord = |measure: usize, beat: i64, root: Option<Step>, suffix: &str| {
        let id = score.0.ids.next();
        let root = root.map(|step| ChordNote {
            step,
            alteration: Alteration::NATURAL,
        });
        score.0.pieces[0].measures[measure]
            .chords
            .push(ChordSymbol {
                id,
                staff,
                at: Fraction::new(beat, 4),
                root,
                suffix: suffix.to_owned(),
                bass: None,
            });
    };
    chord(0, 2, Some(Step::A), "m");
    chord(0, 0, Some(Step::C), "");
    chord(1, 1, None, "");
    let heard: Vec<_> = score
        .notes()
        .into_iter()
        .map(|(a, b, c, _)| (a, b, c))
        .collect();
    let c = [36, 48, 52, 55].map(|key| (key, 0, 1000));
    let a = [45, 57, 60, 64].map(|key| (key, 1000, 1500));
    assert_eq!(heard, [c, a].concat());
    // On a piano, whatever the staff plays.
    let parts = score.play();
    assert_eq!(parts.parts().len(), 1);
    assert_eq!(parts.parts()[0].sound, melodia_play::Sound::PIANO);

    score.0.pieces[0].silent_chords = true;
    assert_eq!(score.notes(), []);
}

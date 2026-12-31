//! Tempo marks, gradual changes and fermatas.

use melodia_model::{ExpressionKind, FermataLength, Fraction, Metronome, Piece, Tempo, Text};

use crate::timeline::{Pace, Step};

/// Nanoseconds in a minute.
const MINUTE: u128 = 60_000_000_000;
/// The tempo of a piece that has no mark, in quarter notes per minute.
const USUAL: u32 = 120;
/// How long a gradual change goes on when nothing ends it, in measures.
const GRADUAL_MEASURES: usize = 2;

/// Quarter notes per minute for the usual words, where no number is given. The
/// longest match counts, so "Allegretto" is not "Allegro".
const WORDS: [(&str, u32); 21] = [
    ("larghissimo", 24),
    ("grave", 40),
    ("largo", 48),
    ("lento", 52),
    ("larghetto", 60),
    ("adagio", 66),
    ("adagietto", 72),
    ("andante", 80),
    ("andantino", 88),
    ("moderato", 104),
    ("allegretto", 112),
    ("allegro moderato", 116),
    ("allegro", 132),
    ("vivace", 152),
    ("vivo", 152),
    ("presto", 176),
    ("prestissimo", 200),
    ("langsam", 56),
    ("schnell", 144),
    ("lent", 52),
    ("vif", 144),
];

/// Words for slowing down and speeding up, with the pace at the end in percent
/// of the pace at the start.
const GRADUAL: [(&str, Pace); 9] = [
    ("rit", 135),
    ("rall", 135),
    ("allarg", 135),
    ("slow", 135),
    ("morendo", 135),
    ("accel", 75),
    ("string", 75),
    ("stretto", 75),
    ("affrett", 75),
];

/// A stretch of played time that a fermata makes longer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hold {
    pub(crate) start: Fraction,
    pub(crate) end: Fraction,
    pub(crate) length: FermataLength,
}

impl Hold {
    /// How much longer it takes, in percent.
    fn factor(self) -> Pace {
        match self.length {
            FermataLength::Short => 140,
            FermataLength::Normal => 180,
            FermataLength::Long => 260,
        }
    }
}

enum Change {
    To(Pace),
    /// Gradually, to this percentage.
    Towards(Pace),
    /// Back to the tempo before the last gradual change.
    Back,
    /// Back to the first tempo of the piece.
    First,
}

/// The pace from each moment of a performance on.
pub(crate) fn tempo(piece: &Piece, steps: &[Step], holds: &[Hold]) -> Vec<(Fraction, Pace)> {
    let mut paces = follow(&changes(piece, steps), steps);
    for hold in holds {
        for moment in [hold.start, hold.end] {
            if let Err(place) = paces.binary_search_by_key(&moment, |(start, _)| *start) {
                let before = paces[place.saturating_sub(1)].1;
                paces.insert(place, (moment, before));
            }
        }
    }
    for (start, pace) in &mut paces {
        let held = holds
            .iter()
            .filter(|hold| hold.start <= *start && *start < hold.end)
            .map(|hold| hold.factor())
            .max();
        *pace = *pace * held.unwrap_or(100) / 100;
    }
    paces
}

/// All tempo marks in the order in which they are played.
fn changes(piece: &Piece, steps: &[Step]) -> Vec<(Fraction, Change)> {
    let mut changes = Vec::new();
    for step in steps {
        let mut own: Vec<_> = piece.measures[step.measure]
            .expressions
            .iter()
            .filter(|expression| expression.at < step.length)
            .filter_map(|expression| {
                let change = match &expression.kind {
                    ExpressionKind::Tempo(tempo) => mark(tempo)?,
                    ExpressionKind::TempoChange(text) => gradual(text)?,
                    _ => return None,
                };
                Some((step.start + expression.at, change))
            })
            .collect();
        own.sort_by_key(|(at, _)| *at);
        changes.extend(own);
    }
    changes
}

fn mark(tempo: &Tempo) -> Option<Change> {
    if let Some(pace) = tempo.metronome.and_then(pace) {
        return Some(Change::To(pace));
    }
    let words = tempo.words.as_ref()?.to_plain().to_lowercase();
    returning(&words).or_else(|| {
        let known = WORDS.iter().filter(|(word, _)| words.contains(word));
        let (_, speed) = known.max_by_key(|(word, _)| word.len())?;
        Some(Change::To(quarters(*speed)))
    })
}

fn gradual(text: &Text) -> Option<Change> {
    let words = text.to_plain().to_lowercase();
    returning(&words).or_else(|| {
        let known = GRADUAL.iter().find(|(word, _)| words.contains(word));
        known.map(|(_, percent)| Change::Towards(*percent))
    })
}

fn returning(words: &str) -> Option<Change> {
    let is_first = ["tempo i", "tempo 1", "tempo primo", "1o tempo"]
        .iter()
        .any(|word| words.contains(word));
    if is_first {
        Some(Change::First)
    } else {
        words.contains("a tempo").then_some(Change::Back)
    }
}

fn quarters(per_minute: u32) -> Pace {
    4 * 60_000_000_000 / Pace::from(per_minute)
}

/// The pace of a metronome mark, if it is one that can be played.
fn pace(metronome: Metronome) -> Option<Pace> {
    let unit = metronome.unit.length();
    let beats = u128::from(metronome.millibeats_per_minute);
    let top = MINUTE * 1000 * u128::try_from(unit.denominator()).ok()?;
    let bottom = beats * u128::try_from(unit.numerator()).ok()?;
    let pace = Pace::try_from(top.checked_div(bottom)?).ok()?;
    // From one to several thousand quarter notes a minute.
    (quarters(5000)..=quarters(1))
        .contains(&pace)
        .then_some(pace)
}

fn follow(changes: &[(Fraction, Change)], steps: &[Step]) -> Vec<(Fraction, Pace)> {
    let first = changes.first().and_then(|(at, change)| match change {
        Change::To(pace) if *at == Fraction::ZERO => Some(*pace),
        _ => None,
    });
    let first = first.unwrap_or_else(|| quarters(USUAL));
    // The tempo now, and the last one that was not reached gradually.
    let (mut now, mut steady) = (first, first);
    let mut paces = vec![(Fraction::ZERO, first)];
    let mut set = |at, pace| {
        paces.retain(|(start, _)| *start < at);
        paces.push((at, pace));
    };
    for (index, (at, change)) in changes.iter().enumerate() {
        match change {
            Change::To(pace) => (now, steady) = (*pace, *pace),
            Change::Back => now = steady,
            Change::First => (now, steady) = (first, first),
            Change::Towards(percent) => {
                let next = changes.get(index + 1).map(|(at, _)| *at);
                let end = next.map_or_else(
                    || end_of_gradual(*at, steps),
                    |next| next.min(end_of_gradual(*at, steps)),
                );
                // Many scores never say where the old tempo comes back, so
                // several changes in a row must not add up without end.
                let goal = (now * percent / 100).clamp(steady / 2, steady * 2);
                let sixteenths = ((end - *at) * 16).floor().clamp(1, 512);
                for part in 0..sixteenths {
                    let done = part.unsigned_abs();
                    let all = sixteenths.unsigned_abs();
                    let pace = (now * (all - done) + goal * done) / all;
                    set(*at + (end - *at) * Fraction::new(part, sixteenths), pace);
                }
                now = goal;
                set(end, now);
                continue;
            }
        }
        set(*at, now);
    }
    paces
}

/// Where a gradual change ends by itself.
fn end_of_gradual(at: Fraction, steps: &[Step]) -> Fraction {
    let next = steps.partition_point(|step| step.start <= at);
    let last = (next + GRADUAL_MEASURES - 1).min(steps.len()).max(1);
    steps
        .get(last - 1)
        .map_or(at, |step| step.start + step.length)
}

#[cfg(test)]
mod tests {
    use melodia_model::{Clef, Document, Expression, NoteValue, Placement, Scope};

    use super::*;

    /// The quarter notes per minute from each moment on. Every measure has four
    /// of them.
    fn play(
        measures: usize,
        marks: Vec<(usize, ExpressionKind)>,
        holds: &[Hold],
    ) -> Vec<(Fraction, u64)> {
        let mut document = Document::with_instrument("Flute", &[Clef::TREBLE], measures);
        for (measure, kind) in marks {
            let expression = Expression {
                id: document.ids.next(),
                scope: Scope::Piece,
                at: Fraction::ZERO,
                kind,
                placement: Placement::default(),
                hidden: false,
            };
            document.pieces[0].measures[measure]
                .expressions
                .push(expression);
        }
        let steps: Vec<Step> = (0..measures)
            .map(|measure| Step {
                measure,
                start: Fraction::from(i64::try_from(measure).unwrap()),
                length: Fraction::WHOLE,
            })
            .collect();
        tempo(&document.pieces[0], &steps, holds)
            .iter()
            .map(|(at, pace)| (*at, (quarters(1) + pace / 2) / pace))
            .collect()
    }

    fn words(words: &str) -> ExpressionKind {
        ExpressionKind::Tempo(Tempo {
            words: Some(Text::plain(words)),
            ..Tempo::default()
        })
    }

    #[test]
    fn a_metronome_mark_counts_its_own_note() {
        let mark = ExpressionKind::Tempo(Tempo {
            words: Some(Text::plain("Allegro")),
            metronome: Some(Metronome {
                unit: melodia_model::Duration::dotted(NoteValue::Quarter, 1),
                millibeats_per_minute: 60_000,
            }),
            show_metronome: true,
        });
        assert_eq!(play(1, vec![(0, mark)], &[]), [(Fraction::ZERO, 90)]);
        assert_eq!(play(1, vec![], &[]), [(Fraction::ZERO, 120)]);
    }

    #[test]
    fn words_give_a_tempo_when_there_is_no_number() {
        let marks = vec![
            (0, words("Allegro moderato ma non troppo")),
            (1, words("Allegretto")),
            (2, words("With love")),
            (3, words("Tempo I")),
        ];
        let expected = [(0, 116), (1, 112), (3, 116)];
        let expected = expected.map(|(at, speed)| (Fraction::from(at), speed));
        assert_eq!(play(4, marks, &[]), expected);
    }

    #[test]
    fn a_ritardando_slows_down_until_a_tempo() {
        let marks = vec![
            (0, words("Allegro")),
            (1, ExpressionKind::TempoChange(Text::plain("poco rit."))),
            (2, words("a tempo")),
        ];
        let played = play(3, marks, &[]);
        let speeds: Vec<u64> = played.iter().map(|(_, speed)| *speed).collect();
        assert_eq!(speeds.len(), 18);
        assert!(speeds[1..17].is_sorted_by(|a, b| a > b), "{speeds:?}");
        assert_eq!((speeds[0], speeds[17]), (132, 132));
    }

    #[test]
    fn many_ritardandos_do_not_stop_the_music() {
        let slower = |measure| (measure, ExpressionKind::TempoChange(Text::plain("rit.")));
        let played = play(100, (1..100).map(slower).collect(), &[]);
        assert_eq!(played.last().map(|(_, speed)| *speed), Some(60));
    }

    #[test]
    fn a_fermata_holds_its_note() {
        let hold = Hold {
            start: Fraction::new(1, 2),
            end: Fraction::new(3, 4),
            length: FermataLength::Normal,
        };
        let expected = [(0, 1, 120), (1, 2, 67), (3, 4, 120)];
        let expected = expected.map(|(top, bottom, speed)| (Fraction::new(top, bottom), speed));
        assert_eq!(play(1, vec![], &[hold]), expected);
    }
}

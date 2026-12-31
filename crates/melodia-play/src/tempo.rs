//! Tempo marks, gradual changes and fermatas.

use melodia_model::{ExpressionKind, FermataLength, Fraction, Metronome, Piece, Tempo, Text};

use crate::timeline::{Pace, Step};

/// Nanoseconds in a minute.
const MINUTE: u128 = 60_000_000_000;
/// The limits of what can be played: from one to several thousand quarter notes
/// a minute.
const SLOW: Pace = quarters(1);
const FAST: Pace = quarters(5000);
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
/// Longer words can follow, as in "ritardando", but "ritmico" is not one.
const GRADUAL: [(&str, Pace); 11] = [
    ("ritard", 135),
    ("riten", 135),
    ("rall", 135),
    ("calando", 135),
    ("allarg", 135),
    ("slow", 135),
    ("morendo", 135),
    ("accel", 75),
    ("stringe", 75),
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

/// Words for a sudden change, with the new pace in percent of the old.
const SUDDEN: [(&str, Pace); 3] = [("più mosso", 85), ("piu mosso", 85), ("meno mosso", 118)];

#[derive(Clone, Copy)]
enum Change {
    To(Pace),
    /// At once, to this percentage.
    By(Pace),
    /// Gradually, to this percentage.
    Towards(Pace),
    /// Back to the tempo before the last gradual change.
    Back,
    /// Back to the first tempo of the piece.
    First,
    /// Back in the score, to the tempo that is written there.
    Jump(Speed),
}

/// The tempo now, and the last one that was not reached gradually.
#[derive(Clone, Copy)]
struct Speed {
    now: Pace,
    steady: Pace,
}

/// The pace from each moment of a performance on.
pub(crate) fn tempo(piece: &Piece, steps: &[Step], holds: &[Hold]) -> Vec<(Fraction, Pace)> {
    let mut paces: Vec<_> = follow(&changes(piece, steps), steps)
        .into_iter()
        .map(|(start, speed)| (start, speed.now))
        .collect();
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
    let goes_back = |pair: &[Step]| pair[1].measure <= pair[0].measure;
    let written = if steps.windows(2).any(goes_back) {
        written(piece)
    } else {
        Vec::new()
    };
    let mut changes = Vec::new();
    let mut before = None;
    for step in steps {
        if before.is_some_and(|before| step.measure <= before) {
            changes.push((step.start, Change::Jump(written[step.measure])));
        }
        before = Some(step.measure);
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
        let is_gradual = |change: &Change| matches!(change, Change::Towards(_));
        own.sort_by_key(|(at, change)| (*at, is_gradual(change)));
        // Several staves can have the same words.
        own.dedup_by(|(at, change), (last, before)| {
            at == last && is_gradual(change) && is_gradual(before)
        });
        changes.extend(own);
    }
    changes
}

/// The tempo at the start of each measure when the piece is read once from the
/// start to the end.
fn written(piece: &Piece) -> Vec<Speed> {
    let starts = piece.measure_starts();
    let steps: Vec<Step> = (0..piece.measures.len())
        .map(|measure| Step {
            measure,
            start: starts[measure],
            length: starts[measure + 1] - starts[measure],
        })
        .collect();
    let speeds = follow(&changes(piece, &steps), &steps);
    let at = |step: &Step| {
        let next = speeds.partition_point(|(start, _)| *start <= step.start);
        speeds[next.saturating_sub(1)].1
    };
    steps.iter().map(at).collect()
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
    returning(&words)
        .or_else(|| {
            let sudden = SUDDEN.iter().find(|(word, _)| words.contains(word));
            sudden.map(|(_, percent)| Change::By(*percent))
        })
        .or_else(|| {
            if words.contains("string.") {
                return Some(Change::Towards(75));
            }
            words
                .split(|letter: char| !letter.is_alphabetic())
                .find_map(|word| {
                    if word == "rit" {
                        return Some(Change::Towards(135));
                    }
                    let known = GRADUAL.iter().find(|(start, _)| word.starts_with(start));
                    known.map(|(_, percent)| Change::Towards(*percent))
                })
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

const fn quarters(per_minute: u32) -> Pace {
    4 * 60_000_000_000 / per_minute as Pace
}

/// The pace of a metronome mark, if it is one that can be played.
fn pace(metronome: Metronome) -> Option<Pace> {
    let unit = metronome.unit.length();
    let beats = u128::from(metronome.millibeats_per_minute);
    let top = MINUTE * 1000 * u128::try_from(unit.denominator()).ok()?;
    let bottom = beats * u128::try_from(unit.numerator()).ok()?;
    let pace = Pace::try_from(top.checked_div(bottom)?).ok()?;
    (FAST..=SLOW).contains(&pace).then_some(pace)
}

fn follow(changes: &[(Fraction, Change)], steps: &[Step]) -> Vec<(Fraction, Speed)> {
    let first = changes.iter().find_map(|(_, change)| match change {
        Change::To(pace) => Some(*pace),
        _ => None,
    });
    let first = first.unwrap_or_else(|| quarters(USUAL));
    let even = |pace| Speed {
        now: pace,
        steady: pace,
    };
    let mut speed = even(quarters(USUAL));
    let mut speeds = vec![(Fraction::ZERO, speed)];
    let mut set = |at, speed| {
        speeds.retain(|(start, _)| *start < at);
        speeds.push((at, speed));
    };
    for (index, (at, change)) in changes.iter().enumerate() {
        match change {
            Change::To(pace) => speed = even(*pace),
            Change::By(percent) => speed = even((speed.steady * percent / 100).clamp(FAST, SLOW)),
            Change::Back => speed = even(speed.steady),
            Change::First => speed = even(first),
            Change::Jump(written) => speed = *written,
            Change::Towards(percent) => {
                let end = end_of_gradual(*at, steps);
                let next = changes.get(index + 1).map(|(at, _)| *at);
                let end = next.map_or(end, |next| next.min(end));
                // Many scores never say where the old tempo comes back, so
                // several changes in a row must not add up without end.
                let (slow, fast) = (speed.steady * 2, speed.steady / 2);
                let goal = (speed.now * percent / 100).clamp(fast, slow);
                let sixteenths = ((end - *at) * 16).floor().clamp(1, 512);
                for part in 0..sixteenths {
                    let done = part.unsigned_abs();
                    let all = sixteenths.unsigned_abs();
                    let now = (speed.now * (all - done) + goal * done) / all;
                    let place = *at + (end - *at) * Fraction::new(part, sixteenths);
                    set(place, Speed { now, ..speed });
                }
                speed.now = goal;
                set(end, speed);
                continue;
            }
        }
        set(*at, speed);
    }
    speeds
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
        let document = score(measures, marks);
        let route: Vec<usize> = (0..measures).collect();
        play_route(&document, &route, holds)
    }

    fn score(measures: usize, marks: Vec<(usize, ExpressionKind)>) -> Document {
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
        document
    }

    fn play_route(document: &Document, route: &[usize], holds: &[Hold]) -> Vec<(Fraction, u64)> {
        let steps: Vec<Step> = (0..)
            .zip(route)
            .map(|(start, measure)| Step {
                measure: *measure,
                start: Fraction::from(start),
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

    fn change(words: &str) -> ExpressionKind {
        ExpressionKind::TempoChange(Text::plain(words))
    }

    #[test]
    fn a_repeat_goes_back_to_its_own_tempo() {
        let marks = vec![(0, words("Allegro")), (2, change("rit."))];
        let score = score(4, marks);
        let played = play_route(&score, &[0, 1, 2, 1, 2, 3], &[]);
        let at = |moment: i64| {
            let next = played.partition_point(|(start, _)| *start <= Fraction::from(moment));
            played[next - 1].1
        };
        assert_eq!((at(1), at(3), at(4), at(5)), (132, 132, 132, 112));
    }

    #[test]
    fn words_in_two_staves_count_once() {
        let once = play(3, vec![(0, change("rall."))], &[]);
        let twice = play(3, vec![(0, change("rall.")), (0, change("rall."))], &[]);
        assert_eq!(once, twice);
    }

    #[test]
    fn only_words_for_the_tempo_change_it() {
        let marks = vec![(0, change("Ritmico")), (1, change("Strings"))];
        assert_eq!(play(2, marks, &[]), [(Fraction::ZERO, 120)]);
        let sudden = vec![(1, change("Più mosso"))];
        let expected = [(Fraction::ZERO, 120), (Fraction::from(1), 141)];
        assert_eq!(play(2, sudden, &[]), expected);
    }

    #[test]
    fn the_first_tempo_can_come_after_a_pickup() {
        let marks = vec![
            (1, words("Lento")),
            (2, words("Presto")),
            (3, words("Tempo I")),
        ];
        let expected = [(0, 120), (1, 52), (2, 176), (3, 52)];
        let expected = expected.map(|(at, speed)| (Fraction::from(at), speed));
        assert_eq!(play(4, marks, &[]), expected);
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

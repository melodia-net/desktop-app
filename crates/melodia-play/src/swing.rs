//! Swing: eighth notes after the beat come late.

use std::collections::{BTreeMap, HashMap};

use melodia_model::{Entry, ExpressionKind, Fraction, Piece, StaffId, Tremolo, timed};

use crate::metronome::Beats;
use crate::timeline::Step;

/// How late the eighth notes between the beats come.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Swing {
    /// As written.
    Straight,
    /// A little.
    Light,
    /// As the last note of a triplet.
    Standard,
    /// As a sixteenth note.
    Hard,
}

impl Swing {
    /// Where the second eighth note comes in a quarter note.
    fn second(self) -> Fraction {
        match self {
            Self::Straight => Fraction::new(1, 8),
            Self::Light => Fraction::new(3, 20),
            Self::Standard => Fraction::new(1, 6),
            Self::Hard => Fraction::new(3, 16),
        }
    }

    /// What words in the score ask for, if they are about this.
    fn read(words: &str) -> Option<Self> {
        let words = words.to_lowercase();
        let has = |all: &[&str]| all.iter().any(|word| words.contains(word));
        // A straight mute goes into a trumpet, and straight-ahead jazz swings.
        let straight = [
            "straight 8",
            "straight eight",
            "straight feel",
            "even 8",
            "even eight",
            "no swing",
        ];
        if words.trim() == "straight" || has(&straight) {
            Some(Self::Straight)
        } else if !has(&["swing", "swung", "shuffle"]) {
            None
        } else if has(&["light"]) {
            Some(Self::Light)
        } else if has(&["hard", "heavy"]) {
            Some(Self::Hard)
        } else {
            Some(Self::Standard)
        }
    }
}

/// The moments that swing for each staff, and when they come instead, in played
/// time.
pub(crate) type Late = HashMap<(StaffId, Fraction), Fraction>;

/// Finds the eighth notes that swing. `chosen` counts more than what the score
/// says.
pub(crate) fn late(piece: &Piece, steps: &[Step], chosen: Option<Swing>) -> Late {
    let written = if chosen.is_none() {
        written(piece)
    } else {
        BTreeMap::new()
    };
    let mut late = Late::new();
    if chosen == Some(Swing::Straight) || (chosen.is_none() && written.is_empty()) {
        return late;
    }
    let quarter = Fraction::new(1, 4);
    for step in steps {
        let missing = Beats::new(piece, step.measure).missing;
        for (staff, music) in &piece.measures[step.measure].music {
            // Music that counts in dotted notes has no eighths to swing.
            let beats = piece.time_at(*staff, step.measure).beats();
            if beats.iter().any(|beat| into(*beat).1 != Fraction::ZERO) {
                continue;
            }
            // Whether each quarter note has an eighth to swing, and nothing else
            // after its start.
            let mut quarters: BTreeMap<i64, bool> = BTreeMap::new();
            for (at, entries) in music.layers.iter().flat_map(|layer| layer.passages()) {
                for timed in timed(at, entries) {
                    let is_heard = timed.at < step.length && !timed.entry.silent;
                    if timed.entry.grace.is_some() || !is_heard {
                        continue;
                    }
                    // A tremolo is short for the notes that it repeats.
                    let stroke = stroke(timed.entry).unwrap_or(timed.length);
                    let end = (timed.at + timed.length).min(step.length);
                    let mut at = timed.at;
                    while at < end && stroke > Fraction::ZERO {
                        let (number, after) = into(at + missing);
                        if after != Fraction::ZERO {
                            let swings = quarters.entry(number).or_insert(true);
                            *swings &= after == Fraction::new(1, 8);
                        }
                        at += stroke;
                    }
                }
            }
            for (number, _) in quarters.into_iter().filter(|(_, swings)| *swings) {
                let start = quarter * number;
                let own = start + Fraction::new(1, 8) - missing;
                let written = written.range(..=(step.measure, own)).next_back();
                let swing = chosen.or(written.map(|(_, swing)| *swing));
                if let Some(swing) = swing {
                    let instead = start + swing.second() - missing;
                    late.insert((*staff, step.start + own), step.start + instead);
                }
            }
        }
    }
    late
}

/// How long each note of a tremolo is, if an entry has one.
pub(crate) fn stroke(entry: &Entry) -> Option<Fraction> {
    let Some(Tremolo::Repeated(strokes @ 1..=5)) = entry.tremolo else {
        return None;
    };
    let flags = entry.duration.value.flags() + strokes;
    Some(Fraction::new(1, 4 << flags.min(8)))
}

/// The quarter note that a moment is in, and the time since its start.
fn into(at: Fraction) -> (i64, Fraction) {
    let number = (at.numerator() * 4).div_euclid(at.denominator());
    (number, at - Fraction::new(1, 4) * number)
}

/// What the words in the score say, by measure and time. They are for the whole
/// band, because they often stand above its top staff only.
fn written(piece: &Piece) -> BTreeMap<(usize, Fraction), Swing> {
    let mut swings = BTreeMap::new();
    for (number, measure) in piece.measures.iter().enumerate() {
        for expression in &measure.expressions {
            let words = match &expression.kind {
                ExpressionKind::Tempo(tempo) => tempo.words.as_ref(),
                ExpressionKind::Dynamic { words, .. } => words.as_ref(),
                ExpressionKind::TempoChange(text)
                | ExpressionKind::Expressive(text)
                | ExpressionKind::Technique(text) => Some(text),
                ExpressionKind::RehearsalMark(_) => None,
            };
            if let Some(swing) = words.and_then(|words| Swing::read(&words.to_plain())) {
                swings.insert((number, expression.at), swing);
            }
        }
    }
    swings
}

//! Divides the time of a MIDI file into measures.

use melodia_model::{
    Duration, Expression, ExpressionKind, Fraction, Ids, Metronome, NoteValue, Piece, Placement,
    Scope, Tempo, TimeSignature,
};

use super::source::Source;
use crate::file::Message;

/// No score is this long, but a damaged file can claim to be.
const MOST: usize = 20_000;

/// This part of a quarter note is still the same moment for tempos and times.
const LATE: i64 = 8;

/// A measure, with moments as in [`Source`].
#[derive(Clone, Debug)]
pub(super) struct Bar {
    pub(super) start: i64,
    pub(super) length: i64,
    pub(super) time: TimeSignature,
}

#[derive(Debug)]
pub(super) struct Bars {
    pub(super) all: Vec<Bar>,
    /// Whether the first one is a pickup.
    has_pickup: bool,
    pub(super) quarter: i64,
}

impl Bars {
    /// Measures up to the end. Nothing if there would be far too many.
    pub(super) fn new(source: &Source, end: i64) -> Option<Self> {
        let quarter = source.quarter;
        let mut times: Vec<(i64, TimeSignature)> = Vec::new();
        for (at, message) in &source.signs {
            if let Message::Time(count, unit) = *message
                && let Some(time) = time(count, unit)
            {
                times.retain(|(other, _)| other != at);
                if times.last().is_none_or(|(_, last)| *last != time) {
                    times.push((*at, time));
                }
            }
        }
        let mut all: Vec<Bar> = Vec::new();
        let mut start = 0;
        let mut now = TimeSignature::default();
        // Rounded times can come a little after the barline that they belong to.
        let late = quarter / LATE;
        let mut times = times.into_iter().peekable();
        // The end can be a little late.
        while start < end - quarter / 16 || all.is_empty() {
            while let Some((_, time)) = times.next_if(|(at, _)| *at < start + late) {
                now = time;
            }
            let full = to_fine(now.length(), quarter);
            // A new time starts a new measure, also in the middle of one.
            let next = times.peek().map(|(at, _)| *at - start);
            let length = next.filter(|next| *next < full).unwrap_or(full);
            // Written notes only fit in places for them.
            let step = quarter / 16;
            let length = ((length + step / 2) / step * step).max(step);
            if all.len() >= MOST {
                return None;
            }
            all.push(Bar {
                start,
                length,
                time: now.clone(),
            });
            start += length;
        }
        // Notation programs write a pickup as a measure with a time of its own. A
        // piece that really starts with one shorter measure looks the same, but
        // is much rarer.
        let has_pickup = matches!(
            all.as_slice(),
            [first, second, ..]
                if first.time != second.time && first.length * 2 <= second.length
        );
        if has_pickup {
            all[0].time = all[1].time.clone();
        }
        Some(Self {
            all,
            has_pickup,
            quarter,
        })
    }

    pub(super) fn to_fraction(&self, length: i64) -> Fraction {
        Fraction::new(length, self.quarter * 4)
    }

    /// The measure that a moment is in. The last one goes on for ever.
    pub(super) fn find(&self, moment: i64) -> usize {
        let next = self.all.partition_point(|bar| bar.start <= moment);
        next.saturating_sub(1)
    }

    /// Writes the time signatures and tempos.
    pub(super) fn write(&self, ids: &mut Ids, piece: &mut Piece, source: &Source) {
        let mut last = None;
        for (bar, measure) in self.all.iter().zip(&mut piece.measures) {
            if last != Some(&bar.time) {
                measure.time = Some(bar.time.clone());
                last = Some(&bar.time);
            }
            let length = self.to_fraction(bar.length);
            if length != bar.time.length() {
                measure.length = Some(length);
            }
        }
        if self.has_pickup {
            piece.measures[0].unnumbered = true;
        }
        self.write_tempos(ids, piece, source);
    }

    fn write_tempos(&self, ids: &mut Ids, piece: &mut Piece, source: &Source) {
        // The measure of each tempo, the moment in it, and the tempo.
        let mut tempos: Vec<(usize, i64, u32)> = Vec::new();
        for (at, message) in &source.signs {
            let Message::Tempo(tempo @ 1..) = *message else {
                continue;
            };
            let late = self.quarter / LATE;
            let bar = self.find(at + late);
            // It is written where a beat or its half starts.
            let half = self.quarter / 2;
            let since = (at + late - self.all[bar].start) / half * half;
            if tempos
                .last()
                .is_some_and(|last| (last.0, last.1) == (bar, since))
            {
                tempos.pop();
            }
            tempos.push((bar, since, tempo));
        }
        // Without any at the start, a file has this one.
        let is_first = tempos
            .first()
            .is_some_and(|first| (first.0, first.1) == (0, 0));
        let mut written = (!is_first).then_some(500_000);
        for (index, &(bar, since, now)) in tempos.iter().enumerate() {
            let differs = |other: u32| other.abs_diff(now) > now / 12;
            // Someone who only slows down or lingers has no new tempo.
            let mut soon = tempos[index + 1..]
                .iter()
                .take_while(|(other, ..)| *other <= bar + 1);
            if written
                .is_some_and(|written| !differs(written) || soon.any(|(.., tempo)| differs(*tempo)))
            {
                continue;
            }
            written = Some(now);
            piece.measures[bar].expressions.push(Expression {
                id: ids.next(),
                scope: Scope::Piece,
                at: self.to_fraction(since),
                kind: ExpressionKind::Tempo(Tempo {
                    words: None,
                    metronome: Some(metronome(now, &self.all[bar].time)),
                    show_metronome: true,
                }),
                placement: Placement::Auto,
                hidden: false,
            });
        }
    }
}

fn to_fine(length: Fraction, quarter: i64) -> i64 {
    let fine = length * (quarter * 4);
    fine.numerator() / fine.denominator()
}

/// A time signature from its numbers, if there is such a one.
fn time(count: u8, unit: u8) -> Option<TimeSignature> {
    let units = [
        NoteValue::Whole,
        NoteValue::Half,
        NoteValue::Quarter,
        NoteValue::Eighth,
        NoteValue::N16th,
        NoteValue::N32nd,
        NoteValue::N64th,
    ];
    let unit = *units.get(usize::from(unit))?;
    (count > 0).then(|| TimeSignature::new(count.into(), unit))
}

/// A metronome mark that counts the beats, from microseconds in a quarter note.
fn metronome(tempo: u32, time: &TimeSignature) -> Metronome {
    let beats = time.beats();
    let first = beats.first().copied().unwrap_or(Fraction::QUARTER);
    let is_even = beats.iter().all(|beat| *beat == first);
    let unit = Duration::from_length(first).filter(|_| is_even);
    let unit = unit.unwrap_or(NoteValue::Quarter.into());
    // Quarters in a minute, divided by quarters in a beat.
    let speed = Fraction::from(60_000_000) / Fraction::from(i64::from(tempo));
    let speed = speed * Fraction::QUARTER / unit.length();
    let half = Fraction::new(1, 2);
    let speed = speed + half;
    // Whole beats, since most programs round them when they write the file.
    let whole = speed.numerator().div_euclid(speed.denominator()).max(1);
    Metronome {
        unit,
        millibeats_per_minute: u32::try_from(whole * 1000).unwrap_or(120_000),
    }
}

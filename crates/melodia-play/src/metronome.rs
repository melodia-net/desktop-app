//! The clicks of a metronome.

use std::time::Duration;

use melodia_model::{Fraction, Piece};

use crate::perform::Rendition;
use crate::performance::{Note, Part, Performance, Sound};
use crate::tempo::tempo;
use crate::timeline::{Place, Timeline, time_of};

/// The metronome is a pair of wood blocks in the drum kit.
pub const CLICK: Sound = Sound::drums(0);
/// The key for the first beat of a measure, and the one for the others.
pub const CLICK_KEYS: [u8; 2] = [76, 77];
/// How hard they are struck.
const LEVELS: [u8; 2] = [110, 80];
const LENGTH: Duration = Duration::from_millis(50);

/// The beats of a measure, as if it were full.
pub(crate) struct Beats {
    pub(crate) lengths: Vec<Fraction>,
    length: Fraction,
    /// What an upbeat leaves out before it.
    pub(crate) missing: Fraction,
}

impl Beats {
    pub(crate) fn new(piece: &Piece, measure: usize) -> Self {
        let measures = piece.measures.iter().take(measure + 1).rev();
        let time = measures.clone().find_map(|measure| measure.time.clone());
        let lengths = time.unwrap_or_default().beats();
        let length = lengths.iter().copied().sum();
        let own = piece.measure_length(measure);
        let has_number = measures.clone().next().is_some_and(|own| !own.unnumbered);
        let missing = if own < length && (measure == 0 || !has_number) {
            length - own
        } else {
            Fraction::ZERO
        };
        Self {
            lengths,
            length,
            missing,
        }
    }

    /// The beats before `end`. A longer measure goes on counting.
    fn until(&self, end: Fraction) -> Vec<Fraction> {
        let mut beats = Vec::new();
        let mut at = Fraction::ZERO;
        let lengths = self.lengths.iter().filter(|beat| **beat > Fraction::ZERO);
        for beat in lengths.cycle() {
            if at >= end {
                break;
            }
            beats.push(at);
            at += *beat;
        }
        beats
    }
}

/// A click that is over at `end` at the latest.
fn click(part: usize, start: Duration, end: Duration, is_first: bool) -> Note {
    let which = usize::from(!is_first);
    Note {
        part,
        start,
        end: end.min(start + LENGTH),
        key: CLICK_KEYS[which],
        velocity: LEVELS[which],
    }
}

impl Rendition {
    /// Adds a last part for the metronome. It plays along if `is_heard`, and
    /// otherwise waits for [`count_in`].
    #[must_use]
    pub fn with_metronome(mut self, piece: &Piece, is_heard: bool) -> Self {
        let mut clicks = Vec::new();
        let part = self.performance.parts().len();
        for step in self.timeline.steps.iter().filter(|_| is_heard) {
            let beats = Beats::new(piece, step.measure);
            for beat in beats.until(beats.missing + step.length) {
                if beat >= beats.missing {
                    let start = self.timeline.time(step.start + beat - beats.missing);
                    let end = self.timeline.end();
                    clicks.push(click(part, start, end, beat == Fraction::ZERO));
                }
            }
        }
        self.performance = self.performance.with_part(Part { sound: CLICK }, clicks);
        self
    }
}

/// Counts one measure, in the time and tempo of a place that is about to be
/// played from. Within a measure, it goes on counting up to the place.
///
/// The performance must come from [`Rendition::with_metronome`]. What is
/// returned has the same parts, and is over when the music has to start.
#[must_use]
pub fn count_in(
    piece: &Piece,
    performance: &Performance,
    timeline: &Timeline,
    place: Place,
    moment: Duration,
) -> Performance {
    let beats = Beats::new(piece, place.measure);
    // A fermata right there does not slow it down.
    let steps = &timeline.steps;
    let steady = Timeline::new(steps.clone(), &tempo(piece, steps, &[]));
    let played = timeline.step(moment).map(|(_, played)| played);
    let pace = steady.pace(steady.time(played.unwrap_or(Fraction::ZERO)));
    let rest = beats.missing + place.at;
    let end = time_of(beats.length + rest, pace);
    let part = performance.parts().len().saturating_sub(1);
    let full = beats.until(beats.length).into_iter();
    let full = full.map(|beat| (beat, beat));
    let again = beats.until(rest).into_iter();
    let again = again.map(|beat| (beat, beats.length + beat));
    let clicks = full.chain(again);
    let clicks =
        clicks.map(|(beat, at)| click(part, time_of(at, pace), end, beat == Fraction::ZERO));
    Performance::new(performance.parts().to_vec(), clicks.collect(), Vec::new()).lasting(end)
}

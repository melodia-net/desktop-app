//! The clicks of a metronome.

use std::time::Duration;

use melodia_model::{Fraction, Piece};

use crate::perform::Rendition;
use crate::performance::{Note, Part, Performance, Sound};
use crate::timeline::{Pace, Place, Timeline, time_of};

/// The metronome is a pair of wood blocks in the drum kit.
pub const CLICK: Sound = Sound::drums(0);
/// The key for the first beat of a measure, and the one for the others.
pub const CLICK_KEYS: [u8; 2] = [76, 77];
/// How hard they are struck.
const LEVELS: [u8; 2] = [110, 80];
const LENGTH: Duration = Duration::from_millis(50);

/// The beats of a measure, as if it were full.
struct Beats {
    starts: Vec<Fraction>,
    length: Fraction,
    /// What an upbeat leaves out before it.
    missing: Fraction,
}

impl Beats {
    fn new(piece: &Piece, measure: usize) -> Self {
        let first = piece.staves.first();
        let time = first.map(|staff| piece.time_at(staff.id, measure));
        let mut length = Fraction::ZERO;
        let starts = time.unwrap_or_default().beats().into_iter().map(|beat| {
            let start = length;
            length += beat;
            start
        });
        let starts = starts.collect();
        let own = piece.measure_length(measure);
        let missing = if measure == 0 && own < length {
            length - own
        } else {
            Fraction::ZERO
        };
        Self {
            starts,
            length,
            missing,
        }
    }
}

fn click(part: usize, start: Duration, is_first: bool) -> Note {
    let which = usize::from(!is_first);
    Note {
        part,
        start,
        end: start + LENGTH,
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
            for beat in beats.starts {
                let Some(at) = (beat >= beats.missing).then(|| beat - beats.missing) else {
                    continue;
                };
                if at < step.length {
                    let start = self.timeline.time(step.start + at);
                    clicks.push(click(part, start, beat == Fraction::ZERO));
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
    let pace: Pace = timeline.pace(moment);
    let end = beats.length + beats.missing + place.at;
    let part = performance.parts().len().saturating_sub(1);
    let again = beats
        .starts
        .iter()
        .map(|beat| (*beat, beats.length + *beat));
    let once = beats.starts.iter().map(|beat| (*beat, *beat));
    let clicks = once.chain(again).filter(|(_, at)| *at < end);
    let clicks = clicks.map(|(beat, at)| click(part, time_of(at, pace), beat == Fraction::ZERO));
    Performance::new(performance.parts().to_vec(), clicks.collect(), Vec::new())
        .lasting(time_of(end, pace))
}

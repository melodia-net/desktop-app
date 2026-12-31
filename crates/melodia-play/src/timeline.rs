//! When each moment of the score is heard.

use std::time::Duration;

use melodia_model::Fraction;

/// A place in the score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// Index of the measure in the piece.
    pub measure: usize,
    /// Time since the start of the measure.
    pub at: Fraction,
}

/// How long a whole note takes, in nanoseconds.
pub(crate) type Pace = u64;

/// Connects the places of a score with the moments of its performance, both
/// ways. A cursor follows it.
///
/// Musical time that has been played counts from the start of the performance,
/// so a repeated measure has two such times.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timeline {
    /// Each measure in the order in which it is played, with its musical time.
    pub(crate) steps: Vec<Step>,
    /// Stretches of the same tempo. The first starts at zero.
    tempo: Vec<Stretch>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) measure: usize,
    pub(crate) start: Fraction,
    pub(crate) length: Fraction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stretch {
    start: Fraction,
    time: Duration,
    pace: Pace,
}

/// Musical places between two notes are given in this fraction of a whole note.
const FINE: i64 = 1 << 16;

impl Timeline {
    /// `tempo` has the pace from each musical time on, in order.
    pub(crate) fn new(steps: Vec<Step>, tempo: &[(Fraction, Pace)]) -> Self {
        let mut stretches: Vec<Stretch> = Vec::with_capacity(tempo.len());
        for &(start, pace) in tempo {
            let time = stretches
                .last()
                .map_or(Duration::ZERO, |last| last.time_at(start));
            stretches.push(Stretch { start, time, pace });
        }
        Self {
            steps,
            tempo: stretches,
        }
    }

    /// When a musical time of the performance is heard.
    pub(crate) fn time(&self, played: Fraction) -> Duration {
        let next = self
            .tempo
            .partition_point(|stretch| stretch.start <= played);
        self.tempo[..next]
            .last()
            .map_or(Duration::ZERO, |stretch| stretch.time_at(played))
    }

    /// The tempo at a moment.
    pub(crate) fn pace(&self, time: Duration) -> Pace {
        let next = self.tempo.partition_point(|stretch| stretch.time <= time);
        self.tempo[..next].last().map_or(0, |stretch| stretch.pace)
    }

    /// When the performance has gone through the whole score.
    #[must_use]
    pub fn end(&self) -> Duration {
        self.steps
            .last()
            .map_or(Duration::ZERO, |step| self.time(step.start + step.length))
    }

    /// The place that is heard at a moment. After the end, this is the end of
    /// the last measure. A piece without measures has none.
    #[must_use]
    pub fn place(&self, time: Duration) -> Option<Place> {
        let (step, played) = self.step(time)?;
        let step = self.steps[step];
        Some(Place {
            measure: step.measure,
            at: (played - step.start).min(step.length),
        })
    }

    /// The index of the step that is heard at a moment, and the musical time.
    /// The measures in the order in which they are played, repeats included. Each
    /// has its index, its start and its length in written time.
    pub fn measures(&self) -> impl Iterator<Item = (usize, Fraction, Fraction)> {
        let steps = self.steps.iter();
        steps.map(|step| (step.measure, step.start, step.length))
    }

    /// Each change of tempo: when it happens, in written time with repeats, and
    /// how many nanoseconds a whole note takes from then on.
    pub fn tempo(&self) -> impl Iterator<Item = (Fraction, u64)> {
        let stretches = self.tempo.iter();
        stretches.map(|stretch| (stretch.start, stretch.pace))
    }

    /// The written time, repeats included, that a moment comes after.
    #[must_use]
    pub fn played(&self, time: Duration) -> Fraction {
        self.step(time).map_or(Fraction::ZERO, |(_, played)| played)
    }

    pub(crate) fn step(&self, time: Duration) -> Option<(usize, Fraction)> {
        let next = self.tempo.partition_point(|stretch| stretch.time <= time);
        let stretch = self.tempo[..next].last()?;
        let since = (time - stretch.time).as_nanos();
        // Moments are cut to whole nanoseconds, so rounding up here leads back
        // to the place that they came from.
        let since = (since * FINE.unsigned_abs() as u128).div_ceil(u128::from(stretch.pace.max(1)));
        let played = stretch.start + Fraction::new(i64::try_from(since).ok()?, FINE);
        let next = self.steps.partition_point(|step| step.start <= played);
        Some((next.checked_sub(1)?, played))
    }

    /// When a place is heard for the first time. Nothing if it is never played.
    #[must_use]
    pub fn moment(&self, place: Place) -> Option<Duration> {
        self.moment_in_pass(place, 0)
    }

    /// When a place is heard in a pass, counted from 0, or in the last one if
    /// there are fewer. Nothing if it is never played.
    #[must_use]
    pub fn moment_in_pass(&self, place: Place, pass: usize) -> Option<Duration> {
        let steps = self.steps.iter();
        let mut passes = steps.filter(|step| step.measure == place.measure);
        let first = passes.next()?;
        let step = passes.take(pass).last().unwrap_or(first);
        Some(self.time(step.start + place.at.clamp(Fraction::ZERO, step.length)))
    }

    /// How often the measure that is heard at a moment has been played before.
    #[must_use]
    pub fn pass(&self, time: Duration) -> usize {
        let Some((step, _)) = self.step(time) else {
            return 0;
        };
        let before = self.steps[..step].iter();
        before
            .filter(|before| before.measure == self.steps[step].measure)
            .count()
    }
}

impl Stretch {
    fn time_at(&self, played: Fraction) -> Duration {
        self.time + time_of(played - self.start, self.pace)
    }
}

/// How long a musical length takes.
pub(crate) fn time_of(length: Fraction, pace: Pace) -> Duration {
    let nanoseconds =
        i128::from(length.numerator()) * i128::from(pace) / i128::from(length.denominator());
    Duration::from_nanos(u64::try_from(nanoseconds).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Pace = 1_000_000_000;

    /// Two measures of a whole note, the first played twice. A whole note takes
    /// two seconds, and one from the second time on.
    fn timeline() -> Timeline {
        let step = |measure, start| Step {
            measure,
            start: Fraction::from(start),
            length: Fraction::WHOLE,
        };
        let tempo = [(Fraction::ZERO, 2 * SECOND), (Fraction::from(1), SECOND)];
        Timeline::new(vec![step(0, 0), step(0, 1), step(1, 2)], &tempo)
    }

    #[test]
    fn a_cursor_goes_through_repeats() {
        let timeline = timeline();
        let place = |ms, measure, top, bottom| {
            let expected = Place {
                measure,
                at: Fraction::new(top, bottom),
            };
            let place = timeline.place(Duration::from_millis(ms));
            assert_eq!(place, Some(expected), "{ms}");
        };
        place(0, 0, 0, 1);
        place(1000, 0, 1, 2);
        place(2000, 0, 0, 1);
        place(2500, 0, 1, 2);
        place(3750, 1, 3, 4);
        place(9000, 1, 1, 1);
        assert_eq!(timeline.end(), Duration::from_secs(4));
    }

    #[test]
    fn a_moment_leads_back_to_its_place() {
        let steps = [0, 3, 6].map(|quarters| Step {
            measure: usize::try_from(quarters).unwrap() / 3,
            start: Fraction::new(quarters, 4),
            length: Fraction::new(3, 4),
        });
        // 132 quarter notes a minute do not divide into whole nanoseconds.
        let timeline = Timeline::new(steps.to_vec(), &[(Fraction::ZERO, 1_818_181_818)]);
        for measure in 0..3 {
            for at in [Fraction::ZERO, Fraction::new(1, 4)] {
                let place = Place { measure, at };
                let moment = timeline.moment(place).unwrap();
                assert_eq!(timeline.place(moment), Some(place));
            }
        }
    }

    #[test]
    fn a_place_is_found_the_first_time() {
        let moment = |measure, at| timeline().moment(Place { measure, at });
        assert_eq!(moment(0, Fraction::new(1, 2)), Some(Duration::from_secs(1)));
        assert_eq!(moment(1, Fraction::ZERO), Some(Duration::from_secs(3)));
        assert_eq!(moment(2, Fraction::ZERO), None);
        let timeline = timeline();
        let half = Place {
            measure: 0,
            at: Fraction::new(1, 2),
        };
        for (pass, ms) in [(0, 1000), (1, 2500), (2, 2500)] {
            let time = Duration::from_millis(ms);
            assert_eq!(timeline.moment_in_pass(half, pass), Some(time));
            assert_eq!(timeline.pass(time), pass.min(1));
        }
    }
}

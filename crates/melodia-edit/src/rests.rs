//! Divides time into written durations.

use melodia_model::{Duration, Fraction, NoteValue};

/// The durations that fill the time between two moments of a measure, divided
/// so that the beats can be seen. Nothing if no written duration fits, as in
/// the middle of a tuplet.
pub(crate) fn fill(from: Fraction, to: Fraction, beats: &[Fraction]) -> Option<Vec<Duration>> {
    let mut result = Vec::new();
    let mut at = from;
    // The beat that `at` is in.
    let mut start = Fraction::ZERO;
    let can_join = beats.len().is_multiple_of(2) && beats.windows(2).all(|two| two[0] == two[1]);
    let mut beats = beats.iter().copied().peekable();
    while at < to {
        while let Some(beat) = beats.next_if(|beat| start + *beat <= at) {
            start += beat;
        }
        let beat = beats.peek().copied();
        let inside = at - start;
        let next = match beat {
            // A beat on its own, dotted in compound time.
            Some(beat) if inside == Fraction::ZERO && at + beat <= to && is_dotted(beat) => {
                Duration::from_length(beat)?
            }
            // Beats of an ordinary measure join where that keeps the middle clear.
            Some(beat) if !is_dotted(beat) && can_join => longest(at, to)?,
            Some(beat) => longest(inside, (to - start).min(beat))?,
            None => longest(at, to)?,
        };
        result.push(next);
        at += next.length();
    }
    Some(result)
}

/// The same for a note, which is written as one where that is usual: a half note
/// on the second beat of 3/4, but not one over the middle of 4/4.
pub(crate) fn fill_note(from: Fraction, to: Fraction, beats: &[Fraction]) -> Option<Vec<Duration>> {
    let mut starts = vec![Fraction::ZERO];
    for beat in beats {
        starts.push(starts[starts.len() - 1] + *beat);
    }
    let is_compound = beats.iter().any(|beat| is_dotted(*beat));
    let ends_well = !is_compound || starts.contains(&to);
    let middle = starts[starts.len() - 1] / Fraction::from(2);
    let hides_middle =
        !is_compound && beats.len() == 4 && from > Fraction::ZERO && from < middle && to > middle;
    let one = Duration::from_length(to - from).filter(|one| one.dots <= 1);
    match one {
        Some(one) if starts.contains(&from) && ends_well && !hides_middle => Some(vec![one]),
        _ => fill(from, to, beats),
    }
}

/// The beats inside a tuplet, or anywhere without a time signature.
pub(crate) fn no_beats() -> &'static [Fraction] {
    &[]
}

fn is_dotted(beat: Fraction) -> bool {
    beat.numerator() != 1
}

/// The longest undotted value that starts at a multiple of itself.
fn longest(at: Fraction, to: Fraction) -> Option<Duration> {
    let is_whole = |number: Fraction| number.denominator() == 1;
    let up_to_breve = NoteValue::ALL
        .into_iter()
        .filter(|value| *value <= NoteValue::Breve);
    up_to_breve
        .rev()
        .find(|value| at + value.length() <= to && is_whole(at / value.length()))
        .map(Duration::from)
}

#[cfg(test)]
mod tests {
    use NoteValue::{Eighth, Half, N16th, Quarter, Whole};

    use melodia_model::TimeSignature;

    use super::*;

    fn check(count: u16, unit: NoteValue, from: (i64, i64), expected: &[Duration]) {
        let time = TimeSignature::new(count, unit);
        let from = Fraction::new(from.0, from.1);
        let filled = fill(from, time.length(), &time.beats()).unwrap();
        assert_eq!(filled, expected, "{count}/{unit:?} from {from}");
    }

    #[test]
    fn rests_show_the_beats() {
        let plain = Duration::from;
        let dotted = Duration::dotted(Quarter, 1);
        check(4, Quarter, (0, 1), &[plain(Whole)]);
        check(4, Quarter, (1, 4), &[plain(Quarter), plain(Half)]);
        check(4, Quarter, (1, 2), &[plain(Half)]);
        check(
            4,
            Quarter,
            (1, 16),
            &[plain(N16th), plain(Eighth), plain(Quarter), plain(Half)],
        );
        check(3, Quarter, (1, 4), &[plain(Quarter), plain(Quarter)]);
        check(3, Quarter, (0, 1), &[plain(Quarter); 3]);
        check(6, Eighth, (0, 1), &[dotted; 2]);
        check(6, Eighth, (1, 8), &[plain(Eighth), plain(Eighth), dotted]);
        check(5, Quarter, (3, 4), &[plain(Quarter); 2]);
        check(6, Eighth, (1, 4), &[plain(Eighth), dotted]);
    }

    #[test]
    fn notes_are_written_as_one_where_that_is_usual() {
        let check = |count, unit, from: (i64, i64), to: (i64, i64), expected: usize| {
            let beats = TimeSignature::new(count, unit).beats();
            let (from, to) = (Fraction::new(from.0, from.1), Fraction::new(to.0, to.1));
            let filled = fill_note(from, to, &beats).unwrap();
            assert_eq!(filled.len(), expected, "{from} to {to} of {count}/{unit:?}");
        };
        check(3, Quarter, (1, 4), (3, 4), 1);
        check(3, Quarter, (0, 1), (3, 4), 1);
        check(4, Quarter, (1, 4), (1, 1), 2);
        check(4, Quarter, (0, 1), (3, 4), 1);
        check(4, Quarter, (5, 8), (1, 1), 2);
        check(6, Eighth, (0, 1), (3, 4), 1);
        check(6, Eighth, (0, 1), (1, 2), 2);
    }

    #[test]
    fn a_moment_inside_a_triplet_has_no_rest() {
        let time = TimeSignature::default();
        let third = Fraction::new(1, 12);
        assert_eq!(fill(third, Fraction::WHOLE, &time.beats()), None);
    }
}

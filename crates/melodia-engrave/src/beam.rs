//! The height and slope of beams.

use melodia_model::{Engraving, Handle, Length, Offset};

use crate::ink::sp;

/// A stem under a beam.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stem {
    pub(crate) x: Length,
    /// The height of the notehead nearest to the beam.
    pub(crate) note: Length,
    /// The number of beams.
    pub(crate) beams: u8,
}

/// The outer edge of a beam, where the stems end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Slope {
    pub(crate) left: Length,
    pub(crate) right: Length,
    pub(crate) from: Length,
    pub(crate) to: Length,
}

impl Slope {
    /// Moves the beam and its ends as it was done by hand.
    pub(crate) fn follow(&mut self, by_hand: impl Fn(Handle) -> Option<Offset>) {
        let of = |handle| by_hand(handle).unwrap_or_default().y;
        self.left += of(Handle::Whole) + of(Handle::Start);
        self.right += of(Handle::Whole) + of(Handle::End);
    }

    pub(crate) fn at(self, x: Length) -> Length {
        let width = (self.to - self.from).units();
        if width <= 0 {
            return self.left;
        }
        self.left + (self.right - self.left).scale((x - self.from).units(), width)
    }
}

/// Finds the best place for a beam.
///
/// Beams of notes at normal size sit on, hang from or straddle a staff line, so
/// that no slivers of white show between a beam and a line. Within that, stems
/// should have about their usual length, and the slope should follow the music
/// gently.
pub(crate) fn place(stems: &[Stem], up: bool, size: u16, engraving: &Engraving) -> Slope {
    place_on(stems, up, (size, size == 100), engraving)
}

/// Finds the best place for a beam, without a look at staff lines when it is
/// not `on_grid`.
pub(crate) fn place_on(
    stems: &[Stem],
    up: bool,
    (size, on_grid): (u16, bool),
    engraving: &Engraving,
) -> Slope {
    let scale = |length: Length| length.scale(i32::from(size), 100);
    // Work as if stems went up. The middle line is the mirror.
    let mirror = |y: Length| if up { y } else { sp(400) - y };
    let (Some(first), Some(last)) = (stems.first(), stems.last()) else {
        return Slope {
            left: Length::ZERO,
            right: Length::ZERO,
            from: Length::ZERO,
            to: Length::ZERO,
        };
    };
    let notes: Vec<Length> = stems.iter().map(|stem| mirror(stem.note)).collect();
    let rise = ideal_rise(&notes, last.x - first.x, size, engraving);
    let most = stems.iter().map(|stem| stem.beams).max().unwrap_or(1);
    let extra = |beams: u8| {
        let step = engraving.beam + engraving.beam_gap;
        scale(step * i32::from(beams.saturating_sub(2)))
    };
    let usual = scale(engraving.stem_length) + extra(most);
    let shortest = |beams: u8| scale(sp(if beams < 2 { 250 } else { 275 })) + extra(beams);

    let step = sp(25);
    let nearest = notes.iter().copied().min().unwrap_or(Length::ZERO);
    let start = (nearest - usual).units().div_euclid(step.units());
    let mut best: Option<(i64, Slope)> = None;
    let rises = 0..=(rise.abs().units() / step.units());
    for quarter in rises {
        let slant = step * quarter * rise.units().signum();
        for place in -14..=14 {
            let left = step * (start + place);
            let slope = Slope {
                left,
                right: left + slant,
                from: first.x,
                to: last.x,
            };
            let lengths = || {
                let pairs = stems.iter().zip(&notes);
                pairs.map(|(stem, &note)| (note - slope.at(stem.x), stem.beams))
            };
            if lengths().any(|(length, beams)| length < shortest(beams)) {
                continue;
            }
            // Stems of low notes reach the middle line.
            if on_grid && slope.left.max(slope.right) > sp(200) {
                continue;
            }
            let least = lengths().map(|(length, _)| length).min();
            let square = |length: Length| i64::from(length.units() / 16).pow(2);
            let mut cost = 4 * square(least.unwrap_or(usual) - usual);
            cost += 6 * square(rise.abs() - slant.abs());
            if on_grid {
                let floats = |y: Length| {
                    let in_staff = y > sp(-50) && y < sp(400);
                    in_staff && y.units().rem_euclid(sp(100).units()) == step.units()
                };
                cost += [slope.left, slope.right]
                    .into_iter()
                    .filter(|&y| floats(y))
                    .map(|_| square(sp(200)))
                    .sum::<i64>();
            }
            if best.is_none_or(|(least, _)| cost < least) {
                best = Some((cost, slope));
            }
        }
    }
    let level = nearest - usual;
    let slope = best.map_or(
        Slope {
            left: level,
            right: level,
            from: first.x,
            to: last.x,
        },
        |(_, slope)| slope,
    );
    Slope {
        left: mirror(slope.left),
        right: mirror(slope.right),
        ..slope
    }
}

/// How far a beam should fall from left to right, for stems that go up.
fn ideal_rise(notes: &[Length], width: Length, size: u16, engraving: &Engraving) -> Length {
    let [first, inner @ .., last] = notes else {
        return Length::ZERO;
    };
    // A note inside that is nearer to the beam than both ends keeps it level,
    // and so does one that returns to the nearer end: the music goes up and
    // down there, not one way.
    let outer = (*first).min(*last);
    if inner.iter().any(|&note| note < outer) {
        return Length::ZERO;
    }
    let mut from_near: Vec<Length> = inner.to_vec();
    if *last < *first {
        from_near.reverse();
    }
    let mut away = from_near.iter().skip_while(|&&note| note == outer);
    if away.any(|&note| note == outer) {
        return Length::ZERO;
    }
    let distance = *last - *first;
    let steps = distance.abs().units() / (sp(100).units() / 2);
    let quarters = match steps {
        0..=4 => steps,
        5..=7 => 5,
        _ => 6,
    };
    let rise = (sp(25) * quarters)
        .min(engraving.beam_max_rise)
        .scale(i32::from(size), 100)
        .min(width / 4);
    if distance < Length::ZERO { -rise } else { rise }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::y_of;

    fn beam(positions: &[i32], beams: u8, up: bool) -> (Slope, Vec<Stem>) {
        let stems: Vec<Stem> = (0..)
            .zip(positions)
            .map(|(index, &position)| Stem {
                x: sp(300) * index,
                note: y_of(position),
                beams,
            })
            .collect();
        (place(&stems, up, 100, &Engraving::default()), stems)
    }

    #[test]
    fn repeated_notes_have_a_level_beam_on_a_line() {
        for up in [true, false] {
            for position in -6..6 {
                let (slope, _) = beam(&[position; 4], 1, up);
                assert_eq!(slope.left, slope.right);
                let part = slope.left.units().rem_euclid(sp(100).units());
                let floating = if up { sp(25) } else { sp(75) };
                let inside = slope.left > sp(0) && slope.left < sp(400);
                assert!(!inside || part != floating.units(), "{position} {slope:?}");
            }
        }
    }

    #[test]
    fn a_beam_follows_the_music_gently() {
        let (rising, _) = beam(&[-4, -3, -2, -1], 1, true);
        assert!(rising.right < rising.left);
        assert!(rising.left - rising.right <= Engraving::default().beam_max_rise);
        let (falling, _) = beam(&[4, 2, 1, -1], 1, false);
        assert!(falling.right > falling.left);
    }

    #[test]
    fn a_high_note_inside_keeps_the_beam_level() {
        let (slope, _) = beam(&[-4, 2, -2], 1, true);
        assert_eq!(slope.left, slope.right);
    }

    #[test]
    fn stems_are_never_too_short() {
        for positions in [[-8, -7, -6], [0, -5, 3], [-2, -2, -9], [6, 7, 9]] {
            for beams in 1..=4 {
                let (slope, stems) = beam(&positions, beams, true);
                for stem in stems {
                    assert!(stem.note - slope.at(stem.x) >= sp(250));
                }
            }
        }
    }
}

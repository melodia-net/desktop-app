//! The distance between notes, and which measures go on a line.

use melodia_model::{Fraction, Length, Spacing};

use crate::ink::{Rect, sp};

/// A place on a line where something stands: a clef, a beat or a barline.
#[derive(Clone, Debug)]
pub(crate) struct Stop {
    /// The measure it belongs to.
    pub(crate) measure: usize,
    pub(crate) kind: StopKind,
    /// The usual space to the next stop, which stretches with the line.
    pub(crate) spring: Length,
    /// Space to the next stop that does not stretch.
    pub(crate) fixed: Length,
    /// What stands here on each staff, from the place itself.
    pub(crate) boxes: Vec<(usize, Vec<Rect>)>,
}

/// What stands at a stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StopKind {
    Clef,
    Key,
    Time,
    RepeatStart,
    Beat(Fraction),
    Barline,
    /// The right end of the staves.
    End,
}

/// A row of stops with the least distances between them.
pub(crate) struct Row {
    pub(crate) stops: Vec<Stop>,
    /// The least distance of each stop from earlier ones.
    rods: Vec<Vec<(usize, Length)>>,
}

impl Row {
    pub(crate) fn new(stops: Vec<Stop>, spacing: &Spacing) -> Self {
        let mut rods = vec![Vec::new(); stops.len()];
        let staves = stops
            .iter()
            .flat_map(|stop| stop.boxes.iter().map(|(staff, _)| staff + 1))
            .max()
            .unwrap_or(0);
        for staff in 0..staves {
            let mut before: Vec<(usize, &[Rect])> = Vec::new();
            for (index, stop) in stops.iter().enumerate() {
                let own = stop.boxes.iter().find(|(other, _)| *other == staff);
                let Some((_, boxes)) = own else {
                    continue;
                };
                // A high accidental can reach over one short note, not more.
                for &(earlier, other) in before.iter().rev().take(3) {
                    let least = clear_distance(other, boxes, spacing.note_gap);
                    if let Some(least) = least {
                        rods[index].push((earlier, least));
                    }
                }
                before.push((index, boxes));
            }
        }
        Self { stops, rods }
    }

    /// Where every stop goes when springs are stretched by `force` thousandths.
    fn places_at(&self, force: i32) -> Vec<Length> {
        let mut places: Vec<Length> = Vec::with_capacity(self.stops.len());
        for index in 0..self.stops.len() {
            let mut x = Length::ZERO;
            if let Some(before) = index.checked_sub(1) {
                let stop = &self.stops[before];
                x = places[before] + stop.fixed + stop.spring.scale(force, 1000);
            }
            for &(earlier, least) in &self.rods[index] {
                x = x.max(places[earlier] + least);
            }
            places.push(x);
        }
        places
    }

    fn width_at(&self, force: i32) -> Length {
        self.places_at(force).last().copied().unwrap_or_default()
    }

    pub(crate) fn natural_width(&self) -> Length {
        self.width_at(1000)
    }

    pub(crate) fn least_width(&self) -> Length {
        self.width_at(TIGHTEST)
    }

    /// Where every stop goes when the last one should be at `width`.
    pub(crate) fn places(&self, width: Length) -> Vec<Length> {
        let (mut low, mut high) = (0, 1000);
        while self.width_at(high) < width && high < 1_000_000 {
            low = high;
            high *= 2;
        }
        while high - low > 1 {
            let middle = i32::midpoint(low, high);
            if self.width_at(middle) < width {
                low = middle;
            } else {
                high = middle;
            }
        }
        let mut places = self.places_at(low);
        // What is left is less than anyone can see, but the edge must be exact.
        if let Some(last) = places.last_mut() {
            *last = (*last).max(width);
        }
        squeeze(&mut places, width);
        places
    }
}

/// A measure whose width was set, or that stands beside one.
pub(crate) struct Stretch {
    /// Its width at full size, without the signs at its start.
    pub(crate) width: Length,
    /// The room of the clef, the key and the time at its start.
    pub(crate) signs: Length,
    pub(crate) least: Length,
    /// Its stops in the system, with the barline before it.
    pub(crate) stops: std::ops::Range<usize>,
    pub(crate) row: Row,
}

/// The measures of a system that are stretched in proportion to their widths,
/// as in Finale. The signs at their start keep their size.
pub(crate) struct Stretches {
    pub(crate) all: Vec<Stretch>,
    /// From the last barline to the end.
    pub(crate) rest: Row,
}

impl Stretches {
    pub(crate) fn natural_width(&self) -> Length {
        let widths = self.all.iter().map(|own| own.width + own.signs);
        widths.sum::<Length>() + self.rest.natural_width()
    }

    /// How wide each measure gets so that all of them fill the line. One whose
    /// notes would touch gets what it needs, and the others share the rest.
    fn widths(&self, width: Length) -> Vec<Length> {
        let mut widths = vec![None; self.all.len()];
        loop {
            let both = || self.all.iter().zip(&widths);
            let taken = both().map(|(own, fixed)| fixed.unwrap_or(own.signs));
            let left = width - self.rest.natural_width() - taken.sum::<Length>();
            let free = both().filter(|(_, fixed)| fixed.is_none());
            let whole: i64 = free.map(|(own, _)| i64::from(own.width.units())).sum();
            let share = |own: &Stretch| {
                let part = i64::from(left.max(Length::ZERO).units()) * i64::from(own.width.units())
                    / whole.max(1);
                own.signs + Length::from_units(i32::try_from(part).unwrap_or(i32::MAX))
            };
            let mut is_done = true;
            let next: Vec<_> = both()
                .map(|(own, fixed)| {
                    let is_short = fixed.is_none() && share(own) < own.least;
                    is_done &= !is_short;
                    if is_short { Some(own.least) } else { *fixed }
                })
                .collect();
            if is_done {
                let widths = both().map(|(own, fixed)| fixed.unwrap_or_else(|| share(own)));
                return widths.collect();
            }
            widths = next;
        }
    }

    /// Where every stop goes when the last one should be at `width`.
    pub(crate) fn places(&self, width: Length) -> Vec<Length> {
        let mut places = Vec::new();
        let mut left = Length::ZERO;
        for (own, width) in self.all.iter().zip(self.widths(width)) {
            places.truncate(own.stops.start);
            places.extend(own.row.places(width).into_iter().map(|x| left + x));
            left += width;
        }
        places.pop();
        // The last barline ends exactly at the edge, whatever was rounded.
        let rest = self.rest.places(self.rest.natural_width());
        let last = rest.last().copied().unwrap_or_default();
        let left = left.max(width - last);
        places.extend(rest.into_iter().map(|x| left + x));
        squeeze(&mut places, width);
        places
    }
}

/// Lets things touch when someone wants more on a line than fits. Better that
/// than to run off the page.
fn squeeze(places: &mut [Length], width: Length) {
    let last = places.last().copied().unwrap_or_default();
    if last > width && width > Length::ZERO {
        for place in places {
            *place = place.scale(width.units(), last.units());
        }
    }
}

/// How far springs may be pressed together, in thousandths.
const TIGHTEST: i32 = 600;

/// The distance at which two groups of boxes no longer touch.
fn clear_distance(left: &[Rect], right: &[Rect], gap: Length) -> Option<Length> {
    let near = sp(10);
    left.iter()
        .flat_map(|a| right.iter().map(move |b| (a, b)))
        .filter(|(a, b)| a.top < b.bottom + near && b.top < a.bottom + near)
        .map(|(a, b)| a.right - b.left + gap)
        .max()
}

/// The usual space after a note, by how long it is.
///
/// A note that is twice as long gets `ratio` percent of the space. Between
/// powers of two the space grows evenly.
pub(crate) fn space_for(length: Fraction, spacing: &Spacing) -> Length {
    if length <= Fraction::ZERO {
        return Length::ZERO;
    }
    let ratio = i32::from(spacing.ratio);
    let mut space = spacing.quarter;
    let mut reference = Fraction::QUARTER;
    let two = Fraction::from(2);
    while length >= reference * two {
        space = space.scale(ratio, 100);
        reference = reference * two;
    }
    while length < reference {
        space = space.scale(100, ratio);
        reference = reference / two;
    }
    let part = length / reference - Fraction::WHOLE;
    let thousandths = (part * 1000).floor();
    let growth = i32::try_from(thousandths).unwrap_or(0) * (ratio - 100) / 100;
    space + space.scale(growth, 1000)
}

/// Shares the space from each of `ends` to the next in proportion to time, among
/// the stops of a measure that ends at `end`.
pub(crate) fn space_by_time(stops: &mut [Stop], ends: &[Fraction], end: Fraction) {
    let time = |stop: &Stop| match stop.kind {
        StopKind::Beat(at) => at,
        _ => end,
    };
    let mut first = 0;
    for &until in ends {
        let count = stops[first..].partition_point(|stop| time(stop) < until);
        let next = stops.get(first + count).map_or(end, time);
        // A note that sounds over the end of a beat takes the next one along.
        if count == 0 || next > until.min(end) {
            continue;
        }
        let group = &mut stops[first..first + count];
        let whole: Length = group.iter().map(|stop| stop.spring).sum();
        let start = time(&group[0]);
        for index in 0..count {
            let after = group.get(index + 1).map_or(next, time);
            let share = (after - time(&group[index])) / (next - start) * 10_000;
            let share = i32::try_from(share.floor()).unwrap_or(0);
            group[index].spring = whole.scale(share, 10_000);
        }
        first += count;
    }
}

/// What a measure needs on a line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Need {
    pub(crate) natural: Length,
    pub(crate) least: Length,
    /// A new line must start at this measure.
    pub(crate) breaks: bool,
    /// No new line may start at this measure.
    pub(crate) keep: bool,
}

/// Divides measures over lines, so that all lines are about as tight.
///
/// `width` is the room that a line starting at a measure has for its measures.
pub(crate) fn break_lines(
    needs: &[Need],
    width: impl Fn(usize) -> Length,
) -> Vec<std::ops::Range<usize>> {
    let count = needs.len();
    // The least cost of everything from a measure on, and where its line ends.
    let mut best: Vec<(i64, usize)> = vec![(0, count); count + 1];
    for start in (0..count).rev() {
        let room = width(start);
        let mut choice = (i64::MAX, start + 1);
        let (mut natural, mut least) = (Length::ZERO, Length::ZERO);
        for end in start + 1..=count {
            natural += needs[end - 1].natural;
            least += needs[end - 1].least;
            let is_kept = needs[end - 1].keep && !needs[end - 1].breaks;
            if end > start + 1 && least > room && !is_kept {
                break;
            }
            if end < count && needs[end].keep && !needs[end].breaks {
                continue;
            }
            let is_last = end == count;
            let cost = line_cost(natural, room, is_last).saturating_add(best[end].0);
            if cost < choice.0 {
                choice = (cost, end);
            }
            if !is_last && needs[end].breaks {
                break;
            }
        }
        best[start] = choice;
    }
    let mut lines = Vec::new();
    let mut start = 0;
    while start < count {
        let end = best[start].1.max(start + 1);
        lines.push(start..end);
        start = end;
    }
    lines
}

/// How bad it looks to put this much music on a line.
fn line_cost(natural: Length, room: Length, is_last: bool) -> i64 {
    let (natural, room) = (
        i64::from(natural.units().max(1)),
        i64::from(room.units().max(1)),
    );
    if natural <= room {
        let loose = (room - natural) * 1000 / natural;
        // A short last line is fine, but one lonely measure is not pretty.
        if is_last {
            return loose * loose / 8;
        }
        loose * loose
    } else {
        let tight = (natural - room) * 1000 / room;
        3 * tight * tight
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longer_notes_get_more_space_but_not_twice_as_much() {
        let spacing = Spacing::default();
        let space = |top, bottom| space_for(Fraction::new(top, bottom), &spacing);
        assert_eq!(space(1, 4), spacing.quarter);
        assert_eq!(space(1, 2), spacing.quarter.scale(3, 2));
        assert_eq!(space(1, 8), spacing.quarter.scale(2, 3));
        assert_eq!(space(3, 8), spacing.quarter.scale(5, 4));
        assert!(space(1, 12) > space(1, 16) && space(1, 12) < space(1, 8));
    }

    #[test]
    fn a_line_is_stretched_to_its_width() {
        let spacing = Spacing::default();
        let head = Rect::new(sp(0), sp(0), sp(118), sp(100));
        let stop = |length| Stop {
            measure: 0,
            kind: StopKind::Beat(Fraction::ZERO),
            spring: space_for(length, &spacing),
            fixed: Length::ZERO,
            boxes: vec![(0, vec![head])],
        };
        let stops = [1, 2, 1, 1].map(|eighths| stop(Fraction::new(eighths, 8)));
        let row = Row::new(stops.to_vec(), &spacing);
        for width in [sp(700), sp(1500), sp(4000)] {
            let places = row.places(width);
            assert_eq!(places[3], width);
            assert!(
                places
                    .windows(2)
                    .all(|pair| pair[1] - pair[0] >= head.right)
            );
        }
    }

    #[test]
    fn measures_that_were_put_on_a_line_stay_there() {
        let need = |keep| Need {
            natural: sp(1000),
            least: sp(700),
            breaks: false,
            keep,
        };
        let mut needs = [need(true); 8];
        needs[0].keep = false;
        let lines = break_lines(&needs, |_| sp(4100));
        assert_eq!((lines.len(), &lines[0]), (1, &(0..8)));
        needs[4].keep = false;
        assert_eq!(break_lines(&needs, |_| sp(4100)), [0..4, 4..8]);
    }

    #[test]
    fn lines_are_filled_evenly() {
        let need = Need {
            natural: sp(1000),
            least: sp(700),
            breaks: false,
            keep: false,
        };
        let lines = break_lines(&[need; 16], |_| sp(4100));
        assert_eq!(lines, [0..4, 4..8, 8..12, 12..16]);

        let mut needs = [need; 8];
        needs[3].breaks = true;
        let lines = break_lines(&needs, |_| sp(4100));
        assert_eq!(lines[0], 0..3);
    }
}

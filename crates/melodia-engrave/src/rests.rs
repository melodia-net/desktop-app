//! Long rests: many empty measures shown as one.

use std::collections::HashSet;

use melodia_model::{Barline, Fraction, Length, SystemStart};
use melodia_text::smufl;

use crate::ink::{Ink, Rect, sp, symbol_advance, y_of};
use crate::system::Score;
use crate::{PathStep, Point};

/// What a measure has to do with long rests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Joined {
    /// Nothing.
    #[default]
    No,
    /// The first of this many measures.
    First(usize),
    /// Another one.
    Within,
}

/// The space that a long rest takes at the least.
pub(crate) const WIDTH: Length = sp(700);

/// Finds the measures that the layout shows as long rests.
pub(crate) fn find(score: &Score<'_>) -> Vec<Joined> {
    let context = &score.context;
    let count = context.piece.measures.len();
    let mut joined = vec![Joined::No; count];
    let Some(least) = context.layout.join_rests else {
        return joined;
    };
    let least = usize::from(least.max(2));
    let measures = &context.piece.measures;
    let mut starts: HashSet<usize> = HashSet::new();
    for (index, measure) in measures.iter().enumerate() {
        if let Some(ending) = &measure.ending {
            starts.extend([index, index + usize::from(ending.measures)]);
        }
    }
    if let Some(chosen) = context.layout.pieces.get(&context.piece.id) {
        let set = chosen.systems.iter();
        let set = set.filter(|(_, own)| own.start != SystemStart::Auto);
        starts.extend(set.filter_map(|(&id, _)| context.measure_index(id)));
    }
    let mut busy = vec![false; count];
    for placed in &context.lines {
        let from = context.starts.partition_point(|&at| at <= placed.start);
        let to = context.starts.partition_point(|&at| at <= placed.end);
        let to = to.min(count);
        busy[from.saturating_sub(1).min(to)..to].fill(true);
    }
    let is_empty = |index: usize| {
        let measure = &measures[index];
        let staves = &score.bar(index).staves;
        !busy[index]
            && measure.navigation.is_empty()
            && staves.iter().all(|staff| {
                staff.whole_rest && staff.clefs.iter().all(|clef| clef.at == Fraction::ZERO)
            })
            && measure.chords.is_empty()
    };
    // Whether a measure can only be the first of a long rest.
    let stands_first = |index: usize| {
        let (measure, before) = (&measures[index], &measures[index - 1]);
        let bar = score.bar(index);
        starts.contains(&index)
            || bar.time.is_some()
            || bar.new_key
            || bar.staves.iter().any(|staff| !staff.clefs.is_empty())
            || measure.repeat_start
            || before.repeat_end.is_some()
            || before.barline != Barline::Normal
            || measure.expressions.iter().any(|mark| score.shows(mark.id))
            || measure.texts.iter().any(|text| score.shows(text.id))
    };
    let mut first = 0;
    while first < count {
        let mut end = first;
        while end < count && is_empty(end) && (end == first || !stands_first(end)) {
            end += 1;
        }
        if end - first >= least {
            joined[first] = Joined::First(end - first);
            joined[first + 1..end].fill(Joined::Within);
        }
        first = end.max(first + 1);
    }
    joined
}

/// Draws a long rest between two places on a staff. Returns what it takes.
pub(crate) fn draw(ink: &mut Ink, count: usize, (left, right): (Length, Length)) -> Vec<Rect> {
    let mut bar = |left: Length, right: Length, half: Length| {
        let point = |x, y| Point { x, y };
        let middle = y_of(0);
        ink.fill(
            None,
            vec![
                PathStep::Move(point(left, middle - half)),
                PathStep::Line(point(right, middle - half)),
                PathStep::Line(point(right, middle + half)),
                PathStep::Line(point(left, middle + half)),
            ],
        );
    };
    let thin = sp(18);
    bar(left, left + thin, sp(100));
    bar(left, right, sp(38));
    bar(right - thin, right, sp(100));

    let digits = count.to_string();
    let digits = digits.chars().filter_map(|digit| digit.to_digit(10));
    let symbols: Vec<char> = digits
        .map(|digit| smufl::nth(smufl::TIME_0, digit))
        .collect();
    let widths = symbols.iter().map(|&symbol| symbol_advance(symbol, 100));
    let mut x = (left + right - widths.sum::<Length>()) / 2;
    let mut areas = Vec::new();
    for symbol in symbols {
        // The digits reach one space up and down from their middle.
        let at = Point { x, y: sp(-160) };
        areas.push(ink.symbol(None, symbol, at, 100));
        x += symbol_advance(symbol, 100);
    }
    areas
}

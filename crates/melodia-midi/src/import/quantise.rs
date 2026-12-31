//! Moves what was played to where it can be written.

use std::collections::BTreeMap;

use melodia_model::NoteValue;

use super::MidiOptions;
use super::bars::Bars;
use super::source::Note;

/// The places for notes in one quarter note.
#[derive(Clone, Copy, Debug)]
struct Grid {
    start: i64,
    /// The distance from one place to the next.
    step: i64,
}

impl Grid {
    fn nearest(self, moment: i64) -> i64 {
        // What comes just before the start belongs to it.
        let since = (moment - self.start).max(0);
        self.start + (since + self.step / 2).div_euclid(self.step) * self.step
    }
}

/// Finds out where the triplets are.
struct Grids<'a> {
    bars: &'a Bars,
    /// The step where there are no triplets, and where there are.
    straight: i64,
    triplet: i64,
    /// Where each quarter note with triplets starts.
    triplets: BTreeMap<i64, ()>,
}

impl<'a> Grids<'a> {
    fn new(notes: &[Note], bars: &'a Bars, options: MidiOptions) -> Self {
        let quarter = bars.quarter;
        let parts = match options.smallest {
            NoteValue::Quarter => 1,
            NoteValue::Eighth => 2,
            NoteValue::N32nd => 8,
            _ => 4,
        };
        let mut grids = Self {
            bars,
            straight: quarter / parts,
            triplet: quarter / 3 / (parts / 2).max(1),
            triplets: BTreeMap::new(),
        };
        if !options.triplets || parts == 1 {
            return grids;
        }
        let mut starts: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for note in notes {
            let (start, length) = grids.quarter_at(note.start);
            let bar = &bars.all[bars.find(start)];
            let is_compound = bar.time.beats().iter().any(|beat| beat.numerator() != 1);
            if length == quarter && !is_compound {
                let starts = starts.entry(start).or_default();
                if starts.last() != Some(&note.start) {
                    starts.push(note.start);
                }
            }
        }
        for (start, moments) in starts {
            let off = |step: i64| -> i64 {
                let grid = Grid { start, step };
                let off = moments.iter().map(|at| (grid.nearest(*at) - at).abs());
                off.sum()
            };
            // Triplets are rarer, so they have to fit clearly better.
            let count = i64::try_from(moments.len()).unwrap_or(i64::MAX / quarter);
            if off(grids.triplet) + count * quarter / 32 < off(grids.straight) {
                grids.triplets.insert(start, ());
            }
        }
        grids
    }

    /// The start and length of the quarter note that a moment is in. What comes
    /// just before the next one belongs to that.
    fn quarter_at(&self, moment: i64) -> (i64, i64) {
        let moment = moment + self.straight / 2;
        let bar = &self.bars.all[self.bars.find(moment)];
        let quarter = self.bars.quarter;
        let start = bar.start + (moment - bar.start).div_euclid(quarter) * quarter;
        let left = bar.start + bar.length - start;
        (start, if left > 0 { left.min(quarter) } else { quarter })
    }

    fn at(&self, moment: i64) -> Grid {
        let (start, _) = self.quarter_at(moment);
        let step = if self.triplets.contains_key(&start) {
            self.triplet
        } else {
            self.straight
        };
        Grid { start, step }
    }
}

/// Notes at places where they can be written, in order.
pub(super) fn quantise(
    played: &[Note],
    bars: &Bars,
    options: MidiOptions,
    is_drums: bool,
) -> Vec<Note> {
    let quarter = bars.quarter;
    let grids = Grids::new(played, bars, options);
    // Each note with the moment when its key really came up.
    let place = |note: &Note| {
        let start = grids.at(note.start).nearest(note.start).max(0);
        let step = grids.at(start).step;
        let end = grids.at(note.end).nearest(note.end).max(start + step);
        let key = note.key;
        (Note { start, end, key }, note.end)
    };
    let mut notes: Vec<(Note, i64)> = played.iter().map(place).collect();
    notes.sort_by_key(|(note, _)| (note.start, note.key, std::cmp::Reverse(note.end)));
    notes.dedup_by_key(|(note, _)| (note.start, note.key));
    let mut starts: Vec<i64> = notes.iter().map(|(note, _)| note.start).collect();
    starts.dedup();
    let next_start = |note: &Note| {
        let next = starts.partition_point(|start| *start <= note.start);
        starts.get(next).copied()
    };
    if is_drums {
        for (note, _) in &mut notes {
            // A drum has no length, so its note goes up to the next beat.
            let (beat, length) = grids.quarter_at(note.start);
            let end = beat + length;
            note.end = next_start(note).map_or(end, |next| next.min(end));
        }
    } else if !is_exact(played, &grids) {
        for (note, up) in &mut notes {
            note.end = meant_end(note, *up, next_start(note), &grids);
        }
        for chord in notes.chunk_by_mut(|(a, _), (b, _)| a.start == b.start) {
            join_ends(chord, &starts, quarter);
        }
    }
    notes.into_iter().map(|(note, _)| note).collect()
}

/// Whether a program wrote the notes down as they are, so that there is nothing
/// to guess. Nobody plays like that.
fn is_exact(played: &[Note], grids: &Grids) -> bool {
    let near = grids.bars.quarter / 96;
    let is_near = |moment: i64| (grids.at(moment).nearest(moment) - moment).abs() <= near;
    let exact = played.iter();
    let exact = exact.filter(|note| is_near(note.start) && is_near(note.end));
    exact.count() * 20 >= played.len() * 19
}

/// Where a note ends on paper. `up` is when its key came up, which is rarely the
/// moment when the next one goes down.
fn meant_end(note: &Note, up: i64, next: Option<i64>, grids: &Grids) -> i64 {
    let quarter = grids.bars.quarter;
    let length = up - note.start;
    if let Some(next) = next {
        let gap = next - up;
        // A long gap is a rest, and a long overlap is another voice.
        let is_short_gap = (0..quarter / 2).contains(&gap) && length * 5 > (next - note.start) * 3;
        let is_overlap = (-quarter / 8..0).contains(&gap) && length > -gap * 2;
        if is_short_gap || is_overlap {
            return next;
        }
    }
    // Before a rest, most notes are let go a little early.
    let (beat, size) = grids.quarter_at(note.end);
    let missing = beat + size - up;
    let is_early = missing * 3 <= length && missing * 8 <= quarter * 3;
    if note.end > beat && is_early && next.is_none_or(|next| beat + size <= next) {
        return beat + size;
    }
    note.end
}

/// The fingers never leave a chord quite together. Notes that end at nearly the
/// same moment get the same end.
fn join_ends(chord: &mut [(Note, i64)], starts: &[i64], quarter: i64) {
    let mut order: Vec<usize> = (0..chord.len()).collect();
    order.sort_by_key(|index| chord[*index].1);
    let is_near = |a: &usize, b: &usize| chord[*b].1 - chord[*a].1 < quarter / 8;
    let groups: Vec<Vec<usize>> = order.chunk_by(is_near).map(<[usize]>::to_vec).collect();
    for group in groups {
        let ends = group.iter().map(|index| chord[*index].0.end);
        let (first, last) = (ends.clone().min(), ends.max());
        // The end is where another note starts, if there is one.
        let end = first.filter(|first| starts.binary_search(first).is_ok());
        if let Some(end) = end.or(last) {
            for index in group {
                chord[index].0.end = end;
            }
        }
    }
}

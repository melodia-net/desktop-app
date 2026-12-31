//! Regions of a score, and how they grow with the mouse and the keyboard.

use std::collections::BTreeSet;

use melodia_model::{Document, Entry, EntryId, Fraction, MeasureId, NoteId, Piece, StaffId, timed};

use crate::Refusal;
use crate::find;
use crate::nodes::Group;

/// A moment on a staff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Corner {
    /// The staff.
    pub staff: StaffId,
    /// The measure.
    pub measure: MeasureId,
    /// Time since the start of the measure.
    pub at: Fraction,
}

/// Some staves for some time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// The staves, from the top.
    pub staves: Vec<StaffId>,
    /// The measure and the time in it where the region starts.
    pub from: (MeasureId, Fraction),
    /// Where it ends. What starts at that moment is not in it.
    pub to: (MeasureId, Fraction),
}

/// A region with its place in the document.
#[derive(Clone, Debug)]
pub(crate) struct Span {
    pub(crate) piece: usize,
    pub(crate) staves: Vec<StaffId>,
    pub(crate) from: (usize, Fraction),
    pub(crate) to: (usize, Fraction),
}

impl Span {
    /// The measures in it, each with the time in it that is covered.
    pub(crate) fn measures(
        &self,
        document: &Document,
    ) -> impl Iterator<Item = (usize, Fraction, Fraction)> {
        let piece = &document.pieces[self.piece];
        let (from, to) = (self.from, self.to);
        (from.0..=to.0).map(move |index| {
            let start = if index == from.0 {
                from.1
            } else {
                Fraction::ZERO
            };
            let end = if index == to.0 {
                to.1
            } else {
                piece.measure_length(index)
            };
            (index, start, end)
        })
    }

    pub(crate) fn is_whole_measures(&self, document: &Document) -> bool {
        let length = document.pieces[self.piece].measure_length(self.to.0);
        self.from.1 == Fraction::ZERO && self.to.1 >= length
    }

    pub(crate) fn has_all_staves(&self, document: &Document) -> bool {
        self.staves.len() == document.pieces[self.piece].staves.len()
    }
}

impl Region {
    pub(crate) fn find(&self, document: &Document) -> Result<Span, Refusal> {
        let (piece, first) = find::measure(document, self.from.0)?;
        let (other, last) = find::measure(document, self.to.0)?;
        let content = &document.pieces[piece];
        let is_there = |staff: &StaffId| content.staff(*staff).is_some();
        let staves: Vec<_> = self.staves.iter().copied().filter(is_there).collect();
        if piece != other || staves.is_empty() || (first, self.from.1) > (last, self.to.1) {
            return Err(Refusal::Gone);
        }
        Ok(Span {
            piece,
            staves,
            from: (first, self.from.1),
            to: (last, self.to.1),
        })
    }

    /// Whether it is made of whole measures.
    #[must_use]
    pub fn is_whole_measures(&self, document: &Document) -> bool {
        self.find(document)
            .is_ok_and(|span| span.is_whole_measures(document))
    }

    /// Whether it is made of whole measures in all staves, so that they can go
    /// away or come in between.
    #[must_use]
    pub fn is_full_stack(&self, document: &Document) -> bool {
        self.find(document)
            .is_ok_and(|span| span.is_whole_measures(document) && span.has_all_staves(document))
    }

    /// The part of a measure that is in it.
    #[must_use]
    pub fn part_of(&self, document: &Document, measure: MeasureId) -> Option<(Fraction, Fraction)> {
        let span = self.find(document).ok()?;
        let index = document.pieces[span.piece].measure_index(measure)?;
        span.measures(document)
            .find(|(own, ..)| *own == index)
            .map(|(_, from, to)| (from, to))
    }

    /// The measures that it touches.
    #[must_use]
    pub fn measures(&self, document: &Document) -> Vec<MeasureId> {
        self.find(document).map_or(Vec::new(), |span| {
            let measures = &document.pieces[span.piece].measures;
            let own = &measures[span.from.0..=span.to.0];
            own.iter().map(|measure| measure.id).collect()
        })
    }

    /// All notes, chords and rests that start in it.
    #[must_use]
    pub fn entries(&self, document: &Document) -> Vec<EntryId> {
        self.collect(document, |entry| [entry.id])
    }

    /// All notes that start in it.
    #[must_use]
    pub fn notes(&self, document: &Document) -> Vec<NoteId> {
        self.collect(document, |entry| entry.notes.iter().map(|note| note.id))
    }

    fn collect<'a, T, I: IntoIterator<Item = T>>(
        &self,
        document: &'a Document,
        get: impl Fn(&'a Entry) -> I,
    ) -> Vec<T> {
        let Ok(span) = self.find(document) else {
            return Vec::new();
        };
        let mut all = Vec::new();
        for (index, from, to) in span.measures(document) {
            let measure = &document.pieces[span.piece].measures[index];
            for staff in &span.staves {
                let layers = measure.music.get(staff).map(|music| &music.layers);
                let passages = layers.into_iter().flatten().flat_map(|own| own.passages());
                let entries = passages.flat_map(|(start, entries)| timed(start, entries));
                let inside = entries.filter(|entry| from <= entry.at && entry.at < to);
                all.extend(inside.flat_map(|own| get(own.entry)));
            }
        }
        all
    }

    /// Where it starts, on its upper staff.
    #[must_use]
    pub fn start(&self) -> Option<Corner> {
        Some(Corner {
            staff: *self.staves.first()?,
            measure: self.from.0,
            at: self.from.1,
        })
    }
}

/// A piece of one measure on one staff: an entry, a tuplet, the empty rest of
/// the measure, or all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    /// The staff.
    pub staff: StaffId,
    /// The measure.
    pub measure: MeasureId,
    /// When it starts in the measure.
    pub from: Fraction,
    /// When it ends.
    pub to: Fraction,
}

impl Stretch {
    /// A whole measure.
    #[must_use]
    pub fn measure(document: &Document, staff: StaffId, measure: MeasureId) -> Option<Self> {
        let (piece, index) = find::measure(document, measure).ok()?;
        document.pieces[piece].staff(staff)?;
        Some(Self {
            staff,
            measure,
            from: Fraction::ZERO,
            to: document.pieces[piece].measure_length(index),
        })
    }

    /// What is at a moment. A tuplet stays whole.
    #[must_use]
    pub fn at(document: &Document, corner: Corner) -> Option<Self> {
        let whole = Self::measure(document, corner.staff, corner.measure)?;
        let (piece, index) = find::measure(document, corner.measure).ok()?;
        let bounds = bounds(&document.pieces[piece], index, corner.staff);
        let next = bounds.partition_point(|bound| *bound <= corner.at);
        let next = next.clamp(1, bounds.len() - 1);
        Some(Self {
            from: bounds[next - 1],
            to: bounds[next],
            ..whole
        })
    }
}

/// The moments in a measure where a region can start or end: at the start of
/// entries of any layer, but not in a tuplet.
fn bounds(piece: &Piece, index: usize, staff: StaffId) -> Vec<Fraction> {
    let length = piece.measure_length(index);
    let mut bounds = BTreeSet::from([Fraction::ZERO]);
    let mut tuplets = Vec::new();
    let layers = piece.measures[index].music.get(&staff);
    for layer in layers.iter().flat_map(|music| &music.layers) {
        for (start, entries) in layer.passages() {
            let group = Group::read(entries.to_vec());
            if group.is_rest() && start == Fraction::ZERO {
                continue;
            }
            for (at, node) in group.starts() {
                let at = start + at;
                bounds.insert(at);
                if matches!(node, crate::nodes::Node::Tuplet(..)) {
                    tuplets.push((at, at + node.length()));
                }
            }
            bounds.insert(start + group.length());
        }
    }
    bounds.retain(|at| *at < length && !tuplets.iter().any(|(from, to)| from < at && at < to));
    bounds.insert(length.max(Fraction::new(1, 1024)));
    bounds.into_iter().collect()
}

/// A way to move the end of a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extend {
    /// By a note, to the left.
    Left,
    /// By a note, to the right.
    Right,
    /// By a measure, to the left.
    MeasureLeft,
    /// By a measure, to the right.
    MeasureRight,
    /// To the first measure.
    Start,
    /// To the last measure.
    End,
    /// To the staff above.
    Up,
    /// To the staff below.
    Down,
    /// To the upper staff of the score.
    Top,
    /// To the lowest staff of the score.
    Bottom,
}

/// A selected region, with the place where someone began to select it and the
/// place where the selection is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// Stays while the selection grows.
    pub anchor: Stretch,
    /// Moves while it grows.
    pub focus: Stretch,
}

impl Selection {
    /// Selects one stretch.
    #[must_use]
    pub const fn new(stretch: Stretch) -> Self {
        Self {
            anchor: stretch,
            focus: stretch,
        }
    }

    /// Selects a region. It grows from its end.
    #[must_use]
    pub fn of(region: &Region) -> Option<Self> {
        let stretch = |staff: Option<&StaffId>, (measure, at)| {
            Some(Stretch {
                staff: *staff?,
                measure,
                from: at,
                to: at,
            })
        };
        Some(Self {
            anchor: stretch(region.staves.first(), region.from)?,
            focus: stretch(region.staves.last(), region.to)?,
        })
    }

    /// Selects all of a piece.
    #[must_use]
    pub fn all(piece: &Piece) -> Option<Self> {
        let whole = |staff: Option<&melodia_model::Staff>, index: usize| {
            Some(Stretch {
                staff: staff?.id,
                measure: piece.measures.get(index)?.id,
                from: Fraction::ZERO,
                to: piece.measure_length(index),
            })
        };
        Some(Self {
            anchor: whole(piece.staves.first(), 0)?,
            focus: whole(piece.staves.last(), piece.measures.len().checked_sub(1)?)?,
        })
    }

    /// Everything between the anchor and the focus, with both of them. Nothing
    /// if one of them is no longer in the score.
    #[must_use]
    pub fn region(&self, document: &Document) -> Option<Region> {
        let (piece, one) = find::measure(document, self.anchor.measure).ok()?;
        let (other_piece, other) = find::measure(document, self.focus.measure).ok()?;
        if piece != other_piece {
            return None;
        }
        let piece = &document.pieces[piece];
        let row = |staff| piece.staves.iter().position(|own| own.id == staff);
        let (upper, lower) = (row(self.anchor.staff)?, row(self.focus.staff)?);
        let staves = &piece.staves[upper.min(lower)..=upper.max(lower)];
        let from = (one, self.anchor.from).min((other, self.focus.from));
        let to = (one, self.anchor.to).max((other, self.focus.to));
        let id = |(index, at): (usize, Fraction)| (piece.measures[index].id, at);
        Some(Region {
            staves: staves.iter().map(|staff| staff.id).collect(),
            from: id(from),
            to: id(to),
        })
    }

    /// Selects whole measures.
    #[must_use]
    pub fn whole_measures(&self, document: &Document) -> Option<Self> {
        let whole = |own: Stretch| Stretch::measure(document, own.staff, own.measure);
        Some(Self {
            anchor: whole(self.anchor)?,
            focus: whole(self.focus)?,
        })
    }

    /// Selects the same time in all staves.
    #[must_use]
    pub fn all_staves(&self, document: &Document) -> Option<Self> {
        let (piece, _) = find::measure(document, self.anchor.measure).ok()?;
        let staves = &document.pieces[piece].staves;
        let mut all = *self;
        all.anchor.staff = staves.first()?.id;
        all.focus.staff = staves.last()?.id;
        Some(all)
    }

    /// Moves the end of the selection. Nothing if there is nowhere to go.
    #[must_use]
    pub fn extended(&self, document: &Document, how: Extend) -> Option<Self> {
        let focus = self.focus;
        let (piece, index) = find::measure(document, focus.measure).ok()?;
        let piece = &document.pieces[piece];
        let row = piece.staves.iter().position(|own| own.id == focus.staff)?;
        let last_measure = piece.measures.len() - 1;
        let is_partial = |all: &Self| {
            let region = all.region(document);
            !region.is_some_and(|region| region.is_whole_measures(document))
        };
        let measure = |index: usize| {
            let id = piece.measures.get(index)?.id;
            Stretch::measure(document, focus.staff, id)
        };
        let at = |index: usize, at: Fraction| {
            let corner = Corner {
                staff: focus.staff,
                measure: piece.measures.get(index)?.id,
                at,
            };
            Stretch::at(document, corner)
        };
        let staff = |row: usize| {
            Some(Stretch {
                staff: piece.staves.get(row)?.id,
                ..focus
            })
        };
        let focus = match how {
            Extend::Left => {
                let bounds = bounds(piece, index, focus.staff);
                match bounds.iter().rev().find(|bound| **bound < focus.from) {
                    Some(before) => at(index, *before)?,
                    None => {
                        let before = index.checked_sub(1)?;
                        let last = self::bounds(piece, before, focus.staff);
                        at(before, last[last.len() - 2])?
                    }
                }
            }
            Extend::Right if focus.to < piece.measure_length(index) => at(index, focus.to)?,
            Extend::Right => at(index + 1, Fraction::ZERO)?,
            Extend::MeasureLeft => measure(index.checked_sub(1)?)?,
            Extend::MeasureRight => measure(index + 1)?,
            Extend::Start => measure(0)?,
            Extend::End => measure(last_measure)?,
            Extend::Up => staff(row.checked_sub(1)?)?,
            Extend::Down => staff(row + 1)?,
            Extend::Top => staff(0)?,
            Extend::Bottom => staff(piece.staves.len() - 1)?,
        };
        let new = Self { focus, ..*self };
        let by_measure = matches!(
            how,
            Extend::MeasureLeft | Extend::MeasureRight | Extend::Start | Extend::End
        );
        if by_measure && is_partial(&new) {
            return new.whole_measures(document);
        }
        Some(new)
    }
}

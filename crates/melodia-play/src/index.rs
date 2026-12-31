use std::collections::HashMap;

use melodia_model::{Anchor, EntryId, Fraction, Line, MeasureId, Piece, StaffId, timed};

/// Where everything is in written time, counted from the start of the piece.
pub(crate) struct Index {
    /// When each measure starts, and the end of the last.
    pub(crate) starts: Vec<Fraction>,
    entries: HashMap<EntryId, Spot>,
    measures: HashMap<MeasureId, usize>,
}

/// The place of an entry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub(crate) staff: StaffId,
    pub(crate) layer: usize,
    pub(crate) start: Fraction,
    pub(crate) end: Fraction,
}

impl Index {
    pub(crate) fn new(piece: &Piece) -> Self {
        let starts = piece.measure_starts();
        let mut entries = HashMap::new();
        for (measure, from) in piece.measures.iter().zip(&starts) {
            for (&staff, music) in &measure.music {
                for (layer, content) in music.layers.iter().enumerate() {
                    for (at, passage) in content.passages() {
                        entries.extend(timed(at, passage).into_iter().map(|timed| {
                            let start = *from + timed.at;
                            let spot = Spot {
                                staff,
                                layer,
                                start,
                                end: start + timed.length,
                            };
                            (timed.entry.id, spot)
                        }));
                    }
                }
            }
        }
        let measures = piece.measures.iter().enumerate();
        Self {
            starts,
            entries,
            measures: measures
                .map(|(index, measure)| (measure.id, index))
                .collect(),
        }
    }

    pub(crate) fn entry(&self, id: EntryId) -> Option<Spot> {
        self.entries.get(&id).copied()
    }

    /// The staff of a line with its start and end. A line that ends at an entry
    /// covers all of it.
    pub(crate) fn line(&self, line: &Line) -> Option<(StaffId, Fraction, Fraction)> {
        let find = |anchor: Anchor| match anchor {
            Anchor::Entry(id) => self
                .entry(id)
                .map(|spot| (spot.staff, spot.start, spot.end)),
            Anchor::Position(position) => {
                let measure = *self.measures.get(&position.measure)?;
                let at = self.starts[measure] + position.at;
                Some((position.staff, at, at))
            }
        };
        let (staff, start, _) = find(line.start)?;
        let (_, _, end) = find(line.end)?;
        Some((staff, start, end))
    }
}

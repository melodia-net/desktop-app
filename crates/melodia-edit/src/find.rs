//! Finds things in a score by their identity.

use melodia_model::{
    Anchor, Document, Entry, EntryId, Fraction, Interval, LineKind, MarkId, Measure, MeasureId,
    Note, NoteId, Piece, StaffId, timed,
};

use crate::{Place, Refusal};

/// Where a row of entries is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Slot {
    pub(crate) piece: usize,
    pub(crate) measure: usize,
    pub(crate) staff: StaffId,
    pub(crate) layer: usize,
    /// Which passage of the second voice. Nothing for the first voice.
    pub(crate) passage: Option<usize>,
}

impl Slot {
    /// The entries, with the moment at which they start.
    pub(crate) fn entries(self, document: &Document) -> (Fraction, &[Entry]) {
        let music = document.pieces[self.piece].measures[self.measure]
            .music
            .get(&self.staff);
        let Some(layer) = music.map(|music| &music.layers[self.layer]) else {
            return (Fraction::ZERO, &[]);
        };
        match self.passage {
            None => (Fraction::ZERO, &layer.first),
            Some(index) => (layer.second[index].at, &layer.second[index].entries),
        }
    }
}

/// A measure by its identity: its piece and its place there.
pub(crate) fn measure(document: &Document, id: MeasureId) -> Result<(usize, usize), Refusal> {
    let mut pieces = document.pieces.iter().enumerate();
    pieces
        .find_map(|(index, piece)| Some((index, piece.measure_index(id)?)))
        .ok_or(Refusal::Gone)
}

/// The same, if a moment is in the measure.
pub(crate) fn moment(
    document: &Document,
    id: MeasureId,
    at: Fraction,
) -> Result<(usize, usize), Refusal> {
    let (piece, index) = measure(document, id)?;
    let is_inside = at >= Fraction::ZERO && at < document.pieces[piece].measure_length(index);
    is_inside.then_some((piece, index)).ok_or(Refusal::Gone)
}

/// The rows of entries of a measure.
fn slots(piece: usize, index: usize, measure: &Measure) -> impl Iterator<Item = (Slot, &[Entry])> {
    measure.music.iter().flat_map(move |(&staff, music)| {
        let layers = music.layers.iter().enumerate();
        layers.flat_map(move |(layer, content)| {
            let slot = move |passage| Slot {
                piece,
                measure: index,
                staff,
                layer,
                passage,
            };
            let second = content.second.iter().enumerate();
            std::iter::once((slot(None), content.first.as_slice())).chain(
                second
                    .map(move |(number, passage)| (slot(Some(number)), passage.entries.as_slice())),
            )
        })
    })
}

/// Every row of entries in a document.
pub(crate) fn all_slots(document: &Document) -> impl Iterator<Item = (Slot, &[Entry])> {
    let pieces = document.pieces.iter().enumerate();
    pieces.flat_map(|(number, piece)| {
        let measures = piece.measures.iter().enumerate();
        measures.flat_map(move |(index, measure)| slots(number, index, measure))
    })
}

/// Every row of entries, those from a measure of a piece on first. Commands on
/// many notes go through the score in order, and would take very long if they
/// looked for each one from the start.
fn slots_from(
    document: &Document,
    (number, first): (usize, usize),
) -> impl Iterator<Item = (Slot, &[Entry])> {
    let measures = document.pieces.get(number).map(|piece| &piece.measures);
    let measures = measures.into_iter().flatten().enumerate().skip(first);
    let near = measures.flat_map(move |(index, measure)| slots(number, index, measure));
    near.chain(all_slots(document))
}

/// The row that an entry is in, and its index there.
pub(crate) fn entry(document: &Document, id: EntryId) -> Result<(Slot, usize), Refusal> {
    entry_from(document, (0, 0), id)
}

/// The same, for an entry that is probably in a measure of a piece or later.
pub(crate) fn entry_from(
    document: &Document,
    near: (usize, usize),
    id: EntryId,
) -> Result<(Slot, usize), Refusal> {
    slots_from(document, near)
        .find_map(|(slot, entries)| {
            let index = entries.iter().position(|entry| entry.id == id)?;
            Some((slot, index))
        })
        .ok_or(Refusal::Gone)
}

/// The row and entry that a note is in.
pub(crate) fn note(document: &Document, id: NoteId) -> Result<(Slot, EntryId, &Note), Refusal> {
    note_from(document, (0, 0), id)
}

/// The same, for a note that is probably in a measure of a piece or later.
pub(crate) fn note_from(
    document: &Document,
    near: (usize, usize),
    id: NoteId,
) -> Result<(Slot, EntryId, &Note), Refusal> {
    slots_from(document, near)
        .find_map(|(slot, entries)| {
            entries.iter().find_map(|entry| {
                let note = entry.notes.iter().find(|note| note.id == id)?;
                Some((slot, entry.id, note))
            })
        })
        .ok_or(Refusal::Gone)
}

/// An entry by its identity, with its place in the music. Nothing if it is no
/// longer in the score.
#[must_use]
pub fn look_up(document: &Document, id: EntryId) -> Option<(Place, &Entry)> {
    let (slot, index) = entry(document, id).ok()?;
    Some((
        place_of(document, id).ok()?,
        &slot.entries(document).1[index],
    ))
}

/// The entry that a note is in.
#[must_use]
pub fn entry_of(document: &Document, id: NoteId) -> Option<EntryId> {
    note(document, id).ok().map(|(_, entry, _)| entry)
}

/// The place of an entry in the music.
/// The entry that carries an articulation.
pub(crate) fn entry_with(document: &Document, id: MarkId) -> Option<EntryId> {
    let mut entries = all_slots(document).flat_map(|(_, entries)| entries);
    let own = entries.find(|entry| entry.articulations.iter().any(|own| own.id == id))?;
    Some(own.id)
}

pub(crate) fn place_of(document: &Document, id: EntryId) -> Result<Place, Refusal> {
    let (slot, index) = entry(document, id)?;
    Ok(place_in(document, slot, index))
}

/// The place of an entry in a row.
pub(crate) fn place_in(document: &Document, slot: Slot, index: usize) -> Place {
    let (start, entries) = slot.entries(document);
    Place {
        staff: slot.staff,
        measure: document.pieces[slot.piece].measures[slot.measure].id,
        at: timed(start, entries)[index].at,
        layer: slot.layer,
        second: slot.passage.is_some(),
    }
}

/// The entry after another one in the same voice, also in the next measure.
pub(crate) fn next_entry(document: &Document, slot: Slot, index: usize) -> Option<(Slot, &Entry)> {
    if let Some(next) = slot.entries(document).1.get(index + 1) {
        return Some((slot, next));
    }
    let slot = Slot {
        measure: slot.measure + 1,
        passage: None,
        ..slot
    };
    let measures = &document.pieces[slot.piece].measures;
    let next = measures.get(slot.measure)?.music.get(&slot.staff)?;
    Some((slot, next.layers[slot.layer].first.first()?))
}

/// An octave line with the places of its ends.
#[derive(PartialEq)]
pub(crate) struct Octave {
    octaves: i8,
    staff: StaffId,
    start: (usize, Fraction),
    end: (usize, Fraction),
    /// Whether it covers the note at its end.
    holds_end: bool,
}

impl Octave {
    /// How many octaves lower the notes are written than they sound.
    pub(crate) fn octaves(&self) -> i8 {
        self.octaves
    }

    pub(crate) fn covers(&self, staff: StaffId, at: (usize, Fraction)) -> bool {
        self.staff == staff
            && self.start <= at
            && (at < self.end || (at == self.end && self.holds_end))
    }
}

pub(crate) fn octaves(piece: &Piece) -> Vec<Octave> {
    let lines = piece.lines.iter().filter_map(|line| {
        let LineKind::Octave(octaves) = line.kind else {
            return None;
        };
        let (staff, start) = anchor(piece, &line.start)?;
        let (_, end) = anchor(piece, &line.end)?;
        Some(Octave {
            octaves,
            staff,
            start,
            end,
            holds_end: matches!(line.end, Anchor::Entry(_)),
        })
    });
    lines.collect()
}

/// How far notes at a moment are written from where they sound: the
/// transposition of the instrument, unless the score is in concert pitch, and
/// octave lines.
pub(crate) fn written(document: &Document, piece: &Piece, index: usize, place: Place) -> Interval {
    written_under(document, piece, index, place, &octaves(piece))
}

/// The same, with the octave lines of the piece.
pub(crate) fn written_under(
    document: &Document,
    piece: &Piece,
    index: usize,
    place: Place,
    octaves: &[Octave],
) -> Interval {
    let is_concert = document.score().is_some_and(|score| score.concert_pitch);
    let mut interval = if is_concert {
        Interval::UNISON
    } else {
        // As when the staff is drawn, which reads it at the start of a measure.
        piece.transposition_at(&document.styles, place.staff, index, Fraction::ZERO)
    };
    let now = (index, place.at);
    for line in octaves {
        if line.covers(place.staff, now) {
            interval.steps -= i32::from(line.octaves) * 7;
            interval.semitones -= i32::from(line.octaves) * 12;
        }
    }
    interval
}

/// The staff, measure and moment that the end of a line holds on to.
pub(crate) fn anchor(piece: &Piece, anchor: &Anchor) -> Option<(StaffId, (usize, Fraction))> {
    match anchor {
        Anchor::Position(position) => {
            let index = piece.measure_index(position.measure)?;
            Some((position.staff, (index, position.at)))
        }
        Anchor::Entry(id) => piece
            .measures
            .iter()
            .enumerate()
            .find_map(|(index, measure)| {
                measure.music.iter().find_map(|(&staff, music)| {
                    let mut passages = music.layers.iter().flat_map(|layer| layer.passages());
                    passages.find_map(|(start, entries)| {
                        let found = entries.iter().position(|entry| entry.id == *id)?;
                        Some((staff, (index, timed(start, entries)[found].at)))
                    })
                })
            }),
    }
}

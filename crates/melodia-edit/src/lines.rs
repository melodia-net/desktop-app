//! Slurs, hairpins and the other lines from one place to another.

use std::cmp::Ordering;

use melodia_model::{
    Anchor, Document, EntryId, Fraction, Line, LineKind, MarkId, Piece, Placement, StaffId, timed,
};

use crate::change::Change;
use crate::command::Refusal;
use crate::enter::Written;
use crate::{Corner, Place, find, modify};

/// A line that is about to be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewLine {
    /// What it is.
    pub kind: LineKind,
    /// Where it starts.
    pub start: Anchor,
    /// Where it ends. It covers a note at its end, but stops before a moment.
    pub end: Anchor,
    /// The side of the staff.
    pub placement: Placement,
}

/// Whether a line goes from note to note. Others go from moment to moment.
#[must_use]
pub const fn joins_notes(kind: &LineKind) -> bool {
    matches!(kind, LineKind::Slur(_) | LineKind::Glissando(_))
}

/// Writes lines. One that is already there stays single.
pub(crate) fn draw(change: &mut Change<'_>, new: &[NewLine]) -> Result<Written, Refusal> {
    for new in new {
        let piece = piece_of(change.document(), &new.start)?;
        let id = change.ids().next();
        let mut line = Line {
            id,
            kind: new.kind.clone(),
            start: new.start,
            end: new.end,
            placement: new.placement,
        };
        settle(&change.document().pieces[piece], &mut line)?;
        let is_same =
            |own: &Line| (&own.kind, own.start, own.end) == (&line.kind, line.start, line.end);
        if !change.document().pieces[piece].lines.iter().any(is_same) {
            keeping_heights(change, piece, |change| {
                change.lines(piece).push(line);
                Ok(())
            })?;
        }
    }
    Ok((None, None))
}

/// Changes lines, or takes those out for which `act` says no.
pub(crate) fn edit(
    change: &mut Change<'_>,
    lines: &[(usize, MarkId)],
    act: impl Fn(&mut Line) -> bool,
) -> Result<(), Refusal> {
    for &(piece, id) in lines {
        let mut all = change.document().pieces[piece].lines.iter();
        let place = all.position(|line| line.id == id).ok_or(Refusal::Gone)?;
        let mut line = change.document().pieces[piece].lines[place].clone();
        let stays = act(&mut line);
        if stays {
            settle(&change.document().pieces[piece], &mut line)?;
        }
        keeping_heights(change, piece, |change| {
            if stays {
                change.lines(piece)[place] = line;
            } else {
                change.lines(piece).remove(place);
            }
            Ok(())
        })?;
    }
    Ok(())
}

fn piece_of(document: &Document, anchor: &Anchor) -> Result<usize, Refusal> {
    let mut pieces = document.pieces.iter();
    pieces
        .position(|piece| find::anchor(piece, anchor).is_some())
        .ok_or(Refusal::Gone)
}

/// Puts the ends of a line in order, if it can be there.
fn settle(piece: &Piece, line: &mut Line) -> Result<(), Refusal> {
    let place = |anchor: &Anchor| {
        let (staff, at) = find::anchor(piece, anchor).ok_or(Refusal::Gone)?;
        if let Anchor::Position(position) = anchor {
            // The end of a measure counts too.
            let is_inside = (Fraction::ZERO..=piece.measure_length(at.0)).contains(&position.at);
            if !is_inside || piece.staff(staff).is_none() {
                return Err(Refusal::Gone);
            }
        }
        Ok((staff, at))
    };
    let (start, end) = (place(&line.start)?, place(&line.end)?);
    let order = start.1.cmp(&end.1).then_with(|| {
        // Grace notes are at the moment of the note that they belong to.
        let (Anchor::Entry(one), Anchor::Entry(other)) = (line.start, line.end) else {
            return Ordering::Equal;
        };
        let mut entries = piece.entries().map(|(_, _, entry)| entry.id);
        match entries.find(|id| *id == one || *id == other) {
            Some(first) if first == other && one != other => Ordering::Greater,
            _ => Ordering::Equal,
        }
    });
    if order == Ordering::Greater {
        std::mem::swap(&mut line.start, &mut line.end);
    }
    let fits = if joins_notes(&line.kind) {
        let is_note = |anchor: &Anchor| match anchor {
            Anchor::Entry(id) => piece.entry(*id).is_some_and(|entry| !entry.is_rest()),
            Anchor::Position(_) => false,
        };
        let is_near = start.0 == end.0 || matches!(line.kind, LineKind::Slur(_));
        is_near && line.start != line.end && is_note(&line.start) && is_note(&line.end)
    } else {
        // It has a length.
        let holds_end = matches!(line.end, Anchor::Entry(_));
        start.0 == end.0 && (holds_end || start.1 != end.1)
    };
    fits.then_some(()).ok_or(Refusal::NotPossible)
}

/// Notes stay on their lines and spaces when an octave line comes, moves or
/// goes, and sound higher or lower instead.
fn keeping_heights(
    change: &mut Change<'_>,
    piece: usize,
    act: impl FnOnce(&mut Change<'_>) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    let before = find::octaves(&change.document().pieces[piece]);
    act(change)?;
    let now = &change.document().pieces[piece];
    let after = find::octaves(now);
    if before == after {
        return Ok(());
    }
    let mut moved: Vec<(EntryId, i8)> = Vec::new();
    for (slot, entries) in find::all_slots(change.document()) {
        if slot.piece != piece {
            continue;
        }
        let (start, _) = slot.entries(change.document());
        for (entry, timed) in entries.iter().zip(timed(start, entries)) {
            let at = (slot.measure, timed.at);
            let by = octaves_at(&after, slot.staff, at) - octaves_at(&before, slot.staff, at);
            if by != 0 && !entry.is_rest() {
                moved.push((entry.id, by));
            }
        }
    }
    for (id, by) in moved {
        let (slot, _) = change.find_entry(id)?;
        change.go_on_from(slot);
        modify::entry(change, id, |entry| {
            for note in &mut entry.notes {
                note.pitch.octave += by;
                modify::check(note.pitch)?;
            }
            Ok(())
        })??;
    }
    Ok(())
}

fn octaves_at(lines: &[find::Octave], staff: StaffId, at: (usize, Fraction)) -> i8 {
    let over = lines.iter().filter(|line| line.covers(staff, at));
    over.map(find::Octave::octaves).sum()
}

/// The note or chord after an entry in its layer, where a slur from it would
/// end.
#[must_use]
pub fn next_note(document: &Document, entry: EntryId) -> Option<EntryId> {
    let (slot, index) = find::entry(document, entry).ok()?;
    let measures = document.pieces[slot.piece].measures.get(slot.measure..)?;
    let rows = measures.iter().enumerate().flat_map(|(later, measure)| {
        let music = measure.music.get(&slot.staff);
        let layer = music.map(|music| &music.layers[slot.layer]);
        layer.into_iter().flat_map(move |layer| {
            let own = match slot.passage {
                Some(passage) if later == 0 => &layer.second[passage].entries,
                _ => &layer.first,
            };
            own.iter().skip(if later == 0 { index + 1 } else { 0 })
        })
    });
    let mut notes = rows.filter(|entry| !entry.is_rest());
    notes.next().map(|entry| entry.id)
}

/// The note, chord or rest that starts at a moment on a staff, in the first
/// layer that has one.
#[must_use]
pub fn entry_at(document: &Document, at: Corner) -> Option<EntryId> {
    let (piece, index) = find::measure(document, at.measure).ok()?;
    let music = document.pieces[piece].measures[index]
        .music
        .get(&at.staff)?;
    let passages = music.layers.iter().flat_map(|layer| layer.passages());
    let mut all = passages.flat_map(|(start, entries)| timed(start, entries));
    all.find(|own| own.at == at.at && own.length > Fraction::ZERO)
        .map(|own| own.entry.id)
}

/// The moment at which an entry is over. Nothing for grace notes.
#[must_use]
pub fn end_of(document: &Document, entry: EntryId) -> Option<Place> {
    let (slot, index) = find::entry(document, entry).ok()?;
    let (start, entries) = slot.entries(document);
    let timed = &timed(start, entries)[index];
    let place = find::place_of(document, entry).ok()?;
    let at = timed.at + timed.length;
    (timed.length > Fraction::ZERO).then_some(Place { at, ..place })
}

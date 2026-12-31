//! Where lyrics and chord symbols are on a page, or would be.

use melodia_edit::{ChordSpot, look_up};
use melodia_engrave::{Instruction, MeasureArea, Page, Point, Shape};
use melodia_model::{
    ChordSymbol, Document, Element, EntryId, Fraction, Length, LyricLine, MarkId, MeasureId, Piece,
    StaffId,
};

use crate::{
    canvas::Spot,
    ink::{self, Room},
};

/// Where a text field goes on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) page: usize,
    pub(crate) x: Length,
    /// Where the letters stand.
    pub(crate) baseline: Length,
    /// The size of the letters.
    pub(crate) size: Length,
    /// Whether `x` is the middle of the text and not its left edge.
    pub(crate) is_centred: bool,
}

/// Something drawn in letters, with the corners of its box.
fn drawn(page: &Page) -> impl Iterator<Item = (Element, &Instruction, (Point, Point))> {
    page.instructions.iter().filter_map(|instruction| {
        let bounds = ink::bounds(&instruction.shape)?;
        Some((instruction.element?, instruction, bounds))
    })
}

/// The line that the letters of an instruction stand on.
fn baseline(instruction: &Instruction) -> Option<Length> {
    let Shape::Glyphs(run) = &instruction.shape else {
        return None;
    };
    Some(run.glyphs.first()?.at.y)
}

fn has(bounds: (Point, Point), at: Point, reach: Length) -> bool {
    (bounds.0.x - reach..=bounds.1.x + reach).contains(&at.x)
        && (bounds.0.y - reach..=bounds.1.y + reach).contains(&at.y)
}

/// The syllable at a point, or the note above it in a line of lyrics.
pub(crate) fn lyric_at(
    document: &Document,
    pages: &[Page],
    spot: Spot,
    line: LyricLine,
) -> Option<(EntryId, LyricLine)> {
    let reach = Length::from_evpu(8);
    let syllable = drawn(pages.get(spot.page)?).find_map(|(element, _, bounds)| {
        let Element::Lyric(entry, line) = element else {
            return None;
        };
        has(bounds, spot.at, reach).then_some((entry, line))
    });
    syllable.or_else(|| {
        let entry = ink::entry_above_or_below(document, pages, spot, 0)?;
        Some((entry, line))
    })
}

/// The chord symbol at a point, or the place for one over the staff there.
pub(crate) fn chord_at(document: &Document, pages: &[Page], spot: Spot) -> Option<ChordSpot> {
    let page = pages.get(spot.page)?;
    let reach = Length::from_evpu(8);
    let marks = drawn(page).filter(|(_, _, bounds)| has(*bounds, spot.at, reach));
    let symbol = marks.into_iter().find_map(|(element, ..)| {
        let Element::Mark(id) = element else {
            return None;
        };
        chord(document, id)
    });
    symbol.or_else(|| {
        let corner = ink::corner(document, pages, spot)?;
        Some(ChordSpot {
            staff: corner.staff,
            measure: corner.measure,
            at: corner.at,
        })
    })
}

fn chord(document: &Document, id: MarkId) -> Option<ChordSpot> {
    let measures = document.pieces.iter().flat_map(|piece| &piece.measures);
    let mut all = measures.flat_map(|measure| {
        let place = |own: &ChordSymbol| ChordSpot {
            staff: own.staff,
            measure: measure.id,
            at: own.at,
        };
        measure.chords.iter().map(move |own| (own.id, place(own)))
    });
    all.find_map(|(own, spot)| (own == id).then_some(spot))
}

/// The measures of the system that a room is in.
fn system<'a>(page: &'a Page, room: &Room<'_>) -> impl Iterator<Item = &'a MeasureArea> {
    let top = room.area.top_left.y;
    page.measures
        .iter()
        .filter(move |area| area.top_left.y == top)
}

/// The first measure of the system that a note is in.
pub(crate) fn system_start(
    document: &Document,
    pages: &[Page],
    entry: EntryId,
) -> Option<MeasureId> {
    let (place, _) = look_up(document, entry)?;
    let room = Room::of(document, pages, place)?;
    let first = system(&pages[room.page], &room).min_by_key(|area| area.index);
    first.map(|area| area.measure)
}

/// The heights between a staff and those above and below it.
fn between(page: &Page, room: &Room<'_>) -> (Length, Length) {
    let own = room
        .area
        .staves
        .iter()
        .position(|own| own.staff == room.staff);
    let own = own.unwrap_or(0);
    let bottom = |area: &MeasureArea| area.bottom_right.y;
    let before = own.checked_sub(1).map(|index| {
        let staff = room.area.staves[index];
        staff.top + staff.space * 4
    });
    let before = before.or_else(|| {
        let above = page.measures.iter().map(bottom);
        above.filter(|bottom| *bottom < room.area.top_left.y).max()
    });
    let after = room.area.staves.get(own + 1).map(|staff| staff.top);
    let after = after.or_else(|| {
        let below = page.measures.iter().map(|area| area.top_left.y);
        below.filter(|top| *top > room.area.bottom_right.y).min()
    });
    (before.unwrap_or(Length::ZERO), after.unwrap_or(page.height))
}

/// Staves that are smaller have smaller letters.
fn sized(size: Length, room: &Room<'_>) -> Length {
    size.scale(room.space.units(), Length::from_evpu(24).units())
}

/// Where the syllable of a note is, or would be.
pub(crate) fn lyric_field(
    document: &Document,
    pages: &[Page],
    entry: EntryId,
    line: LyricLine,
) -> Option<Field> {
    let (place, _) = look_up(document, entry)?;
    let room = Room::of(document, pages, place)?;
    let page = &pages[room.page];
    let size = sized(document.styles.texts.lyrics.size, &room);
    let (_, end) = between(page, &room);
    let mut own = None;
    let mut same: Option<Length> = None;
    let mut others: Vec<(LyricLine, Length)> = Vec::new();
    for (element, instruction, bounds) in drawn(page) {
        let Element::Lyric(of, on) = element else {
            continue;
        };
        let Some(y) = baseline(instruction).filter(|y| (room.bottom()..end).contains(y)) else {
            continue;
        };
        if on != line {
            others.push((on, y));
        } else if of == entry && own.is_none() {
            // Its hyphens come later.
            own = Some((bounds.0.x, y));
        } else if same.is_none() {
            same = Some(y);
        }
    }
    let has_words = look_up(document, entry)?
        .1
        .lyrics
        .iter()
        .any(|own| own.line == line && !own.text.runs.is_empty());
    if let Some((x, y)) = own.filter(|_| has_words) {
        return Some(Field {
            page: room.page,
            x,
            baseline: y,
            size,
            is_centred: false,
        });
    }
    let step = size.scale(115, 100);
    let after = others.iter().filter(|(own, _)| *own < line);
    let after = after.map(|(_, y)| *y + step).max();
    let x = room.x_at(document, pages, place.at) + room.space.scale(59, 100);
    let lowest = lowest_note(document, page, entry).unwrap_or(Length::ZERO);
    let usual = (room.bottom() + room.space.scale(13, 10)).max(lowest + room.space / 2);
    Some(Field {
        page: room.page,
        x,
        baseline: same.or(after).unwrap_or(usual + size.scale(7, 10)),
        size,
        is_centred: true,
    })
}

fn lowest_note(document: &Document, page: &Page, entry: EntryId) -> Option<Length> {
    let (_, entry) = look_up(document, entry)?;
    let is_own = |element: Element| match element {
        Element::Note(id) => entry.notes.iter().any(|note| note.id == id),
        _ => false,
    };
    let notes = drawn(page).filter(|(element, ..)| is_own(*element));
    notes.map(|(_, _, bounds)| bounds.1.y).max()
}

/// Where a chord symbol is, or would be.
pub(crate) fn chord_field(document: &Document, pages: &[Page], spot: ChordSpot) -> Option<Field> {
    let place = melodia_edit::Place::new(spot.staff, spot.measure, spot.at);
    let room = Room::of(document, pages, place)?;
    let page = &pages[room.page];
    let piece = document
        .pieces
        .iter()
        .find(|own| own.id == room.area.piece)?;
    let size = sized(document.styles.texts.chord_symbol.size, &room);
    let here: Vec<(MarkId, bool)> = system(page, &room)
        .flat_map(|area| symbols(piece, area, spot.staff))
        .map(|(own, measure)| (own.id, (measure, own.at) == (room.area.index, spot.at)))
        .collect();
    let mut own = None;
    let mut same = None;
    for (element, instruction, bounds) in drawn(page) {
        let Element::Mark(id) = element else {
            continue;
        };
        let Some((_, is_own)) = here.iter().find(|(own, _)| *own == id) else {
            continue;
        };
        let y = baseline(instruction);
        if *is_own && own.is_none() {
            own = y.map(|y| (bounds.0.x, y));
        }
        same = same.or(y);
    }
    if let Some((x, y)) = own {
        return Some(Field {
            page: room.page,
            x,
            baseline: y,
            size,
            is_centred: false,
        });
    }
    let x = room.x_at(document, pages, spot.at);
    let (start, _) = between(page, &room);
    // Above whatever stands over the staff there.
    let reach = room.space * 2;
    let there = drawn(page).filter(|(element, _, (from, to))| {
        !matches!(element, Element::Lyric(..))
            && (from.x..to.x + reach).contains(&(x + reach / 2))
            && (start..room.top + room.space * 4).contains(&from.y)
    });
    let highest = there.map(|(_, _, (from, _))| from.y).min();
    let usual = room.top - room.space.scale(15, 10);
    let free = highest.map_or(usual, |y| usual.min(y - room.space / 2));
    Some(Field {
        page: room.page,
        x,
        baseline: same.unwrap_or(free),
        size,
        is_centred: false,
    })
}

fn symbols<'a>(
    piece: &'a Piece,
    area: &MeasureArea,
    staff: StaffId,
) -> impl Iterator<Item = (&'a ChordSymbol, usize)> {
    let index = area.index;
    let measure = piece.measures.get(index).into_iter();
    let all = measure.flat_map(|measure| &measure.chords);
    all.filter(move |own| own.staff == staff && own.at >= Fraction::ZERO)
        .map(move |own| (own, index))
}

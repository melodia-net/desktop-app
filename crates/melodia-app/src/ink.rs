//! What the writing tools draw over the pages, and what is under the mouse.

use std::collections::BTreeSet;

use egui::Color32;
use melodia_edit::{Caret, Corner, Extras, Frame, Place, Region, SimpleEntry, entry_of, look_up};
use melodia_engrave::{GlyphRun, Instruction, MeasureArea, Page, PlacedGlyph, Point, Shape};
use melodia_model::{
    Document, Element, EntryId, Fraction, Length, MeasureId, NoteId, NoteValue, PieceId, StaffId,
};
use melodia_text::{Font, FontId, smufl};

use crate::{
    canvas::Spot,
    cursor::{self, Line},
};

/// Something to draw over a page.
pub(crate) struct Ink {
    pub(crate) page: usize,
    pub(crate) color: Color32,
    /// Boxes to fill, by two of their corners.
    pub(crate) areas: Vec<(Point, Point)>,
    pub(crate) instructions: Vec<Instruction>,
}

/// How far from a staff someone can still write on it, in spaces.
const REACH: i32 = 10;

/// A place on a staff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) staff: StaffId,
    pub(crate) measure: MeasureId,
    /// The line or space that is read there, as for [`melodia_edit::pitch_at`].
    pub(crate) line: i32,
}

/// A staff in one measure, as it is on a page.
pub(crate) struct Room<'a> {
    pub(crate) page: usize,
    pub(crate) area: &'a MeasureArea,
    pub(crate) staff: StaffId,
    pub(crate) top: Length,
    pub(crate) space: Length,
    /// What is read on its bottom line.
    bottom_line: i32,
}

impl<'a> Room<'a> {
    fn new(
        document: &Document,
        page: usize,
        area: &'a MeasureArea,
        staff: StaffId,
        at: Fraction,
    ) -> Option<Self> {
        let place = area.staves.iter().find(|own| own.staff == staff)?;
        let piece = document.pieces.iter().find(|own| own.id == area.piece)?;
        Some(Self {
            page,
            area,
            staff,
            top: place.top,
            space: place.space,
            bottom_line: piece.clef_at(staff, area.index, at).bottom_line(),
        })
    }

    /// The staff that a point is on or near.
    fn at(document: &Document, pages: &'a [Page], spot: Spot) -> Option<Self> {
        let areas = pages.get(spot.page)?.measures.iter();
        let across =
            areas.filter(|area| (area.top_left.x..area.bottom_right.x).contains(&spot.at.x));
        let staves = across.flat_map(|area| area.staves.iter().map(move |staff| (area, staff)));
        let distance = |(_, staff): &(&MeasureArea, &melodia_engrave::StaffArea)| {
            (staff.top + staff.space * 2 - spot.at.y).abs()
        };
        let (area, staff) = staves
            .filter(|both| distance(both) <= both.1.space * (REACH + 2))
            .min_by_key(distance)?;
        let before = area.moments.iter().rev().find(|(_, x)| *x <= spot.at.x);
        let at = before.map_or(Fraction::ZERO, |(at, _)| *at);
        Self::new(document, spot.page, area, staff.staff, at)
    }

    /// Where a place in the music is.
    pub(crate) fn of(document: &Document, pages: &'a [Page], place: Place) -> Option<Self> {
        pages.iter().enumerate().find_map(|(page, content)| {
            let mut areas = content.measures.iter();
            let area = areas.find(|area| area.measure == place.measure)?;
            Self::new(document, page, area, place.staff, place.at)
        })
    }

    pub(crate) fn bottom(&self) -> Length {
        self.top + self.space * 4
    }

    /// The height of a line or space.
    fn height_of(&self, line: i32) -> Length {
        self.bottom() - self.space.scale(line - self.bottom_line, 2)
    }

    /// The line or space at a height.
    fn line_at(&self, y: Length) -> i32 {
        let above = (self.bottom() - y).units() * 2;
        let space = self.space.units().max(1);
        self.bottom_line + (above + space / 2).div_euclid(space)
    }

    /// Where the music at a moment is, or would be.
    pub(crate) fn x_at(&self, document: &Document, pages: &[Page], at: Fraction) -> Length {
        let piece = document.pieces.iter().find(|own| own.id == self.area.piece);
        let length = piece.map_or(Fraction::ZERO, |piece| {
            piece.measure_length(self.area.index)
        });
        if self.area.moments.is_empty() {
            // Nothing is written here yet, so start after clef, key and time.
            let left = self.after_signatures(&pages[self.page]) + self.space;
            let room = self.area.bottom_right.x - left;
            let share = if length > Fraction::ZERO {
                at / length
            } else {
                at
            };
            return left + inches(room.to_inches() * share.to_f64());
        }
        inches(cursor::across(self.area, at, length))
    }

    fn after_signatures(&self, page: &Page) -> Length {
        let own = Element::Signature(self.staff, self.area.measure);
        let drawn = page
            .instructions
            .iter()
            .filter(|it| it.element == Some(own));
        let ends = drawn.filter_map(|instruction| Some(bounds(&instruction.shape)?.1.x));
        // The clef of the next system may announce itself at the end of a line.
        ends.filter(|x| *x > self.area.top_left.x && *x < self.area.bottom_right.x)
            .max()
            .unwrap_or(self.area.top_left.x)
    }

    /// A notehead or rest with the ledger lines that it needs.
    fn symbol(
        &self,
        document: &Document,
        what: (NoteValue, Extras),
        x: Length,
        line: i32,
    ) -> Vec<Instruction> {
        let (value, extras) = what;
        let font = FontId::music(&document.styles.music_font);
        let symbol = if extras.rest {
            rest(value)
        } else {
            head(value)
        };
        let line = match value {
            _ if !extras.rest => line,
            NoteValue::Whole => self.bottom_line + 6,
            _ => self.bottom_line + 4,
        };
        let size = self.space * 4;
        let Some(glyph) = Font::get(font).glyph(symbol) else {
            return Vec::new();
        };
        let units = Font::get(font).units_per_em();
        let width = size.scale(glyph.bounds.right, units);
        let mut all = vec![drawn(Shape::Glyphs(GlyphRun {
            font,
            size,
            glyphs: vec![PlacedGlyph {
                id: glyph.id,
                at: Point {
                    x,
                    y: self.height_of(line),
                },
                cluster: 0,
            }],
            text: symbol.to_string(),
        }))];
        let beyond = self.space.scale(2, 5);
        let position = line - self.bottom_line;
        let below = (position..=-2).filter(|line| line % 2 == 0);
        let above = (10..=position).filter(|line| line % 2 == 0);
        for ledger in below.chain(above) {
            let y = self.height_of(self.bottom_line + ledger);
            let (left, right) = (x - beyond, x + width + beyond);
            all.push(self.stroke((left, y), (right, y)));
        }
        all
    }

    fn stroke(&self, from: (Length, Length), to: (Length, Length)) -> Instruction {
        drawn(Shape::Line {
            from: Point {
                x: from.0,
                y: from.1,
            },
            to: Point { x: to.0, y: to.1 },
            thickness: self.space.scale(16, 100),
        })
    }
}

fn drawn(shape: Shape) -> Instruction {
    Instruction {
        element: None,
        shape,
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a page is small")]
pub(crate) fn inches(length: f64) -> Length {
    let units = f64::from(Length::from_evpu(288).units());
    Length::from_units((length * units).round() as i32)
}

fn head(value: NoteValue) -> char {
    match value {
        NoteValue::Maxima | NoteValue::Longa | NoteValue::Breve => smufl::NOTEHEAD_DOUBLE_WHOLE,
        NoteValue::Whole => smufl::NOTEHEAD_WHOLE,
        NoteValue::Half => smufl::NOTEHEAD_HALF,
        _ => smufl::NOTEHEAD_BLACK,
    }
}

fn rest(value: NoteValue) -> char {
    match value {
        NoteValue::Maxima | NoteValue::Longa | NoteValue::Breve => smufl::REST_DOUBLE_WHOLE,
        NoteValue::Whole => smufl::REST_WHOLE,
        NoteValue::Half => smufl::REST_HALF,
        NoteValue::Quarter => smufl::REST_QUARTER,
        short => {
            let flags = NoteValue::Eighth as u32 - short as u32;
            char::from_u32(smufl::REST_8TH as u32 + flags).unwrap_or(smufl::REST_8TH)
        }
    }
}

/// The corners of the box around glyphs.
pub(crate) fn bounds(shape: &Shape) -> Option<(Point, Point)> {
    let Shape::Glyphs(run) = shape else {
        return None;
    };
    let font = Font::get(run.font);
    let scale = |units: i32| run.size.scale(units, font.units_per_em());
    let boxes = run.glyphs.iter().map(|glyph| {
        let own = font.bounds(glyph.id);
        let (x, y) = (glyph.at.x, glyph.at.y);
        let from = (x + scale(own.left), y - scale(own.top));
        (from, (x + scale(own.right), y - scale(own.bottom)))
    });
    let all = boxes.reduce(|(from, to), (other, end)| {
        (
            (from.0.min(other.0), from.1.min(other.1)),
            (to.0.max(end.0), to.1.max(end.1)),
        )
    });
    let point = |(x, y)| Point { x, y };
    all.map(|(from, to)| (point(from), point(to)))
}

/// A note or rest that is drawn on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub(crate) entry: EntryId,
    pub(crate) note: Option<NoteId>,
}

/// The distance of a length from a stretch.
fn away(at: Length, from: Length, to: Length) -> Length {
    (from - at).max(at - to).max(Length::ZERO)
}

/// The notes and rests near a point, each with how far it is to the side and up
/// or down, the nearest first.
fn near(
    document: &Document,
    page: &Page,
    at: Point,
    reach: (Length, Length),
) -> impl Iterator<Item = (Length, Length, Hit)> {
    let mut all: Vec<_> = page
        .instructions
        .iter()
        .filter_map(|instruction| {
            let element = instruction.element?;
            if !matches!(element, Element::Note(_) | Element::Entry(_)) {
                return None;
            }
            let (from, to) = bounds(&instruction.shape)?;
            let across = away(at.x, from.x, to.x);
            let up = away(at.y, from.y, to.y);
            let is_near = across <= reach.0 && up <= reach.1;
            is_near.then_some((across, up, element))
        })
        .collect();
    all.sort_by_key(|(across, up, _)| *across + *up);
    all.into_iter().filter_map(|(across, up, element)| {
        let (entry, note) = match element {
            Element::Note(note) => (entry_of(document, note)?, Some(note)),
            Element::Entry(entry) => (entry, None),
            _ => return None,
        };
        Some((across, up, Hit { entry, note }))
    })
}

/// The note or rest at a point.
pub(crate) fn hit(document: &Document, pages: &[Page], spot: Spot) -> Option<Hit> {
    let space = Room::at(document, pages, spot)?.space;
    let reach = (space.scale(1, 2), space);
    let mut all = near(document, &pages[spot.page], spot.at, reach);
    all.next().map(|(_, _, hit)| hit)
}

/// Where a click at a point writes.
pub(crate) fn target(document: &Document, pages: &[Page], spot: Spot) -> Option<Target> {
    let room = Room::at(document, pages, spot)?;
    Some(Target {
        staff: room.staff,
        measure: room.area.measure,
        line: room.line_at(spot.at.y),
    })
}

/// The note or rest right above or below a point. One in the layer comes first.
pub(crate) fn entry_above_or_below(
    document: &Document,
    pages: &[Page],
    spot: Spot,
    layer: usize,
) -> Option<EntryId> {
    let room = Room::at(document, pages, spot)?;
    let reach = (room.space.scale(3, 4), room.space * (REACH * 2));
    let all = near(document, &pages[spot.page], spot.at, reach);
    let own = all.filter_map(|(across, _, hit)| {
        let (place, _) = look_up(document, hit.entry)?;
        let is_here = place.staff == room.staff && place.measure == room.area.measure;
        is_here.then_some((place.layer != layer, across, hit.entry))
    });
    own.min_by_key(|(is_other, across, _)| (*is_other, *across))
        .map(|(_, _, entry)| entry)
}

/// The colour in which notes are drawn that are selected or not there yet.
const SELECTED: Color32 = Color32::from_rgb(150, 30, 190);
const SUGGESTED: Color32 = Color32::from_rgb(178, 132, 200);
const ERASED: Color32 = Color32::from_rgb(208, 30, 30);

/// What Simple Entry draws: the caret, the selected note, and what a click
/// would do at `hovered`.
pub(crate) fn of_simple_entry(
    document: &Document,
    pages: &[Page],
    simple: &SimpleEntry,
    erases: bool,
    hovered: Option<Spot>,
) -> Vec<Ink> {
    let what = (simple.value, simple.extras);
    let mut all = Vec::new();
    if let Some(spot) = hovered {
        if erases {
            all.extend(
                hit(document, pages, spot).and_then(|hit| selected(document, pages, hit, ERASED)),
            );
        } else if let Some(room) = Room::at(document, pages, spot) {
            let half = room.space.scale(59, 100);
            let line = room.line_at(spot.at.y);
            all.push(Ink {
                page: room.page,
                color: SUGGESTED,
                areas: Vec::new(),
                instructions: room.symbol(document, what, spot.at.x - half, line),
            });
        }
    }
    if let Some(entry) = simple.entry() {
        // Right after it was written, the whole chord can still be changed.
        let note = simple.note().filter(|_| simple.caret().is_none());
        all.extend(selected(document, pages, Hit { entry, note }, SELECTED));
    }
    if let Some(caret) = simple.caret()
        && let Some(room) = Room::of(document, pages, caret.place)
    {
        all.push(Ink {
            page: room.page,
            color: SELECTED,
            areas: Vec::new(),
            instructions: draw_caret(document, pages, &room, what, caret),
        });
    }
    all
}

fn draw_caret(
    document: &Document,
    pages: &[Page],
    room: &Room<'_>,
    (value, extras): (NoteValue, Extras),
    caret: Caret,
) -> Vec<Instruction> {
    let x = room.x_at(document, pages, caret.place.at);
    let extras = Extras {
        rest: false,
        ..extras
    };
    let mut all = room.symbol(document, (value, extras), x, caret.line);
    let middle = x + room.space.scale(59, 100);
    let top = room.top - room.space * 2;
    all.push(room.stroke((middle, top), (middle, room.bottom() + room.space * 2)));
    all
}

/// The notes of an entry, or one of them, in another colour.
fn selected(document: &Document, pages: &[Page], hit: Hit, color: Color32) -> Option<Ink> {
    let (place, entry) = look_up(document, hit.entry)?;
    let page = Room::of(document, pages, place)?.page;
    let has_note = |id: NoteId| match hit.note {
        Some(note) => note == id,
        None => entry.notes.iter().any(|note| note.id == id),
    };
    let is_whole = hit.note.is_none() || entry.notes.len() == 1;
    let belongs = |instruction: &&Instruction| match instruction.element {
        Some(Element::Note(id) | Element::Accidental(id) | Element::Dots(id)) => has_note(id),
        Some(Element::Entry(id) | Element::Stem(id)) => is_whole && id == hit.entry,
        _ => false,
    };
    let instructions = pages[page].instructions.iter().filter(belongs);
    Some(Ink {
        page,
        color,
        areas: Vec::new(),
        instructions: instructions.cloned().collect(),
    })
}

/// What has another place in a part than in the score.
const MOVED: Color32 = Color32::from_rgb(196, 84, 0);

/// Things in the colour of what was moved in a part.
pub(crate) fn of_elements(pages: &[Page], elements: &BTreeSet<Element>) -> Vec<Ink> {
    let on_page = |(page, content): (usize, &Page)| {
        let own = content.instructions.iter();
        let own = own.filter(|own| own.element.is_some_and(|own| elements.contains(&own)));
        let instructions: Vec<Instruction> = own.cloned().collect();
        (!instructions.is_empty()).then_some(Ink {
            page,
            color: MOVED,
            areas: Vec::new(),
            instructions,
        })
    };
    pages.iter().enumerate().filter_map(on_page).collect()
}

/// The colour over selected music, and over where it would go. Notes show
/// through it.
const CHOSEN: Color32 = Color32::from_rgba_premultiplied(18, 48, 90, 90);
const LANDING: Color32 = Color32::from_rgba_premultiplied(10, 80, 40, 90);

/// The place in the music at a point.
pub(crate) fn corner(document: &Document, pages: &[Page], spot: Spot) -> Option<Corner> {
    let room = Room::at(document, pages, spot)?;
    // A little before a note still means that note.
    let x = spot.at.x + room.space.scale(1, 2);
    let before = room.area.moments.iter().rev().find(|(_, at)| *at <= x);
    Some(Corner {
        staff: room.staff,
        measure: room.area.measure,
        at: before.map_or(Fraction::ZERO, |(at, _)| *at),
    })
}

/// The start of the first note that is not before a point, which can be that of
/// the next measure.
pub(crate) fn between(
    document: &Document,
    pages: &[Page],
    spot: Spot,
) -> Option<(MeasureId, Fraction)> {
    let room = Room::at(document, pages, spot)?;
    // A click on a note means the place before it.
    let x = spot.at.x - room.space;
    let after = room.area.moments.iter().find(|(_, at)| *at >= x);
    if let Some((at, _)) = after {
        return Some((room.area.measure, *at));
    }
    if room.area.moments.is_empty() {
        return Some((room.area.measure, Fraction::ZERO));
    }
    let mut pieces = document.pieces.iter();
    let piece = pieces.find(|piece| piece.id == room.area.piece)?;
    let next = piece.measures.get(room.area.index + 1)?;
    Some((next.id, Fraction::ZERO))
}

/// The staff that starts to the right of a point.
pub(crate) fn staff_right_of(
    document: &Document,
    pages: &[Page],
    spot: Spot,
) -> Option<(PieceId, StaffId)> {
    let areas = pages.get(spot.page)?.measures.iter();
    let ahead = areas.filter(|area| area.top_left.x > spot.at.x);
    let first = ahead.min_by_key(|area| (away_from(area, spot.at.y), area.top_left.x))?;
    let inside = Spot {
        at: Point {
            x: first.top_left.x,
            ..spot.at
        },
        ..spot
    };
    let staff = Room::at(document, pages, inside)?.staff;
    Some((first.piece, staff))
}

fn away_from(area: &MeasureArea, y: Length) -> Length {
    away(y, area.top_left.y, area.bottom_right.y)
}

/// What the Selection tool draws: the selected region, and where it would go.
pub(crate) fn of_selection(
    document: &Document,
    pages: &[Page],
    region: Option<&Region>,
    target: Option<&Region>,
) -> Vec<Ink> {
    let mut all = Vec::new();
    for (region, color) in [(region, CHOSEN), (target, LANDING)] {
        let Some(region) = region else {
            continue;
        };
        for (page, areas) in boxes(document, pages, region) {
            all.push(Ink {
                page,
                color,
                areas,
                instructions: Vec::new(),
            });
        }
    }
    all
}

/// The boxes of a region on each page, one for each system.
fn boxes(
    document: &Document,
    pages: &[Page],
    region: &Region,
) -> Vec<(usize, Vec<(Point, Point)>)> {
    let Some(piece) = document
        .pieces
        .iter()
        .find(|piece| piece.measure_index(region.from.0).is_some())
    else {
        return Vec::new();
    };
    let (Some(first), Some(last)) = (
        piece.measure_index(region.from.0),
        piece.measure_index(region.to.0),
    ) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let mut boxes: Vec<(Point, Point)> = Vec::new();
        let areas = page.measures.iter().filter(|area| area.piece == piece.id);
        for area in areas.filter(|area| (first..=last).contains(&area.index)) {
            let own = area.staves.iter();
            let mut own = own.filter(|staff| region.staves.contains(&staff.staff));
            let Some(top) = own.next() else {
                continue;
            };
            let bottom = own.next_back().unwrap_or(top);
            let Some(room) = Room::new(document, index, area, top.staff, Fraction::ZERO) else {
                continue;
            };
            let mut left = area.top_left.x;
            if area.index == first && region.from.1 > Fraction::ZERO {
                left = room.x_at(document, pages, region.from.1) - top.space.scale(1, 2);
            }
            let mut right = area.bottom_right.x;
            if area.index == last && region.to.1 < piece.measure_length(last) {
                right = room.x_at(document, pages, region.to.1) - top.space.scale(1, 2);
            }
            let from = Point {
                x: left,
                y: top.top - top.space,
            };
            let to = Point {
                x: right,
                y: bottom.top + bottom.space * 5,
            };
            match boxes.last_mut() {
                // Measures beside each other share one box, without a seam.
                Some(before) if before.1 == Point { x: left, y: to.y } && before.0.y == from.y => {
                    before.1.x = right;
                }
                _ => boxes.push((from, to)),
            }
        }
        if !boxes.is_empty() {
            all.push((index, boxes));
        }
    }
    all
}

/// Where a place in the music is, to keep it in the window.
pub(crate) fn line_at(document: &Document, pages: &[Page], place: Place) -> Option<Line> {
    let room = Room::of(document, pages, place)?;
    Some(Line {
        page: room.page,
        x: room.x_at(document, pages, place.at).to_inches(),
        top: room.top.to_inches(),
        bottom: room.bottom().to_inches(),
    })
}

/// What Speedy Entry draws: the frame, the bar with the crossbar, and the entry
/// that is there.
pub(crate) fn of_speedy_entry(document: &Document, pages: &[Page], frame: &Frame) -> Vec<Ink> {
    let Some(room) = Room::of(document, pages, frame.place()) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    if let Some(entry) = frame.entry {
        let hit = Hit { entry, note: None };
        all.extend(selected(document, pages, hit, SELECTED));
    }
    let space = room.space;
    let (left, right) = (room.area.top_left.x, room.area.bottom_right.x);
    let (top, bottom) = (room.top - space * 4, room.bottom() + space * 4);
    let mut instructions = vec![
        room.stroke((left, top), (right, top)),
        room.stroke((left, bottom), (right, bottom)),
        room.stroke((left, top), (left, bottom)),
        room.stroke((right, top), (right, bottom)),
    ];
    // Through the middle of a notehead. In a full measure, the bar still needs
    // a place before the barline.
    let x = room.x_at(document, pages, frame.at) + space.scale(59, 100);
    let x = x.min(right - space.scale(1, 2));
    instructions.push(room.stroke((x, top), (x, bottom)));
    let y = room.height_of(frame.line);
    let reach = space.scale(5, 4);
    let mut crossbar = room.stroke((x - reach, y), (x + reach, y));
    if let Shape::Line { thickness, .. } = &mut crossbar.shape {
        *thickness = space.scale(1, 3);
    }
    instructions.push(crossbar);
    all.push(Ink {
        page: room.page,
        color: SELECTED,
        areas: Vec::new(),
        instructions,
    });
    all
}

//! What the writing tools draw over the pages, and what is under the mouse.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use egui::Color32;
use melodia_edit::{Caret, Corner, Extras, Frame, Place, Region, SimpleEntry, entry_of, look_up};
use melodia_engrave::{
    GlyphRun, Instruction, MeasureArea, Page, PathStep, PlacedGlyph, Point, Shape,
};
use melodia_model::{
    Document, Element, EntryId, Fraction, Length, MarkId, MeasureId, NoteId, NoteValue, Offset,
    PieceId, StaffId,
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
        line(from, to, self.space.scale(16, 100))
    }
}

fn line(from: (Length, Length), to: (Length, Length), thickness: Length) -> Instruction {
    let point = |(x, y)| Point { x, y };
    drawn(Shape::Line {
        from: point(from),
        to: point(to),
        thickness,
    })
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

/// The corners of the box around anything that is drawn.
fn extent(shape: &Shape) -> Option<(Point, Point)> {
    let points = match shape {
        Shape::Glyphs(_) => return bounds(shape),
        Shape::Line { from, to, .. } => vec![*from, *to],
        Shape::Fill(steps) => steps
            .iter()
            .flat_map(|step| match step {
                PathStep::Move(to) | PathStep::Line(to) => vec![*to],
                // The curve bends less far than its controls are.
                PathStep::Curve(one, other, to) => {
                    let half = |one: Length, other: Length| (one + other).scale(1, 2);
                    let middle = Point {
                        x: half(one.x, other.x),
                        y: half(one.y, other.y),
                    };
                    vec![middle, *to]
                }
            })
            .collect(),
    };
    let x = || points.iter().map(|point| point.x);
    let y = || points.iter().map(|point| point.y);
    let from = Point {
        x: x().min()?,
        y: y().min()?,
    };
    let to = Point {
        x: x().max()?,
        y: y().max()?,
    };
    Some((from, to))
}

/// A mark on a page, with the box around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Drawn {
    pub(crate) mark: MarkId,
    pub(crate) page: usize,
    pub(crate) from: Point,
    to: Point,
    /// The ends of a line that are here. Other marks have none.
    pub(crate) ends: Option<[Option<Point>; 2]>,
    /// The curve of a slur that is on one system: its ends with its two
    /// controls between them.
    pub(crate) bow: Option<[Point; 4]>,
}

/// What someone can pull at to shape a slur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grip {
    /// The control that belongs to the start.
    First,
    /// The control that belongs to the end.
    Second,
    /// The middle of the curve.
    Middle,
}

fn mix(one: Point, other: Point) -> Point {
    Point {
        x: (one.x + other.x).scale(1, 2),
        y: (one.y + other.y).scale(1, 2),
    }
}

/// A point on a curve, `part` eighths along.
fn on_curve([start, first, second, end]: [Point; 4], part: i32) -> Point {
    let (t, s) = (part, 8 - part);
    let shares = [s * s * s, 3 * s * s * t, 3 * s * t * t, t * t * t];
    let sum = |lengths: [Length; 4]| {
        let all = lengths.into_iter().zip(shares);
        all.fold(Length::ZERO, |sum, (own, share)| {
            sum + own.scale(share, 512)
        })
    };
    Point {
        x: sum([start.x, first.x, second.x, end.x]),
        y: sum([start.y, first.y, second.y, end.y]),
    }
}

/// The curve in the middle of the outline of a slur.
fn bow(shape: &Shape) -> Option<[Point; 4]> {
    let Shape::Fill(steps) = shape else {
        return None;
    };
    let curves = steps.iter().filter_map(|step| match step {
        PathStep::Curve(first, second, to) => Some([*first, *second, *to]),
        _ => None,
    });
    let curves: Vec<_> = curves.collect();
    let (Some(PathStep::Move(start)), [there, back]) = (steps.first(), curves.as_slice()) else {
        return None;
    };
    Some([
        mix(*start, back[2]),
        mix(there[0], back[1]),
        mix(there[1], back[0]),
        there[2],
    ])
}

/// Half the side of a handle.
const HANDLE: Length = Length::from_mm(1).scale(3, 5);

impl Drawn {
    /// The middle of its handle, at its left end. The part of a line in the
    /// middle has none.
    fn handle(&self) -> Option<Point> {
        match self.ends {
            Some([start, end]) => start.or(end),
            None => Some(Point {
                x: self.from.x - HANDLE,
                y: (self.from.y + self.to.y).scale(1, 2),
            }),
        }
    }

    /// Whether it is so flat that a click in the box around it means it, and not
    /// the notes under it.
    fn is_flat(&self) -> bool {
        self.ends.is_none() || (self.bow.is_none() && self.to.y - self.from.y <= HANDLE * 4)
    }

    /// Where the grips of a slur are.
    fn grips(&self) -> impl Iterator<Item = (Grip, Point)> {
        let all = self.bow.map(|bow| {
            [
                (Grip::Middle, on_curve(bow, 4)),
                (Grip::First, bow[1]),
                (Grip::Second, bow[2]),
            ]
        });
        all.into_iter().flatten()
    }

    /// Whether an arc or line is above where it starts and ends.
    fn is_above(&self) -> bool {
        let ends = self.ends.into_iter().flatten().flatten().map(|end| end.y);
        let lowest = ends.clone().max().unwrap_or(self.to.y);
        let highest = ends.min().unwrap_or(self.to.y);
        self.from.y + self.to.y < highest + lowest
    }

    /// How far a point is from it, unless it is too far for a click.
    fn distance(&self, spot: Spot) -> Option<Length> {
        if spot.page != self.page {
            return None;
        }
        let to_handle = self.handle().map(|handle| {
            let across = away(spot.at.x, handle.x - HANDLE, handle.x + HANDLE);
            (
                across,
                away(spot.at.y, handle.y - HANDLE, handle.y + HANDLE),
            )
        });
        let to_box = self.is_flat().then(|| {
            let across = away(spot.at.x, self.from.x, self.to.x);
            (across, away(spot.at.y, self.from.y, self.to.y))
        });
        let to_bow = self.bow.into_iter().flat_map(|bow| {
            (0..8).map(move |part| {
                let (one, other) = (on_curve(bow, part), on_curve(bow, part + 1));
                // Between two points the curve is as good as straight.
                let width = (other.x - one.x).units().max(1);
                let share = (spot.at.x - one.x).units().clamp(0, width);
                let y = one.y + (other.y - one.y).scale(share, width);
                (
                    away(spot.at.x, one.x.min(other.x), one.x.max(other.x)),
                    away(spot.at.y, y, y),
                )
            })
        });
        let all = [to_handle, to_box].into_iter().flatten().chain(to_bow);
        let near = all.filter(|(across, up)| *across.max(up) <= HANDLE);
        near.map(|(across, up)| across + up).min()
    }

    fn is_in(&self, page: usize, (from, to): (Point, Point)) -> bool {
        self.page == page
            && self.handle().is_some_and(|handle| {
                (from.x..=to.x).contains(&handle.x) && (from.y..=to.y).contains(&handle.y)
            })
    }
}

/// Where marks are drawn. One that is drawn on several pages is there for each.
pub(crate) fn drawn_marks(pages: &[Page], wanted: &BTreeSet<MarkId>) -> Vec<Drawn> {
    let mut all: Vec<Drawn> = Vec::new();
    for (page, content) in pages.iter().enumerate() {
        let start = all.len();
        for instruction in &content.instructions {
            let Some(Element::Mark(mark)) = instruction.element else {
                continue;
            };
            let Some((from, to)) = extent(&instruction.shape).filter(|_| wanted.contains(&mark))
            else {
                continue;
            };
            let new = Drawn {
                mark,
                page,
                from,
                to,
                ends: None,
                bow: None,
            };
            match all[start..].iter_mut().find(|own| own.mark == mark) {
                Some(own) => {
                    own.from.x = own.from.x.min(from.x);
                    own.from.y = own.from.y.min(from.y);
                    own.to.x = own.to.x.max(to.x);
                    own.to.y = own.to.y.max(to.y);
                }
                None => all.push(new),
            }
        }
    }
    all
}

/// Where all these marks are.
pub(crate) fn all_drawn(pages: &[Page], wanted: &BTreeSet<MarkId>) -> Vec<Drawn> {
    let mut all = drawn_marks(pages, wanted);
    all.extend(drawn_lines(pages, wanted));
    all
}

/// The left and right ends of something that is drawn.
fn tips(shape: &Shape) -> Option<[Point; 2]> {
    if let Shape::Line { from, to, .. } = shape {
        return Some(if from.x <= to.x {
            [*from, *to]
        } else {
            [*to, *from]
        });
    }
    if let Shape::Fill(steps) = shape {
        let points = steps.iter().map(|step| match step {
            PathStep::Move(to) | PathStep::Line(to) | PathStep::Curve(.., to) => *to,
        });
        let left = points.clone().min_by_key(|point| point.x)?;
        return Some([left, points.max_by_key(|point| point.x)?]);
    }
    let (from, to) = extent(shape)?;
    let y = (from.y + to.y).scale(1, 2);
    Some([Point { x: from.x, y }, Point { x: to.x, y }])
}

/// Where lines are drawn. One that goes over several systems is there for each.
pub(crate) fn drawn_lines(pages: &[Page], wanted: &BTreeSet<MarkId>) -> Vec<Drawn> {
    /// Parts of one line in a system are never further apart than this.
    const APART: Length = Length::from_mm(4);
    let mut all: Vec<(Drawn, [Point; 2])> = Vec::new();
    for (page, content) in pages.iter().enumerate() {
        for instruction in &content.instructions {
            let Some(Element::Line(mark, _)) = instruction.element else {
                continue;
            };
            if !wanted.contains(&mark) {
                continue;
            }
            let Some(((from, to), tips)) = extent(&instruction.shape).zip(tips(&instruction.shape))
            else {
                continue;
            };
            let here = all.iter_mut().rev();
            let mut here = here.take_while(|(own, _)| own.page == page);
            let same = here.find(|(own, _)| {
                let gap = (from.y - own.to.y).max(own.from.y - to.y);
                own.mark == mark && gap <= APART
            });
            if let Some((own, ends)) = same {
                own.from.x = own.from.x.min(from.x);
                own.from.y = own.from.y.min(from.y);
                own.to.x = own.to.x.max(to.x);
                own.to.y = own.to.y.max(to.y);
                if tips[0].x < ends[0].x {
                    ends[0] = tips[0];
                }
                if tips[1].x > ends[1].x {
                    ends[1] = tips[1];
                }
            } else {
                let new = Drawn {
                    mark,
                    page,
                    from,
                    to,
                    ends: None,
                    bow: bow(&instruction.shape),
                };
                all.push((new, tips));
            }
        }
    }
    let marks: Vec<_> = all.iter().map(|(own, _)| own.mark).collect();
    let all = all
        .into_iter()
        .enumerate()
        .map(|(index, (own, [left, right]))| {
            let is_first = !marks[..index].contains(&own.mark);
            let is_last = !marks[index + 1..].contains(&own.mark);
            let ends = [is_first.then_some(left), is_last.then_some(right)];
            Drawn {
                ends: Some(ends),
                bow: own.bow.filter(|_| is_first && is_last),
                ..own
            }
        });
    all.collect()
}

/// The end of a selected line at a point, and whether it is the last one.
pub(crate) fn end_at(
    marks: &[Drawn],
    chosen: &BTreeSet<MarkId>,
    spot: Spot,
) -> Option<(MarkId, bool)> {
    let own = marks
        .iter()
        .filter(|own| own.page == spot.page && chosen.contains(&own.mark));
    let ends = own.flat_map(|own| {
        let ends = own.ends.into_iter().flatten().zip([false, true]);
        ends.filter_map(|(at, is_end)| {
            let (x, y) = ((at?.x - spot.at.x).abs(), (at?.y - spot.at.y).abs());
            (x.max(y) <= HANDLE * 2).then_some((x + y, (own.mark, is_end)))
        })
    });
    ends.min_by_key(|(distance, _)| *distance)
        .map(|(_, end)| end)
}

/// The grip of a selected slur at a point.
pub(crate) fn grip_at(
    marks: &[Drawn],
    chosen: &BTreeSet<MarkId>,
    spot: Spot,
) -> Option<(MarkId, Grip)> {
    let own = marks
        .iter()
        .filter(|own| own.page == spot.page && chosen.contains(&own.mark));
    let grips = own.flat_map(|own| own.grips().map(|(grip, at)| (own.mark, grip, at)));
    let near = grips.filter_map(|(mark, grip, at)| {
        let (x, y) = ((at.x - spot.at.x).abs(), (at.y - spot.at.y).abs());
        (x.max(y) <= HANDLE * 2).then_some((x + y, (mark, grip)))
    });
    near.min_by_key(|(distance, _)| *distance)
        .map(|(_, grip)| grip)
}

/// Where the staff and the moment of a place are, and how high a space is there.
pub(crate) fn home(document: &Document, pages: &[Page], at: Corner) -> Option<(Spot, Length)> {
    let room = Room::of(document, pages, Place::new(at.staff, at.measure, at.at))?;
    let at = Point {
        x: room.x_at(document, pages, at.at),
        y: room.top,
    };
    let page = room.page;
    Some((Spot { page, at }, room.space))
}

/// The selected lines, each with whether it is above the notes.
pub(crate) fn sides(marks: &[Drawn], chosen: &BTreeSet<MarkId>) -> Vec<(MarkId, bool)> {
    let mut all: Vec<(MarkId, bool)> = Vec::new();
    for own in marks.iter().filter(|own| chosen.contains(&own.mark)) {
        if all.iter().all(|(mark, _)| *mark != own.mark) {
            all.push((own.mark, own.is_above()));
        }
    }
    all
}

/// The mark at a point.
pub(crate) fn mark_at(marks: &[Drawn], spot: Spot) -> Option<MarkId> {
    let near = marks
        .iter()
        .filter_map(|own| Some((own.distance(spot)?, own.mark)));
    near.min().map(|(_, mark)| mark)
}

/// The corners of a box between two points, if they are on one page.
fn corners(one: Spot, other: Spot) -> Option<(Point, Point)> {
    let from = Point {
        x: one.at.x.min(other.at.x),
        y: one.at.y.min(other.at.y),
    };
    let to = Point {
        x: one.at.x.max(other.at.x),
        y: one.at.y.max(other.at.y),
    };
    (one.page == other.page).then_some((from, to))
}

/// The marks with their handles in a box.
pub(crate) fn marks_in(marks: &[Drawn], one: Spot, other: Spot) -> Vec<MarkId> {
    let Some(corners) = corners(one, other) else {
        return Vec::new();
    };
    let inside = marks.iter().filter(|own| own.is_in(one.page, corners));
    inside.map(|own| own.mark).collect()
}

/// The notes and rests in a box.
pub(crate) fn entries_in(
    document: &Document,
    pages: &[Page],
    one: Spot,
    other: Spot,
) -> Vec<EntryId> {
    let Some((from, to)) = corners(one, other) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for instruction in &pages[one.page].instructions {
        let Some(element @ (Element::Note(_) | Element::Entry(_))) = instruction.element else {
            continue;
        };
        let Some((left, right)) = bounds(&instruction.shape) else {
            continue;
        };
        let x = (left.x + right.x).scale(1, 2);
        let y = (left.y + right.y).scale(1, 2);
        if !(from.x..=to.x).contains(&x) || !(from.y..=to.y).contains(&y) {
            continue;
        }
        let entry = match element {
            Element::Note(note) => entry_of(document, note),
            Element::Entry(entry) => Some(entry),
            _ => None,
        };
        all.extend(entry.filter(|entry| !all.contains(entry)));
    }
    all
}

/// The beginning of a note or rest that is nearest to a point, on its staff.
pub(crate) fn nearest(document: &Document, pages: &[Page], spot: Spot) -> Option<Corner> {
    let room = Room::at(document, pages, spot)?;
    // People aim at the middle of a notehead.
    let x = spot.at.x - room.space.scale(59, 100);
    let moments = room.area.moments.iter();
    let near = moments.min_by_key(|(_, at)| (*at - x).abs());
    Some(Corner {
        staff: room.staff,
        measure: room.area.measure,
        at: near.map_or(Fraction::ZERO, |(at, _)| *at),
    })
}

/// The moment that is nearest to a point. Between two staves, that is on the
/// upper one for something below its staff, and otherwise on the lower one.
pub(crate) fn nearest_beside(pages: &[Page], spot: Spot, is_below: bool) -> Option<Corner> {
    let areas = pages.get(spot.page)?.measures.iter();
    let areas = areas.filter(|area| (area.top_left.x..area.bottom_right.x).contains(&spot.at.x));
    let staves = areas.flat_map(|area| area.staves.iter().map(move |staff| (area, staff)));
    let mut above = None;
    let mut below = None;
    let mut on = None;
    for own in staves {
        let (top, bottom) = (own.1.top, own.1.top + own.1.space * 4);
        if bottom < spot.at.y {
            if above.is_none_or(|(at, _)| bottom > at) {
                above = Some((bottom, own));
            }
        } else if top > spot.at.y {
            if below.is_none_or(|(at, _)| top < at) {
                below = Some((top, own));
            }
        } else {
            on = Some((top, own));
        }
    }
    let beside = if is_below {
        above.or(below)
    } else {
        below.or(above)
    };
    let (_, (area, staff)) = on.or(beside)?;
    let moments = area.moments.iter();
    let near = moments.min_by_key(|(_, at)| (*at - spot.at.x).abs());
    Some(Corner {
        staff: staff.staff,
        measure: area.measure,
        at: near.map_or(Fraction::ZERO, |(at, _)| *at),
    })
}

/// The moment that is nearest to a point, on its staff, with the end of the
/// measure among them.
pub(crate) fn nearest_end(document: &Document, pages: &[Page], spot: Spot) -> Option<Corner> {
    let room = Room::at(document, pages, spot)?;
    let mut at = Corner {
        staff: room.staff,
        measure: room.area.measure,
        at: Fraction::ZERO,
    };
    let end = end_of_measure(document, at)?;
    let moments = room.area.moments.iter().copied();
    let moments = moments.chain([(end.at, room.area.bottom_right.x)]);
    at.at = moments.min_by_key(|(_, x)| (*x - spot.at.x).abs())?.0;
    Some(at)
}

/// The end of the measure that a place is in.
pub(crate) fn end_of_measure(document: &Document, at: Corner) -> Option<Corner> {
    let mut found = document.pieces.iter();
    let length = found.find_map(|piece| {
        let index = piece.measure_index(at.measure)?;
        Some(piece.measure_length(index))
    });
    Some(Corner { at: length?, ..at })
}

/// Whether a point is above its staff, on it or below it.
pub(crate) fn side(document: &Document, pages: &[Page], spot: Spot) -> Ordering {
    let Some(room) = Room::at(document, pages, spot) else {
        return Ordering::Equal;
    };
    if spot.at.y < room.top {
        Ordering::Less
    } else if spot.at.y > room.bottom() {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// What someone does with the mouse in a tool with marks.
#[derive(Clone, Copy, Debug)]
pub(crate) enum MarkDrag {
    /// A box from one point to another.
    Box(Spot, Spot),
    /// A line that is being drawn.
    Stroke(Spot, Spot),
    /// Marks go to a note or rest.
    ToEntry(EntryId),
    /// Marks go to a moment.
    ToMoment(Corner),
    /// The selected marks go so far.
    Shifted(Offset),
    /// A slur gets another shape.
    Bow(usize, [Point; 4]),
}

/// What the tools with marks draw: handles, those that are selected, and what
/// dragging does.
pub(crate) fn of_marks(
    document: &Document,
    pages: &[Page],
    marks: &[Drawn],
    chosen: &BTreeSet<MarkId>,
    drags: &[MarkDrag],
) -> Vec<Ink> {
    let mut all = Vec::new();
    for (page, content) in pages.iter().enumerate() {
        for is_chosen in [false, true] {
            let own = marks
                .iter()
                .filter(|own| own.page == page && chosen.contains(&own.mark) == is_chosen);
            let mut ink = Ink {
                page,
                color: if is_chosen { SELECTED } else { SUGGESTED },
                areas: Vec::new(),
                instructions: Vec::new(),
            };
            for own in own {
                if is_chosen {
                    let handles = match own.ends {
                        Some(ends) => ends,
                        None => [own.handle(), None],
                    };
                    let handles = handles.into_iter().flatten();
                    let grips = own.grips().map(|(_, at)| at);
                    ink.areas.extend(handles.chain(grips).map(|at| {
                        let (x, y) = (at.x - HANDLE, at.y - HANDLE);
                        let (right, bottom) = (at.x + HANDLE, at.y + HANDLE);
                        (
                            Point { x, y },
                            Point {
                                x: right,
                                y: bottom,
                            },
                        )
                    }));
                    let drawn = content.instructions.iter().filter(|own_part| {
                        let element = own_part.element;
                        matches!(element, Some(Element::Mark(id) | Element::Line(id, _)) if id == own.mark)
                    });
                    ink.instructions.extend(drawn.cloned());
                    continue;
                }
                let Some(at) = own.handle() else {
                    continue;
                };
                let (left, right) = (at.x - HANDLE, at.x + HANDLE);
                let (top, bottom) = (at.y - HANDLE, at.y + HANDLE);
                let thickness = HANDLE.scale(1, 4);
                for (from, to) in [
                    ((left, top), (right, top)),
                    ((left, bottom), (right, bottom)),
                    ((left, top), (left, bottom)),
                    ((right, top), (right, bottom)),
                ] {
                    ink.instructions.push(line(from, to, thickness));
                }
            }
            if !ink.instructions.is_empty() {
                all.push(ink);
            }
        }
    }
    for drag in drags {
        if let MarkDrag::Shifted(by) = drag {
            let moved = all
                .iter()
                .filter(|ink| ink.color == SELECTED)
                .map(|ink| Ink {
                    page: ink.page,
                    color: SELECTED,
                    areas: Vec::new(),
                    instructions: ink
                        .instructions
                        .iter()
                        .map(|own| shifted(own, *by))
                        .collect(),
                });
            let moved: Vec<_> = moved.collect();
            all.extend(moved);
        }
        all.extend(of_drag(document, pages, *drag));
    }
    all
}

/// The same at another place.
fn shifted(own: &Instruction, by: Offset) -> Instruction {
    let to = |at: Point| Point {
        x: at.x + by.x,
        y: at.y + by.y,
    };
    let mut own = own.clone();
    match &mut own.shape {
        Shape::Line { from, to: end, .. } => (*from, *end) = (to(*from), to(*end)),
        Shape::Fill(steps) => {
            for step in steps {
                *step = match *step {
                    PathStep::Move(at) => PathStep::Move(to(at)),
                    PathStep::Line(at) => PathStep::Line(to(at)),
                    PathStep::Curve(first, second, at) => {
                        PathStep::Curve(to(first), to(second), to(at))
                    }
                };
            }
        }
        Shape::Glyphs(run) => {
            for glyph in &mut run.glyphs {
                glyph.at = to(glyph.at);
            }
        }
    }
    own
}

fn of_drag(document: &Document, pages: &[Page], drag: MarkDrag) -> Option<Ink> {
    match drag {
        MarkDrag::Box(one, other) => corners(one, other).map(|corners| Ink {
            page: one.page,
            color: CHOSEN,
            areas: vec![corners],
            instructions: Vec::new(),
        }),
        MarkDrag::Stroke(from, to) => (from.page == to.page).then(|| Ink {
            page: from.page,
            color: SELECTED,
            areas: Vec::new(),
            instructions: vec![line(
                (from.at.x, from.at.y),
                (to.at.x, to.at.y),
                HANDLE.scale(1, 3),
            )],
        }),
        MarkDrag::Shifted(_) => None,
        MarkDrag::Bow(page, bow) => {
            let parts = (0..8).map(|part| {
                let (from, to) = (on_curve(bow, part), on_curve(bow, part + 1));
                line((from.x, from.y), (to.x, to.y), HANDLE.scale(1, 3))
            });
            Some(Ink {
                page,
                color: SELECTED,
                areas: Vec::new(),
                instructions: parts.collect(),
            })
        }
        MarkDrag::ToEntry(entry) => selected(document, pages, Hit { entry, note: None }, SELECTED),
        MarkDrag::ToMoment(at) => {
            let place = Place::new(at.staff, at.measure, at.at);
            let room = Room::of(document, pages, place)?;
            // Moments are at the left of the notes, and people aim at the middle.
            let beside = match end_of_measure(document, at) {
                Some(end) if end.at == at.at => Length::ZERO,
                _ => room.space.scale(59, 100),
            };
            let x = room.x_at(document, pages, at.at) + beside;
            let (top, bottom) = (room.top - room.space, room.bottom() + room.space);
            Some(Ink {
                page: room.page,
                color: SELECTED,
                areas: Vec::new(),
                instructions: vec![room.stroke((x, top), (x, bottom))],
            })
        }
    }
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

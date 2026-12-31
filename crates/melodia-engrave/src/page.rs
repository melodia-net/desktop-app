//! Puts systems and texts on pages.

use std::ops::Range;

use melodia_model::{
    Document, Handle, Insert, Layout, Length, LineSide, Margins, Offset, PageFormat, PageHand,
    PageSide, PageText, Piece, TextLook,
};
use melodia_text::Font;

use crate::ink::{Ink, Profile, Rect, STAFF_HEIGHT, sp, text_box};
use crate::system::{Score, System};
use crate::{
    Instruction, MeasureArea, Point, StaffArea, crossing, directions, marks, strokes, words,
};

/// The sizes of the paper.
pub(crate) struct Paper<'a> {
    pub(crate) format: &'a PageFormat,
    first_number: i32,
    /// How much of the first and of the other pages is taken by texts at the
    /// bottom.
    footers: (Length, Length),
    /// The pages that stay empty after the music.
    blank_after: u16,
}

impl<'a> Paper<'a> {
    pub(crate) fn new(document: &Document, layout: &'a Layout) -> Self {
        let footer = |page| {
            if has_places(layout) {
                Length::ZERO
            } else {
                texts_height(document, layout, page, true)
            }
        };
        Self {
            format: &layout.page,
            first_number: layout.first_page_number,
            footers: (footer(1), footer(2)),
            blank_after: layout.blank_pages_after,
        }
    }

    fn number(&self, index: usize) -> i32 {
        let index = i32::try_from(index).unwrap_or(i32::MAX);
        self.first_number.saturating_add(index)
    }

    fn margins(&self, index: usize) -> Margins {
        margins(self.format, self.number(index), index)
    }

    /// The width between the margins.
    pub(crate) fn width(&self) -> Length {
        let margins = self.format.margins;
        self.format.width - margins.left - margins.right
    }

    /// The height between the margins, without the texts at the bottom.
    fn height(&self, index: usize) -> Length {
        let margins = self.margins(index);
        let (first, others) = self.footers;
        let footer = if index == 0 { first } else { others };
        let footer = if footer > Length::ZERO {
            footer + mm(4)
        } else {
            footer
        };
        self.format.height - margins.top - margins.bottom - footer
    }
}

/// The size of the music in a system. Music is laid out at full size, so its
/// room is larger than the page by as much as the music is smaller.
#[derive(Clone, Copy)]
pub(crate) struct Size(pub(crate) u16);

impl Size {
    /// A length in the music as it is on the paper.
    pub(crate) fn on_paper(self, length: Length) -> Length {
        length.scale(i32::from(self.0), 100)
    }

    /// A length on the paper as it is in the music.
    pub(crate) fn in_music(self, length: Length) -> Length {
        length.scale(100, i32::from(self.0.max(1)))
    }
}

/// A system that is ready to be put on a page. All lengths are on the paper.
pub(crate) struct Block {
    pub(crate) instructions: Vec<Instruction>,
    pub(crate) measures: Vec<MeasureArea>,
    pub(crate) indent: Length,
    /// How far it reaches above its first staff line.
    pub(crate) rise: Length,
    /// The distance from its first line to its last.
    pub(crate) height: Length,
    /// How far it reaches below its last staff line.
    pub(crate) fall: Length,
    /// The least distance from the last line of the system before.
    pub(crate) gap: Length,
    /// How much closer it can come where a page is full.
    pub(crate) slack: Length,
    /// A distance from there, or from the top margin, that was set by hand.
    pub(crate) fixed: Option<Length>,
    pub(crate) starts_page: bool,
    /// The pages that stay empty before it.
    pub(crate) blank_pages: u16,
}

/// A page with its systems and the space that is added between them.
pub(crate) struct Sheet {
    /// The systems on it.
    pub(crate) blocks: Range<usize>,
    first: Length,
    extra: Length,
    /// How much of the slack is given up, out of [`SQUEEZED`].
    squeeze: i32,
}

impl Sheet {
    /// A page without music, before the system with this number.
    fn blank(before: usize) -> Self {
        Self {
            blocks: before..before,
            first: Length::ZERO,
            extra: Length::ZERO,
            squeeze: 0,
        }
    }
}

/// All the slack of a full page.
const SQUEEZED: i32 = 1000;
/// What it costs to move systems closer than usual. As much as a page on which
/// systems are about 20 mm too far apart.
const CROWDED: i64 = 20_000;

impl Sheet {
    /// Where each of its systems goes on the page.
    pub(crate) fn places(&self, blocks: &[&Block], paper: &Paper<'_>, index: usize) -> Vec<Point> {
        let margins = paper.margins(index);
        let mut y = margins.top;
        let blocks = blocks[self.blocks.clone()].iter().enumerate();
        blocks
            .map(|(number, block)| {
                y += match block.fixed {
                    Some(distance) => distance,
                    None if number == 0 => self.first,
                    None => block.gap + self.extra - block.slack.scale(self.squeeze, SQUEEZED),
                };
                let x = margins.left + block.indent;
                let at = Point { x, y };
                y += block.height;
                at
            })
            .collect()
    }
}

/// Divides systems over pages so that all pages are about as full.
pub(crate) fn fill_pages(blocks: &[&Block], paper: &Paper<'_>, title_height: Length) -> Vec<Sheet> {
    // The title has air below it.
    let below_title = |block: &Block, index: usize| {
        if index == 0 && title_height > Length::ZERO {
            title_height + block.rise.max(mm(3)) + mm(5)
        } else {
            block.rise
        }
    };
    // What is left on a page, and how many distances share it.
    let room = |blocks: &[&Block], index: usize| {
        let mut used = Length::ZERO;
        let mut gaps = 0;
        let mut slack = Length::ZERO;
        for (number, block) in blocks.iter().enumerate() {
            used += match block.fixed {
                Some(distance) => distance,
                None if number == 0 => below_title(block, index),
                None => {
                    gaps += 1;
                    slack += block.slack;
                    block.gap
                }
            };
            used += block.height;
        }
        let fall = blocks
            .last()
            .map_or(Length::ZERO, |block| match block.fixed {
                // Whoever sets the places of systems lets what is below the last
                // staff reach into the margin.
                Some(_) => -mm(2),
                None => block.fall,
            });
        (paper.height(index) - used - fall, gaps, slack)
    };
    let count = blocks.len();
    // The least cost of everything from a system on, where its page ends. The
    // first page is the only one that differs from the others.
    let is_first_blank = blocks.first().is_some_and(|block| block.blank_pages > 0);
    let cost_of = |start: usize, end: usize, index: usize, rest: i64| {
        let (left, gaps, slack) = room(&blocks[start..end], index);
        if left < -slack && end > start + 1 {
            return None;
        }
        if left < Length::ZERO {
            // Mostly for scores whose own page breaks need it.
            let squeezed = i64::from((-left / gaps.max(1)).units() / 100);
            return Some(rest.saturating_add(CROWDED + squeezed * squeezed));
        }
        let share = i64::from((left.max(Length::ZERO) / gaps.max(1)).units() / 100);
        let cost = share * share;
        // White at the end of a part of the piece is less of a problem.
        let is_last = blocks.get(end).is_none_or(|next| next.starts_page);
        let cost = if is_last { cost / 8 } else { cost };
        Some(cost.saturating_add(rest))
    };
    let mut best: Vec<(i64, usize)> = vec![(0, count); count + 1];
    for start in (0..count).rev() {
        let index = usize::from(start > 0 || is_first_blank);
        let mut choice = (i64::MAX, start + 1);
        for (end, &(rest, _)) in best.iter().enumerate().skip(start + 1) {
            let Some(cost) = cost_of(start, end, index, rest) else {
                break;
            };
            if cost < choice.0 {
                choice = (cost, end);
            }
            if blocks.get(end).is_some_and(|next| next.starts_page) {
                break;
            }
        }
        best[start] = choice;
    }
    let mut sheets: Vec<Sheet> = Vec::new();
    let mut start = 0;
    while start < count {
        let end = best[start].1;
        let own = &blocks[start..end];
        sheets.extend((0..own[0].blank_pages).map(|_| Sheet::blank(start)));
        let index = sheets.len();
        let (left, gaps, slack) = room(own, index);
        let squeeze = if left < Length::ZERO && slack > Length::ZERO {
            let part = i64::from(-left.units()) * i64::from(SQUEEZED) / i64::from(slack.units());
            i32::try_from(part + 1).map_or(SQUEEZED, |part| part.min(SQUEEZED))
        } else {
            0
        };
        let mut extra = left.max(Length::ZERO) / gaps.max(1);
        // Systems that are too far apart no longer belong together.
        let most = mm(if end == count { 8 } else { 22 });
        if extra > most {
            extra = if end == count { mm(4) } else { most };
        }
        let first = own
            .first()
            .map_or(Length::ZERO, |block| below_title(block, index));
        sheets.push(Sheet {
            blocks: start..end,
            first,
            extra,
            squeeze,
        });
        start = end;
    }
    if sheets.is_empty() {
        sheets.push(Sheet::blank(0));
    }
    sheets.extend((0..paper.blank_after).map(|_| Sheet::blank(count)));
    sheets
}

/// The margins of a page of a layout, counted from 0.
#[must_use]
pub fn margins_of(layout: &Layout, page: usize) -> Margins {
    let index = i32::try_from(page).unwrap_or(i32::MAX);
    let number = layout.first_page_number.saturating_add(index);
    margins(&layout.page, number, page)
}

fn margins(format: &PageFormat, number: i32, index: usize) -> Margins {
    let is_left = number % 2 == 0;
    let mut margins = format
        .left_pages
        .filter(|_| is_left)
        .unwrap_or(format.margins);
    if index == 0
        && let Some(top) = format.first_page_top
    {
        margins.top = top;
    }
    margins
}

pub(crate) const fn mm(mm: i32) -> Length {
    Length::from_mm(mm)
}

/// Draws everything in a system, from the notes outwards.
pub(crate) fn draw_system<'a>(
    score: &Score<'a>,
    mut system: System<'a>,
    size: Size,
) -> (Block, Profile, Profile) {
    marks::draw(score, &mut system);
    let floating = directions::draw_on_staves(score, &mut system);
    directions::draw_above_system(score, &mut system);
    place_staves(score, &mut system, size);
    crossing::draw(score, &mut system);
    directions::draw_floating(&mut system, floating);
    strokes::draw_rolls(score, &mut system);
    score.draw_frame(&mut system);
    finish_system(score, system, size)
}

/// Gives each staff its height: the usual distance, or more where notes would
/// touch.
fn place_staves(score: &Score<'_>, system: &mut System<'_>, size: Size) {
    let piece = score.context.piece;
    let engraving = score.context.engraving();
    let settings = score.settings(system.measures.start);
    let lines = Rect::new(Length::ZERO, Length::ZERO, system.width, STAFF_HEIGHT);
    for staff in &mut system.staves {
        staff.block(lines);
    }
    for index in 1..system.staves.len() {
        let (before, own) = (&system.staves[index - 1], &system.staves[index]);
        let instrument = |id| piece.instrument_of(id).map(|instrument| instrument.id);
        let usual = if instrument(before.id) == instrument(own.id) {
            engraving.staff_distance
        } else {
            engraving.instrument_distance
        };
        let touching = Profile::touching(&before.below, &own.above) + engraving.clearance;
        let shared = crossing::room(score, system, index);
        let automatic = before.top + usual.max(touching).max(shared);
        let wanted = settings.and_then(|settings| settings.staves.get(&own.id)?.distance);
        system.staves[index].top = wanted.map_or(automatic, |wanted| size.in_music(wanted));
    }
}

/// Turns a system into a block, with the outlines of its top and bottom.
fn finish_system(score: &Score<'_>, system: System<'_>, size: Size) -> (Block, Profile, Profile) {
    let document = score.context.document;
    let layout = score.context.layout;
    let piece = score.context.piece;
    let height = system.staves.last().map_or(Length::ZERO, |staff| staff.top) + STAFF_HEIGHT;
    let mut measures = Vec::new();
    let staves = system.staves.iter().map(|staff| StaffArea {
        staff: staff.id,
        top: size.on_paper(staff.top),
        space: size.on_paper(sp(100)),
    });
    let staves: Vec<StaffArea> = staves.collect();
    let mut left = Length::ZERO;
    for (measure, &end) in system.measures.clone().zip(&system.ends) {
        let starts = &score.context.starts;
        let (start, next) = (starts[measure], starts.get(measure + 1));
        let columns = system.columns.iter();
        let own = columns.filter(|(time, _)| *time >= start && next.is_none_or(|next| time < next));
        measures.push(MeasureArea {
            piece: piece.id,
            measure: piece.measures[measure].id,
            index: measure,
            moments: own
                .map(|&(time, x)| (time - start, size.on_paper(x)))
                .collect(),
            top_left: Point {
                x: size.on_paper(left),
                y: Length::ZERO,
            },
            bottom_right: Point {
                x: size.on_paper(end),
                y: size.on_paper(height),
            },
            staves: staves.clone(),
        });
        left = end;
    }
    let mut above = Profile::new(true);
    let mut below = Profile::new(false);
    let mut ink = Ink::default();
    let count = system.staves.len();
    for (index, staff) in system.staves.into_iter().enumerate() {
        ink.append(staff.ink, Length::ZERO, staff.top);
        if index == 0 {
            above = staff.above;
        }
        if index + 1 == count {
            below = staff.below;
        }
    }
    ink.append(system.ink, Length::ZERO, Length::ZERO);
    for item in &mut ink.items {
        let Some(element) = item.element else {
            continue;
        };
        if let Some(Offset { x, y }) = document.adjustment(layout, element, Handle::Whole) {
            let moved = item.clone().moved(x, y);
            *item = moved;
        }
    }
    let rise = above.outermost().map_or(Length::ZERO, |top| -top);
    let fall = below
        .outermost()
        .map_or(Length::ZERO, |bottom| bottom - STAFF_HEIGHT);
    let items = ink.items.into_iter();
    let block = Block {
        instructions: items.map(|item| item.scaled(size.0)).collect(),
        measures,
        indent: Length::ZERO,
        rise: size.on_paper(rise.max(Length::ZERO)),
        height: size.on_paper(height),
        fall: size.on_paper(fall.max(Length::ZERO)),
        gap: Length::ZERO,
        slack: Length::ZERO,
        fixed: None,
        starts_page: false,
        blank_pages: 0,
    };
    (block, above, below)
}

fn fill_in(document: &Document, layout: &Layout, insert: Insert, page: (i32, usize)) -> String {
    let info = document.pieces.first().map(|piece: &Piece| &piece.info);
    let text = |text: fn(&melodia_model::PieceInfo) -> &String| {
        info.map(|info| text(info).clone()).unwrap_or_default()
    };
    match insert {
        Insert::Title => text(|info| &info.title),
        Insert::Subtitle => text(|info| &info.subtitle),
        Insert::Composer => text(|info| &info.composer),
        Insert::Arranger => text(|info| &info.arranger),
        Insert::Lyricist => text(|info| &info.lyricist),
        Insert::Copyright => text(|info| &info.copyright),
        Insert::PageNumber => page.0.to_string(),
        Insert::PageCount => page.1.to_string(),
        Insert::LayoutName => layout.name.to_plain(),
        Insert::FileName => document.surroundings.file_name.clone(),
        Insert::Date => document.surroundings.date.clone(),
        Insert::Time => document.surroundings.time.clone(),
    }
}

fn text_look(document: &Document, layout: &Layout, text: &PageText) -> TextLook {
    let mut look = document.styles.texts.page(text.kind).clone();
    if !look.fixed_size {
        look.size = look.size.scale(i32::from(layout.page.size), 100);
    }
    look
}

/// How much of a page the texts at the top or bottom take, inside the margins.
/// Whether systems were given their places by hand or by Finale. Those take texts
/// at the foot of the page into account, or are meant to overlap them.
fn has_places(layout: &Layout) -> bool {
    let systems = layout.pieces.values().flat_map(|own| own.systems.values());
    systems.into_iter().any(|own| own.distance.is_some())
}

pub(crate) fn texts_height(
    document: &Document,
    layout: &Layout,
    page: u32,
    bottom: bool,
) -> Length {
    let texts = layout.texts.iter().filter(|text| {
        let inwards = if bottom {
            -text.offset.y
        } else {
            text.offset.y
        };
        text.first_page <= page
            && text.last_page.is_none_or(|last| last >= page)
            && text.bottom == bottom
            && !text.from_edge
            && inwards >= Length::ZERO
    });
    texts
        .filter_map(|text| {
            let look = text_look(document, layout, text);
            let page = (layout.first_page_number, 1);
            let lines = words::lines(&text.text, &look, |insert| {
                fill_in(document, layout, insert, page)
            });
            if lines.iter().all(Vec::is_empty) {
                return None;
            }
            let height: Length = lines.iter().map(|line| words::line_height(line)).sum();
            Some(text.offset.y.abs() + height)
        })
        .max()
        .unwrap_or_default()
}

/// Where a text is held on a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPlace {
    /// Its top, or its bottom if it is at the bottom of the page. Across, the
    /// point of it that `side` says.
    pub at: Point,
    /// Whether it goes to the right of that point, to both sides or to the left.
    pub side: LineSide,
    /// The look of its letters where the text says nothing else.
    pub look: TextLook,
}

/// Where a text of a layout is held on a page, counted from 0, whatever it says.
#[must_use]
pub fn text_place(document: &Document, layout: &Layout, text: &PageText, page: usize) -> TextPlace {
    let look = text_look(document, layout, text);
    let (at, side) = place_of(&Paper::new(document, layout), text, page);
    TextPlace { at, side, look }
}

fn place_of(paper: &Paper<'_>, text: &PageText, index: usize) -> (Point, LineSide) {
    let (width, height) = (paper.format.width, paper.format.height);
    let margins = if text.from_edge {
        Margins::all(Length::ZERO)
    } else {
        paper.margins(index)
    };
    let is_left_page = paper.number(index) % 2 == 0;
    let (x, side) = match text.side {
        PageSide::Centre => {
            let inner = width - margins.left - margins.right;
            (margins.left + inner / 2, LineSide::Centre)
        }
        PageSide::Inside if is_left_page => (width - margins.right, LineSide::Right),
        PageSide::Outside if !is_left_page => (width - margins.right, LineSide::Right),
        PageSide::Right => (width - margins.right, LineSide::Right),
        _ => (margins.left, LineSide::Left),
    };
    let y = if text.bottom {
        height - margins.bottom
    } else {
        margins.top
    };
    let at = Point {
        x: x + text.offset.x,
        y: y + text.offset.y,
    };
    (at, side)
}

pub(crate) fn draw_page_text(
    document: &Document,
    layout: &Layout,
    text: &PageText,
    paper: &Paper<'_>,
    (index, count): (usize, usize),
    ink: &mut Ink,
) {
    let on = u32::try_from(index + 1).unwrap_or(u32::MAX);
    if on < text.first_page || text.last_page.is_some_and(|last| on > last) {
        return;
    }
    let number = paper.number(index);
    let hand = if number % 2 == 0 {
        PageHand::Left
    } else {
        PageHand::Right
    };
    if text.only_on.is_some_and(|only| only != hand) {
        return;
    }
    let look = text_look(document, layout, text);
    let mut lines = words::lines(&text.text, &look, |insert| {
        fill_in(document, layout, insert, (number, count))
    });
    while lines.last().is_some_and(Vec::is_empty) {
        lines.pop();
    }
    let (place, at_side) = place_of(paper, text, index);
    let spacing = i32::from(text.line_spacing.unwrap_or(100));
    let height_of = |line: &Vec<_>| words::line_height(line).scale(spacing, 100);
    let heights: Vec<Length> = lines.iter().map(height_of).collect();
    let widths: Vec<Length> = lines.iter().map(|line| text_box(line).width()).collect();
    let widest = widths.iter().copied().max().unwrap_or_default();
    let mut y = place.y;
    if text.bottom {
        y -= heights.iter().copied().sum::<Length>();
    }
    let element = Some(melodia_model::Element::Mark(text.id));
    for ((line, line_height), width_of_line) in lines.iter().zip(heights).zip(widths) {
        // The block as a whole is on its side of the page.
        let own = if text.lines.is_some() {
            widest
        } else {
            width_of_line
        };
        let rest = own - width_of_line;
        let in_block = match text.lines {
            None | Some(LineSide::Left) => Length::ZERO,
            Some(LineSide::Centre) => rest / 2,
            Some(LineSide::Right) => rest,
        };
        let x = match at_side {
            LineSide::Left => place.x,
            LineSide::Centre => place.x - own / 2,
            LineSide::Right => place.x - own,
        };
        let ascent = line.iter().map(|run| {
            let font = Font::get(run.font);
            run.size
                .scale(font.ascent().min(font.units_per_em()), font.units_per_em())
        });
        let baseline = y + ascent.max().unwrap_or_default();
        let at = Point {
            x: x + in_block,
            y: baseline,
        };
        ink.text(element, line, at);
        y += line_height;
    }
}

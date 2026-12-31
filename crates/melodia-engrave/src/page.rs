//! Puts systems and texts on pages.

use melodia_model::{
    Document, Handle, Insert, Layout, Length, Margins, Offset, PageFormat, PageHand, PageSide,
    PageText, Piece, SystemStart, TextLook,
};
use melodia_text::Font;

use crate::bar::Context;
use crate::ink::{Ink, Profile, Rect, STAFF_HEIGHT, sp, text_box, with_music_font};
use crate::system::{Score, System};
use crate::{
    Instruction, MeasureArea, Page, Point, StaffArea, crossing, directions, marks, strokes, words,
};

/// Lays out the full score of a document.
#[must_use]
pub fn layout(document: &Document) -> Vec<Page> {
    document
        .score()
        .map(|score| layout_of(document, score))
        .unwrap_or_default()
}

/// Lays out one of the layouts of a document: the score or a linked part.
#[must_use]
pub fn layout_of(document: &Document, layout: &Layout) -> Vec<Page> {
    with_music_font(&document.styles.music_font, || pages_of(document, layout))
}

fn pages_of(document: &Document, layout: &Layout) -> Vec<Page> {
    let paper = Paper {
        format: &layout.page,
        first_number: layout.first_page_number,
        footers: if has_places(layout) {
            (Length::ZERO, Length::ZERO)
        } else {
            (
                texts_height(document, layout, 1, true),
                texts_height(document, layout, 2, true),
            )
        },
    };
    let mut blocks = Vec::new();
    for piece in &document.pieces {
        let chosen = layout.pieces.get(&piece.id);
        if chosen.is_some_and(|chosen| chosen.excluded) || piece.measures.is_empty() {
            continue;
        }
        let score = Score::new(Context::new(document, piece, layout));
        if !score.context.staves.is_empty() {
            add_piece(&score, &paper, &mut blocks);
        }
    }
    let title_height = texts_height(document, layout, 1, false);
    let sheets = fill_pages(blocks, &paper, title_height);
    let count = sheets.len();
    let mut pages: Vec<Page> = Vec::with_capacity(count);
    for (index, sheet) in sheets.into_iter().enumerate() {
        let (mut instructions, measures) = sheet.finish(&paper, index);
        let mut ink = Ink::default();
        for text in &layout.texts {
            draw_page_text(document, layout, text, &paper, (index, count), &mut ink);
        }
        instructions.extend(ink.items);
        pages.push(Page {
            width: layout.page.width,
            height: layout.page.height,
            instructions,
            measures,
        });
    }
    pages
}

/// The sizes of the paper.
struct Paper<'a> {
    format: &'a PageFormat,
    first_number: i32,
    /// How much of the first and of the other pages is taken by texts at the
    /// bottom.
    footers: (Length, Length),
}

impl Paper<'_> {
    fn number(&self, index: usize) -> i32 {
        let index = i32::try_from(index).unwrap_or(i32::MAX);
        self.first_number.saturating_add(index)
    }

    fn margins(&self, index: usize) -> Margins {
        let is_left = self.number(index) % 2 == 0;
        let usual = self.format.margins;
        let mut margins = self.format.left_pages.filter(|_| is_left).unwrap_or(usual);
        if index == 0
            && let Some(top) = self.format.first_page_top
        {
            margins.top = top;
        }
        margins
    }

    /// The width between the margins.
    fn width(&self) -> Length {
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
    fn in_music(self, length: Length) -> Length {
        length.scale(100, i32::from(self.0.max(1)))
    }
}

/// A system that is ready to be put on a page. All lengths are on the paper.
pub(crate) struct Block {
    pub(crate) instructions: Vec<Instruction>,
    pub(crate) measures: Vec<MeasureArea>,
    indent: Length,
    /// How far it reaches above its first staff line.
    pub(crate) rise: Length,
    /// The distance from its first line to its last.
    pub(crate) height: Length,
    /// How far it reaches below its last staff line.
    pub(crate) fall: Length,
    /// The least distance from the last line of the system before.
    gap: Length,
    /// How much closer it can come where a page is full.
    slack: Length,
    /// A distance from there, or from the top margin, that was set by hand.
    fixed: Option<Length>,
    starts_page: bool,
}

/// A page with its systems and the space that is added between them.
struct Sheet {
    blocks: Vec<Block>,
    first: Length,
    extra: Length,
    /// How much of the slack is given up, out of [`SQUEEZED`].
    squeeze: i32,
}

/// All the slack of a full page.
const SQUEEZED: i32 = 1000;
/// What it costs to move systems closer than usual. As much as a page on which
/// systems are about 20 mm too far apart.
const CROWDED: i64 = 20_000;

impl Sheet {
    fn finish(self, paper: &Paper<'_>, index: usize) -> (Vec<Instruction>, Vec<MeasureArea>) {
        let margins = paper.margins(index);
        let mut instructions = Vec::new();
        let mut measures = Vec::new();
        let mut y = margins.top;
        for (number, block) in self.blocks.into_iter().enumerate() {
            y += match block.fixed {
                Some(distance) => distance,
                None if number == 0 => self.first,
                None => block.gap + self.extra - block.slack.scale(self.squeeze, SQUEEZED),
            };
            let x = margins.left + block.indent;
            let items = block.instructions.into_iter();
            instructions.extend(items.map(|item| item.moved(x, y)));
            let areas = block.measures.into_iter();
            measures.extend(areas.map(|area| area.moved(x, y)));
            y += block.height;
        }
        (instructions, measures)
    }
}

/// Divides systems over pages so that all pages are about as full.
fn fill_pages(blocks: Vec<Block>, paper: &Paper<'_>, title_height: Length) -> Vec<Sheet> {
    // The title has air below it.
    let below_title = |block: &Block, index: usize| {
        if index == 0 && title_height > Length::ZERO {
            title_height + block.rise.max(mm(3)) + mm(5)
        } else {
            block.rise
        }
    };
    // What is left on a page, and how many distances share it.
    let room = |blocks: &[Block], index: usize| {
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
        let index = usize::from(start > 0);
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
    let mut blocks: std::collections::VecDeque<Block> = blocks.into();
    let mut start = 0;
    while start < count {
        let end = best[start].1;
        let own: Vec<Block> = blocks.drain(..end - start).collect();
        let index = sheets.len();
        let (left, gaps, slack) = room(&own, index);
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
            blocks: own,
            first,
            extra,
            squeeze,
        });
        start = end;
    }
    if sheets.is_empty() {
        sheets.push(Sheet {
            blocks: Vec::new(),
            first: Length::ZERO,
            extra: Length::ZERO,
            squeeze: 0,
        });
    }
    sheets
}

const fn mm(mm: i32) -> Length {
    Length::from_mm(mm)
}

fn add_piece(score: &Score<'_>, paper: &Paper<'_>, blocks: &mut Vec<Block>) {
    let engraving = score.context.engraving();
    let size = Size(paper.format.size);
    let first_indent = score
        .indent(true)
        .max(size.in_music(paper.format.first_indent));
    let indent = score.indent(false);
    let width = size.in_music(paper.width()).max(sp(1000));
    let lines = score.lines((width - first_indent, width - indent));
    let mut before: Option<Profile> = None;
    for measures in lines {
        let first = measures.start;
        let settings = score.settings(first);
        let own_size = settings.and_then(|own| own.size);
        let size = own_size.map_or(size, |own| {
            Size(u16::try_from(u32::from(size.0) * u32::from(own) / 100).unwrap_or(size.0))
        });
        let usual = if first == 0 { first_indent } else { indent };
        let hand_set = |indent: Option<Length>| indent.map(|indent| size.in_music(indent));
        let left = hand_set(settings.and_then(|own| own.indent_left)).unwrap_or(usual);
        let right = hand_set(settings.and_then(|own| own.indent_right)).unwrap_or_default();
        let width = size.in_music(paper.width()) - left - right;
        let system = score.system(measures, width.max(sp(1000)));
        let (mut block, above, below) = draw_system(score, system, size);
        block.indent = size.on_paper(left);
        let touching = before.map_or(Length::ZERO, |before| Profile::touching(&before, &above));
        let clear = touching + engraving.clearance * 3;
        block.gap = size.on_paper(clear.max(engraving.system_gap));
        let least = size.on_paper((touching + engraving.clearance).max(engraving.system_gap / 2));
        block.slack = (block.gap - least).max(Length::ZERO);
        if first == 0 && !blocks.is_empty() {
            block.gap += mm(12);
        }
        block.fixed = settings.and_then(|own| own.distance);
        block.starts_page = first > 0 && settings.is_some_and(|own| own.start == SystemStart::Page);
        blocks.push(block);
        before = Some(below);
    }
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

fn texts_height(document: &Document, layout: &Layout, page: u32, bottom: bool) -> Length {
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

fn draw_page_text(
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
    let (width, height) = (paper.format.width, paper.format.height);
    let margins = if text.from_edge {
        Margins::all(Length::ZERO)
    } else {
        paper.margins(index)
    };
    let is_left_page = hand == PageHand::Left;
    let side = match text.side {
        PageSide::Inside if is_left_page => PageSide::Right,
        PageSide::Outside if !is_left_page => PageSide::Right,
        PageSide::Inside | PageSide::Outside => PageSide::Left,
        side => side,
    };
    let heights: Vec<Length> = lines.iter().map(|line| words::line_height(line)).collect();
    let mut y = text.offset.y;
    y += if text.bottom {
        height - margins.bottom - heights.iter().copied().sum::<Length>()
    } else {
        margins.top
    };
    let element = Some(melodia_model::Element::Mark(text.id));
    for (line, line_height) in lines.iter().zip(heights) {
        let own = text_box(line).width();
        let x = match side {
            PageSide::Right => width - margins.right - own,
            PageSide::Centre => {
                let inner = width - margins.left - margins.right;
                margins.left + (inner - own) / 2
            }
            _ => margins.left,
        };
        let ascent = line.iter().map(|run| {
            let font = Font::get(run.font);
            run.size
                .scale(font.ascent().min(font.units_per_em()), font.units_per_em())
        });
        let baseline = y + ascent.max().unwrap_or_default();
        let at = Point {
            x: x + text.offset.x,
            y: baseline,
        };
        ink.text(element, line, at);
        y += line_height;
    }
}

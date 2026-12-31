//! Lays out a document, and later only what changed in it.

use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

use melodia_model::{
    Document, Ending, Layout, Length, MarkId, MeasureId, Piece, PieceId, StaffId, SystemStart,
};

use crate::bar::{Context, StaffState};
use crate::ink::{Ink, Profile, sp, with_music_font};
use crate::lyrics::FirstWords;
use crate::page::{Block, Paper, Size, draw_page_text, draw_system, fill_pages, mm, texts_height};
use crate::rests::Joined;
use crate::system::{Fit, Score};
use crate::{Page, Point};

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
    Layouter::new(document, layout).pages
}

/// What is different from the last time that a document was laid out.
#[derive(Clone, Copy, Debug)]
pub enum Changed<'a> {
    /// Anything, such as the styles, the page, the staves or the list of
    /// measures.
    Everything,
    /// Only what is in these measures: notes, marks and lyrics, and lines that
    /// start or end there. Lines that were added or removed are found without
    /// help.
    Measures(&'a BTreeSet<MeasureId>),
}

/// Keeps the pages of a layout up to date while its document is edited.
///
/// The pages are always the same as [`layout_of`] would make. Only the systems
/// with a change are drawn again.
#[derive(Default)]
pub struct Layouter {
    pages: Vec<Page>,
    /// What is on each page, to see whether it is still the same.
    contents: Vec<Contents>,
    pieces: Vec<Known>,
    /// Counts the systems that were drawn.
    drawn: u64,
}

/// The number of pages, and the systems of one with their places.
type Contents = (usize, Vec<(u64, Point)>);

/// What is known about a piece from the last time.
pub(crate) struct Known<S = Drawn> {
    pub(crate) piece: PieceId,
    staves: Vec<StaffId>,
    measures: Vec<Measure>,
    /// The staves with lyrics.
    sung: HashSet<StaffId>,
    /// The words that get a number when lines are numbered.
    first_words: FirstWords,
    pub(crate) spans: HashSet<Span>,
    pub(crate) systems: Vec<S>,
}

/// The measures from the first to the last end of a line, or from a syllable to
/// the next.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Span {
    line: Option<MarkId>,
    pub(crate) from: usize,
    pub(crate) to: usize,
}

/// What is known about a measure.
#[derive(Clone)]
pub(crate) struct Measure {
    id: MeasureId,
    start: melodia_model::Fraction,
    ending: Option<Ending>,
    states: Vec<StaffState>,
    joined: Joined,
    fit: Fit,
}

/// A system as it was drawn.
pub(crate) struct Drawn {
    number: u64,
    measures: Range<usize>,
    width: Length,
    block: Block,
    above: Profile,
    below: Profile,
}

impl Layouter {
    /// Lays out one of the layouts of a document.
    #[must_use]
    pub fn new(document: &Document, layout: &Layout) -> Self {
        let mut layouter = Self::default();
        layouter.update(document, layout, Changed::Everything);
        layouter
    }

    /// The pages as they are now.
    #[must_use]
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// The systems of all pieces, in reading order.
    pub(crate) fn into_blocks(self) -> Vec<Block> {
        let systems = self.pieces.into_iter().flat_map(|known| known.systems);
        systems.map(|system| system.block).collect()
    }

    /// Lays out what changed since the last time. It has to be the same layout
    /// of the same document. Returns the places of the pages that are new or
    /// different.
    pub fn update(
        &mut self,
        document: &Document,
        layout: &Layout,
        changed: Changed<'_>,
    ) -> Vec<usize> {
        with_music_font(&document.styles.music_font, || {
            self.follow(document, layout, changed)
        })
    }

    fn follow(&mut self, document: &Document, layout: &Layout, changed: Changed<'_>) -> Vec<usize> {
        let paper = Paper::new(document, layout);
        let mut known = std::mem::take(&mut self.pieces);
        if matches!(changed, Changed::Everything) {
            known.clear();
            self.contents.clear();
        }
        for piece in &document.pieces {
            let chosen = layout.pieces.get(&piece.id);
            if chosen.is_some_and(|chosen| chosen.excluded) || piece.measures.is_empty() {
                continue;
            }
            let score = Score::new(Context::new(document, piece, layout));
            if score.context.staves.is_empty() {
                continue;
            }
            let before = known.iter().position(|known| known.piece == piece.id);
            let before = before.map(|index| known.swap_remove(index));
            let piece = self.lay_out(&score, &paper, before, changed);
            self.pieces.push(piece);
        }
        self.make_pages(document, layout, &paper)
    }

    /// Lays out a piece, with the help of what is known about it.
    fn lay_out(
        &mut self,
        score: &Score<'_>,
        paper: &Paper<'_>,
        before: Option<Known>,
        changed: Changed<'_>,
    ) -> Known {
        let (mut known, is_old) = Known::follow(score, before, changed, |index| score.fit(index));
        let mut systems = std::mem::take(&mut known.systems);

        let fits: Vec<Fit> = known.measures.iter().map(|own| own.fit).collect();
        let lines = Lines::new(score, paper);
        let rows = score.lines(&fits, lines.widths());
        systems.retain(|system| is_old[system.measures.clone()].iter().all(|&old| old));
        let mut systems = systems.into_iter().peekable();
        let systems = rows.into_iter().map(|row| {
            let (size, left, width) = lines.place(score, row.start);
            while systems
                .next_if(|old| old.measures.start < row.start)
                .is_some()
            {}
            let same = |old: &Drawn| old.measures == row && old.width == width;
            systems.next_if(same).unwrap_or_else(|| {
                let system = score.system(row.clone(), width);
                let (mut block, above, below) = draw_system(score, system, size);
                block.indent = size.on_paper(left);
                self.drawn += 1;
                Drawn {
                    number: self.drawn,
                    measures: row,
                    width,
                    block,
                    above,
                    below,
                }
            })
        });
        let mut systems: Vec<Drawn> = systems.collect();
        lines.set_distances(score, &mut systems, self.pieces.is_empty());
        Known { systems, ..known }
    }

    /// Puts all systems on pages. Pages that stay the same are kept.
    fn make_pages(
        &mut self,
        document: &Document,
        layout: &Layout,
        paper: &Paper<'_>,
    ) -> Vec<usize> {
        let systems = self.pieces.iter().flat_map(|known| &known.systems);
        let (numbers, blocks): (Vec<u64>, Vec<&Block>) =
            systems.map(|system| (system.number, &system.block)).unzip();
        let title_height = texts_height(document, layout, 1, false);
        let sheets = fill_pages(&blocks, paper, title_height);
        let count = sheets.len();
        self.pages.truncate(count);
        self.contents.truncate(count);
        let mut changed = Vec::new();
        for (index, sheet) in sheets.into_iter().enumerate() {
            let places = sheet.places(&blocks, paper, index);
            let numbers = numbers[sheet.blocks.clone()].iter().copied();
            let contents: Contents = (count, numbers.zip(places.iter().copied()).collect());
            if self.contents.get(index) == Some(&contents) {
                continue;
            }
            let mut ink = Ink::default();
            let mut measures = Vec::new();
            for (block, at) in blocks[sheet.blocks].iter().zip(places) {
                let items = block.instructions.iter().cloned();
                ink.items.extend(items.map(|item| item.moved(at.x, at.y)));
                let areas = block.measures.iter().cloned();
                measures.extend(areas.map(|area| area.moved(at.x, at.y)));
            }
            for text in &layout.texts {
                draw_page_text(document, layout, text, paper, (index, count), &mut ink);
            }
            let page = Page {
                width: layout.page.width,
                height: layout.page.height,
                instructions: ink.items,
                measures,
            };
            changed.push(index);
            if index < self.contents.len() {
                self.contents[index] = contents;
            } else {
                self.contents.push(contents);
            }
            if index < self.pages.len() {
                self.pages[index] = page;
            } else {
                self.pages.push(page);
            }
        }
        changed
    }
}

impl<S> Known<S> {
    /// What is known about a piece now, and which of its measures look the same
    /// as before. The systems are still the old ones.
    pub(crate) fn follow(
        score: &Score<'_>,
        before: Option<Self>,
        changed: Changed<'_>,
        fit: impl Fn(usize) -> Fit,
    ) -> (Self, Vec<bool>) {
        let piece = score.context.piece;
        let sung: HashSet<StaffId> = score.context.song.keys().copied().collect();
        let spans = spans(score);
        let before = before.filter(|before| before.fits(score, &sung));
        let is_old = match (&before, changed) {
            (Some(before), Changed::Measures(changed)) => before.untouched(score, &spans, changed),
            _ => vec![false; piece.measures.len()],
        };
        let (old, systems) =
            before.map_or_else(Default::default, |known| (known.measures, known.systems));
        let measures = piece.measures.iter().enumerate();
        let measures = measures
            .map(|(index, own)| match old.get(index) {
                Some(old) if is_old[index] => old.clone(),
                _ => Measure {
                    id: own.id,
                    start: score.context.starts[index],
                    ending: own.ending.clone(),
                    states: score.states[index].clone(),
                    joined: score.joined[index],
                    fit: fit(index),
                },
            })
            .collect();
        let known = Self {
            piece: piece.id,
            staves: score.context.staves.clone(),
            measures,
            sung,
            first_words: score.context.first_words.clone(),
            spans,
            systems,
        };
        (known, is_old)
    }

    /// Whether the piece still has the same measures and staves, so that this
    /// can be of use.
    fn fits(&self, score: &Score<'_>, sung: &HashSet<StaffId>) -> bool {
        let Piece { measures, .. } = score.context.piece;
        let mut both = self
            .measures
            .iter()
            .zip(measures)
            .zip(&score.context.starts);
        self.staves == score.context.staves
            && self.sung == *sung
            && self.measures.len() == measures.len()
            && both.all(|((old, new), start)| {
                old.id == new.id && old.start == *start && old.ending == new.ending
            })
    }

    /// Which measures look the same as before.
    fn untouched(
        &self,
        score: &Score<'_>,
        spans: &HashSet<Span>,
        changed: &BTreeSet<MeasureId>,
    ) -> Vec<bool> {
        let count = self.measures.len();
        let mut touched: Vec<bool> = self
            .measures
            .iter()
            .enumerate()
            .map(|(index, old)| {
                changed.contains(&old.id)
                    || old.states != score.states[index]
                    || old.joined != score.joined[index]
            })
            .collect();
        for span in self.spans.symmetric_difference(spans) {
            if span.line.is_some() {
                touched[span.from] = true;
                touched[span.to] = true;
            }
        }
        let first_words = &score.context.first_words;
        for (measure, ..) in self.first_words.symmetric_difference(first_words) {
            touched[*measure] = true;
        }
        // What is drawn along a line depends on both of its ends.
        let direct = touched.clone();
        let mut spread = |from: usize, to: usize| {
            if direct[from..=to].contains(&true) {
                touched[from..=to].fill(true);
            }
        };
        for span in self.spans.union(spans) {
            spread(span.from, span.to);
        }
        // Ties, barlines and signatures reach into the measures beside.
        (0..count)
            .map(|index| {
                let near = index.saturating_sub(1)..(index + 2).min(count);
                !touched[near].contains(&true)
            })
            .collect()
    }
}

/// The measures that lines and lyrics go through.
fn spans(score: &Score<'_>) -> HashSet<Span> {
    let starts = &score.context.starts;
    let last = score.context.piece.measures.len() - 1;
    let measure = |at| {
        let after = starts.partition_point(|&start| start <= at);
        after.saturating_sub(1).min(last)
    };
    let lines = score.context.lines.iter();
    let lines = lines.map(|placed| (Some(placed.line.id), (placed.start, placed.end)));
    let sung = score.context.song.values().flatten();
    lines
        .chain(sung.map(|sung| (None, sung.span())))
        .map(|(line, (from, to))| Span {
            line,
            from: measure(from.min(to)),
            to: measure(from.max(to)),
        })
        .collect()
}

/// The usual places of the systems of a piece on the paper.
struct Lines {
    size: Size,
    width: Length,
    first_indent: Length,
    indent: Length,
}

impl Lines {
    fn new(score: &Score<'_>, paper: &Paper<'_>) -> Self {
        let size = Size(paper.format.size);
        Self {
            size,
            width: paper.width(),
            first_indent: score
                .indent(true)
                .max(size.in_music(paper.format.first_indent)),
            indent: score.indent(false),
        }
    }

    /// How wide the staves are in the first system and in the others.
    fn widths(&self) -> (Length, Length) {
        let width = self.size.in_music(self.width).max(sp(1000));
        (width - self.first_indent, width - self.indent)
    }

    /// The size, the indent and the width of the system that starts at a
    /// measure.
    fn place(&self, score: &Score<'_>, first: usize) -> (Size, Length, Length) {
        let settings = score.settings(first);
        let own_size = settings.and_then(|own| own.size);
        let usual = u32::from(self.size.0);
        let size = own_size.map_or(self.size, |own| {
            Size(u16::try_from(usual * u32::from(own) / 100).unwrap_or(self.size.0))
        });
        let indent = if first == 0 {
            self.first_indent
        } else {
            self.indent
        };
        let hand_set = |indent: Option<Length>| indent.map(|indent| size.in_music(indent));
        let left = hand_set(settings.and_then(|own| own.indent_left)).unwrap_or(indent);
        let right = hand_set(settings.and_then(|own| own.indent_right)).unwrap_or_default();
        let width = size.in_music(self.width) - left - right;
        (size, left, width.max(sp(1000)))
    }

    /// Finds how close each system can come to the one before.
    fn set_distances(&self, score: &Score<'_>, systems: &mut [Drawn], is_first_piece: bool) {
        let engraving = score.context.engraving();
        for index in 0..systems.len() {
            let first = systems[index].measures.start;
            let (size, _, _) = self.place(score, first);
            let touching = index.checked_sub(1).map_or(Length::ZERO, |before| {
                Profile::touching(&systems[before].below, &systems[index].above)
            });
            let clear = touching + engraving.clearance * 3;
            let closest = (touching + engraving.clearance).max(engraving.system_gap / 2);
            let settings = score.settings(first);
            let block = &mut systems[index].block;
            block.gap = size.on_paper(clear.max(engraving.system_gap));
            block.slack = (block.gap - size.on_paper(closest)).max(Length::ZERO);
            if first == 0 && !is_first_piece {
                block.gap += mm(12);
            }
            block.fixed = settings.and_then(|own| own.distance);
            let starts_page = settings.is_some_and(|own| own.start == SystemStart::Page);
            block.blank_pages = settings.map_or(0, |own| own.blank_pages);
            block.starts_page =
                (first > 0 || !is_first_piece) && (starts_page || block.blank_pages > 0);
        }
    }
}

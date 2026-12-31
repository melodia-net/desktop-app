//! Music line by line, for putting into other documents: a whole score, or an
//! excerpt of a few measures.

use std::ops::Range;

use melodia_model::{Document, Layout, Length, MeasureId, PieceId, StaffId};

use crate::bar::Context;
use crate::crop::{Cropped, frame};
use crate::ink::{Rect, sp, with_music_font};
use crate::layouter::Layouter;
use crate::page::{Block, Paper, Size, draw_system};
use crate::system::{Fit, Score};
use crate::{Instruction, Page};

/// A few measures of a piece, and what to show at their edges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Excerpt {
    /// The piece.
    pub piece: PieceId,
    /// The first measure.
    pub first: MeasureId,
    /// The last measure, which is part of it.
    pub last: MeasureId,
    /// The staves, from the top. All that the layout shows when there are none.
    pub staves: Vec<StaffId>,
    /// Shows the time signature at the start.
    pub time: bool,
    /// Shows the barline at the end. A repeat is always shown.
    pub barline: bool,
    /// Shows the names of the instruments.
    pub names: bool,
    /// Shows the measure number at the start of each line.
    pub numbers: bool,
}

/// What a [`Score`] shows of a piece, when that is not all.
#[derive(Clone, Debug)]
pub(crate) struct Cut {
    pub(crate) measures: Range<usize>,
    pub(crate) time: bool,
    pub(crate) barline: bool,
    pub(crate) names: bool,
    pub(crate) numbers: bool,
}

/// Lays out a few measures of a document, in the size and at most in the width
/// that a layout gives them. Every line is a page of its own.
///
/// Each page is cut down to the music with a margin around it, and all are
/// equally wide, so that the staves stand below each other when the left edges
/// do. [`Cropped::at`] tells how far that edge is from the edge of the paper. A
/// measure that is not there gives no pages.
#[must_use]
pub fn excerpt(
    document: &Document,
    layout: &Layout,
    excerpt: &Excerpt,
    margin: Length,
) -> Vec<Cropped> {
    let blocks = with_music_font(&document.styles.music_font, || {
        draw_excerpt(document, layout, excerpt)
    });
    frame_all(blocks.unwrap_or_default(), layout, margin)
}

/// The lines of a layout, just as they are on its pages but without the texts
/// of the pages. They are cut like those of an [`excerpt`].
#[must_use]
pub fn lines_of(document: &Document, layout: &Layout, margin: Length) -> Vec<Cropped> {
    let blocks = Layouter::new(document, layout).into_blocks();
    frame_all(blocks, layout, margin)
}

fn draw_excerpt(document: &Document, layout: &Layout, excerpt: &Excerpt) -> Option<Vec<Block>> {
    let piece = document.piece(excerpt.piece)?;
    let first = piece.measure_index(excerpt.first)?;
    let last = piece.measure_index(excerpt.last)?;
    let measures = first.min(last)..first.max(last) + 1;

    // What was set for the lines and pages of the layout does not fit here.
    let mut layout = layout.clone();
    layout.join_rests = None;
    let own = layout.pieces.entry(piece.id).or_default();
    if !excerpt.staves.is_empty() {
        own.staves = Some(excerpt.staves.clone());
    }
    let score = Score::new(Context::new(document, piece, &layout));
    if score.context.staves.is_empty() {
        return None;
    }
    let score = score.endless().cut(Cut {
        measures: measures.clone(),
        time: excerpt.time,
        barline: excerpt.barline,
        names: excerpt.names,
        numbers: excerpt.numbers,
    });

    let size = Size(layout.page.size);
    let width = size.in_music(Paper::new(document, &layout).width());
    let indents = (score.indent(true), score.indent(false));
    let room = |indent| (width - indent).max(sp(1000));
    let widths = (room(indents.0), room(indents.1));
    let fits: Vec<Fit> = measures.map(|index| score.fit(index)).collect();
    let rows = score.lines(&fits, widths);
    let blocks = rows.into_iter().enumerate().map(|(number, row)| {
        let (indent, width) = if number == 0 {
            (indents.0, widths.0)
        } else {
            (indents.1, widths.1)
        };
        let (mut block, _, _) = draw_system(&score, score.system(row, width), size);
        block.indent = size.on_paper(indent);
        block
    });
    Some(blocks.collect())
}

/// Turns each block into a page that is just large enough.
fn frame_all(blocks: Vec<Block>, layout: &Layout, margin: Length) -> Vec<Cropped> {
    let left = layout.page.margins.left;
    let pages = blocks.into_iter().map(|block| {
        let x = left + block.indent;
        let items = block.instructions.into_iter();
        let areas = block.measures.into_iter();
        Page {
            width: Length::ZERO,
            height: Length::ZERO,
            instructions: items.map(|item| item.moved(x, Length::ZERO)).collect(),
            measures: areas.map(|area| area.moved(x, Length::ZERO)).collect(),
        }
    });
    let pages: Vec<(Page, Rect)> = pages
        .filter_map(|page| {
            let drawn = page.instructions.iter().filter_map(Instruction::area);
            let drawn = drawn.reduce(Rect::union)?;
            Some((page, drawn))
        })
        .collect();
    let left = pages.iter().map(|(_, drawn)| drawn.left).min();
    let right = pages.iter().map(|(_, drawn)| drawn.right).max();
    let (left, right) = (left.unwrap_or_default(), right.unwrap_or_default());
    let framed = pages.into_iter().map(|(page, drawn)| {
        let area = Rect::new(
            left - margin,
            drawn.top - margin,
            right + margin,
            drawn.bottom + margin,
        );
        frame(&page, area)
    });
    framed.collect()
}

/// Puts lines of music below each other as one page, with white between them.
/// Nothing comes of no lines.
#[must_use]
pub fn stacked(lines: Vec<Cropped>, gap: Length) -> Option<Page> {
    let mut lines = lines.into_iter().map(|line| line.page);
    let mut whole = lines.next()?;
    for line in lines {
        let top = whole.height + gap;
        whole.width = whole.width.max(line.width);
        whole.height = top + line.height;
        let items = line.instructions.into_iter();
        let areas = line.measures.into_iter();
        whole
            .instructions
            .extend(items.map(|item| item.moved(Length::ZERO, top)));
        whole
            .measures
            .extend(areas.map(|area| area.moved(Length::ZERO, top)));
    }
    Some(whole)
}

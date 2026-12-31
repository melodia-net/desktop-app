//! A score as one endless system, for working on it without page breaks.

use melodia_model::{Document, Layout, Length};

use crate::bar::Context;
use crate::ink::sp;
use crate::page::{Block, Size, draw_system};
use crate::system::Score;
use crate::{Instruction, MeasureArea, Page, PathStep, Point, Shape};

/// White around the music, and between two pieces.
const MARGIN: Length = Length::from_mm(12);
/// A strip ends at the first barline after this.
const STRIP: Length = Length::from_mm(250);

/// Lays out the full score of a document as strips.
#[must_use]
pub fn strips(document: &Document) -> Vec<Page> {
    document
        .score()
        .map(|score| strips_of(document, score))
        .unwrap_or_default()
}

/// Lays out one of the layouts of a document with every piece on one line, one
/// after the other.
///
/// The line is cut into strips of equal height that touch, so that a program
/// can draw only those that can be seen. What reaches over a cut is in both
/// strips, and each strip should show only what is inside of it.
#[must_use]
pub fn strips_of(document: &Document, layout: &Layout) -> Vec<Page> {
    let size = Size(layout.page.size);
    let mut blocks: Vec<(Block, Length)> = Vec::new();
    for piece in &document.pieces {
        let chosen = layout.pieces.get(&piece.id);
        if chosen.is_some_and(|chosen| chosen.excluded) || piece.measures.is_empty() {
            continue;
        }
        let score = Score::new(Context::new(document, piece, layout)).endless();
        if score.context.staves.is_empty() {
            continue;
        }
        let indent = size.on_paper(score.indent(true).max(sp(120)));
        let (block, _, _) = draw_system(&score, score.whole(), size);
        blocks.push((block, indent));
    }
    let highest = |of: fn(&Block) -> Length| blocks.iter().map(|(block, _)| of(block)).max();
    let rise = highest(|block| block.rise).unwrap_or_default();
    let depth = highest(|block| block.height + block.fall).unwrap_or_default();
    let top = MARGIN + rise;
    let height = top + depth + MARGIN;

    let mut strips = Vec::new();
    for (block, indent) in blocks {
        cut(block, MARGIN + indent, (top, height), &mut strips);
    }
    strips
}

/// Cuts a system at barlines.
fn cut(block: Block, left: Length, (top, height): (Length, Length), strips: &mut Vec<Page>) {
    let end = block
        .measures
        .last()
        .map_or(left, |last| last.bottom_right.x + left);
    let mut ends = Vec::new();
    let mut start = Length::ZERO;
    for area in &block.measures {
        let right = area.bottom_right.x + left;
        // What is left at the end should not be a sliver.
        if right - start >= STRIP && end - right >= STRIP / 4 {
            ends.push(right);
            start = right;
        }
    }
    ends.push(end + MARGIN);

    let first = strips.len();
    let mut start = Length::ZERO;
    for &end in &ends {
        strips.push(Page {
            width: end - start,
            height,
            instructions: Vec::new(),
            measures: Vec::new(),
        });
        start = end;
    }
    let edge = |index: usize| index.checked_sub(1).map_or(Length::ZERO, |last| ends[last]);
    let last = ends.len() - 1;
    let find = |x: Length| ends.partition_point(|&end| end <= x).min(last);
    for item in block.instructions {
        let item = item.moved(left, top);
        let (from, to) = item.reach();
        for index in find(from)..=find(to) {
            let part = item.clone().moved(-edge(index), Length::ZERO);
            let part = part.within(ends[index] - edge(index));
            strips[first + index].instructions.push(part);
        }
    }
    for area in block.measures {
        let place = |point: Point, start: Length| Point {
            x: point.x + left - start,
            y: point.y + top,
        };
        let start = edge(find(area.top_left.x + left));
        let moments = area.moments.iter();
        strips[first + find(area.top_left.x + left)]
            .measures
            .push(MeasureArea {
                moments: moments.map(|&(time, x)| (time, x + left - start)).collect(),
                top_left: place(area.top_left, start),
                bottom_right: place(area.bottom_right, start),
                ..area
            });
    }
}

impl Instruction {
    /// How far it reaches to the left and to the right, at the most.
    fn reach(&self) -> (Length, Length) {
        let mut xs: Vec<Length> = Vec::new();
        match &self.shape {
            Shape::Line {
                from,
                to,
                thickness,
            } => {
                let half = *thickness / 2;
                xs.extend([from.x.min(to.x) - half, from.x.max(to.x) + half]);
            }
            Shape::Fill(steps) => {
                for step in steps {
                    match step {
                        PathStep::Move(to) | PathStep::Line(to) => xs.push(to.x),
                        // A curve stays between its points.
                        PathStep::Curve(a, b, to) => xs.extend([a.x, b.x, to.x]),
                    }
                }
            }
            Shape::Glyphs(run) => {
                let glyphs = run.glyphs.iter();
                xs.extend(glyphs.flat_map(|glyph| {
                    // Wide enough for any letter and for most symbols.
                    [glyph.at.x - run.size / 2, glyph.at.x + run.size * 2]
                }));
            }
        }
        let ends = (xs.iter().min(), xs.iter().max());
        match ends {
            (Some(&from), Some(&to)) => (from, to),
            _ => (Length::ZERO, Length::ZERO),
        }
    }

    /// Ends level lines at the edges of a strip. Staff lines would be as long
    /// as the piece.
    fn within(mut self, width: Length) -> Self {
        if let Shape::Line { from, to, .. } = &mut self.shape
            && from.y == to.y
        {
            for point in [from, to] {
                point.x = point.x.max(Length::ZERO).min(width);
            }
        }
        self
    }
}

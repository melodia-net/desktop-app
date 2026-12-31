//! A score as one endless system, for working on it without page breaks.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use melodia_model::{Document, Fraction, Layout, Length};

use crate::bar::Context;
use crate::directions::Floating;
use crate::ink::{sp, with_music_font};
use crate::layouter::{Changed, Known, Span};
use crate::page::{Block, Size, draw_staves, join_staves};
use crate::rests::Joined;
use crate::system::{Fit, Score, System};
use crate::{Instruction, Page, PathStep, Point, Shape};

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
    StripLayouter::new(document, layout).strips
}

/// Keeps the strips of a layout up to date while its document is edited, as
/// [`Layouter`](crate::Layouter) does with pages.
///
/// The strips are always the same as [`strips_of`] would make.
#[derive(Default)]
pub struct StripLayouter {
    strips: Vec<Page>,
    /// What is on each strip, to see whether it is still the same.
    contents: Vec<Contents>,
    pieces: Vec<Known<Part>>,
    /// Counts the parts that were drawn.
    drawn: u64,
}

/// The size of a strip, and the parts that reach into it with their places.
#[derive(PartialEq)]
struct Contents {
    width: Length,
    height: Length,
    parts: Vec<(u64, Point)>,
}

/// A part of the line that nothing reaches out of, so that it can be drawn by
/// itself.
struct Part {
    number: u64,
    measures: Range<usize>,
    block: Block,
    /// How far its drawing reaches to the left and to the right.
    reach: (Length, Length),
    /// The distances between its staves if it were alone.
    wanted: Vec<Length>,
    /// The distances that it was drawn with.
    given: Vec<Length>,
}

/// A part ends at the first measure with a number of which this is a factor,
/// unless something goes on there. So a change moves no other ends.
const PART: usize = 8;

impl StripLayouter {
    /// Lays out one of the layouts of a document.
    #[must_use]
    pub fn new(document: &Document, layout: &Layout) -> Self {
        let mut layouter = Self::default();
        layouter.update(document, layout, Changed::Everything);
        layouter
    }

    /// The strips as they are now.
    #[must_use]
    pub fn strips(&self) -> &[Page] {
        &self.strips
    }

    /// Lays out what changed since the last time. It has to be the same layout
    /// of the same document. Returns the places of the strips that are new or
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
        let size = Size(layout.page.size);
        let mut known = std::mem::take(&mut self.pieces);
        if matches!(changed, Changed::Everything) {
            known.clear();
            self.contents.clear();
            self.strips.clear();
        }
        let mut indents = Vec::new();
        for piece in &document.pieces {
            let chosen = layout.pieces.get(&piece.id);
            if chosen.is_some_and(|chosen| chosen.excluded) || piece.measures.is_empty() {
                continue;
            }
            let score = Score::new(Context::new(document, piece, layout)).endless();
            if score.context.staves.is_empty() {
                continue;
            }
            let before = known.iter().position(|known| known.piece == piece.id);
            let before = before.map(|index| known.swap_remove(index));
            let piece = lay_out(&score, size, before, changed, &mut self.drawn);
            indents.push(size.on_paper(score.indent(true).max(sp(120))));
            self.pieces.push(piece);
        }
        self.cut_lines(&indents)
    }

    /// Puts the parts of each piece on a line, and cuts the lines. Strips that
    /// stay the same are kept.
    fn cut_lines(&mut self, indents: &[Length]) -> Vec<usize> {
        let blocks = || {
            let parts = self.pieces.iter().flat_map(|piece| &piece.systems);
            parts.map(|part| &part.block)
        };
        let rise = blocks().map(|block| block.rise).max().unwrap_or_default();
        let depth = blocks().map(|block| block.height + block.fall).max();
        let top = MARGIN + rise;
        let height = top + depth.unwrap_or_default() + MARGIN;

        let mut old = std::mem::take(&mut self.strips).into_iter();
        let mut known = std::mem::take(&mut self.contents).into_iter();
        let mut changed = Vec::new();
        for (piece, indent) in self.pieces.iter().zip(indents) {
            // Where each part starts.
            let mut left = MARGIN + *indent;
            let parts: Vec<(&Part, Length)> = piece
                .systems
                .iter()
                .map(|part| {
                    let own = left;
                    let end = part.block.measures.last();
                    left += end.map_or(Length::ZERO, |last| last.bottom_right.x);
                    (part, own)
                })
                .collect();
            let mut start = Length::ZERO;
            let ends = cuts(&parts, left);
            for (index, &end) in ends.iter().enumerate() {
                let is_last = index + 1 == ends.len();
                let reaches = |&&(part, left): &&(&Part, Length)| {
                    (is_last || left + part.reach.0 < end) && left + part.reach.1 >= start
                };
                let own: Vec<(&Part, Length)> = parts.iter().filter(reaches).copied().collect();
                let at = |x: Length| Point {
                    x: x - start,
                    y: top,
                };
                let contents = Contents {
                    width: end - start,
                    height,
                    parts: own
                        .iter()
                        .map(|&(part, left)| (part.number, at(left)))
                        .collect(),
                };
                let before = old
                    .next()
                    .filter(|_| known.next().as_ref() == Some(&contents));
                let strip = before.unwrap_or_else(|| {
                    changed.push(self.strips.len());
                    let parts = own.iter().map(|&(part, left)| (part, at(left)));
                    draw_strip(parts, (end - start, height), is_last)
                });
                self.strips.push(strip);
                self.contents.push(contents);
                start = end;
            }
        }
        changed
    }
}

/// Where the strips of a line end: at barlines, and the last one after the music.
fn cuts(parts: &[(&Part, Length)], end: Length) -> Vec<Length> {
    let mut ends = Vec::new();
    let mut start = Length::ZERO;
    for (part, left) in parts {
        for area in &part.block.measures {
            let right = area.bottom_right.x + *left;
            // What is left at the end should not be a sliver.
            if right - start >= STRIP && end - right >= STRIP / 4 {
                ends.push(right);
                start = right;
            }
        }
    }
    ends.push(end + MARGIN);
    ends
}

/// Draws what the parts of a line have inside of a strip.
fn draw_strip<'a>(
    parts: impl Iterator<Item = (&'a Part, Point)>,
    (width, height): (Length, Length),
    is_last: bool,
) -> Page {
    let mut strip = Page {
        width,
        height,
        instructions: Vec::new(),
        measures: Vec::new(),
    };
    // Staff lines go on from part to part.
    let mut staff_lines: HashMap<(Length, Length), usize> = HashMap::new();
    for (part, at) in parts {
        for item in &part.block.instructions {
            let (from, to) = item.reach();
            if at.x + to < Length::ZERO || (at.x + from >= width && !is_last) {
                continue;
            }
            let item = item.clone().moved(at.x, at.y).within(width);
            if let (
                None,
                Shape::Line {
                    from,
                    to,
                    thickness,
                },
            ) = (item.element, &item.shape)
                && from.y == to.y
            {
                let place = (from.y, *thickness);
                if let Some(&before) = staff_lines.get(&place)
                    && let Shape::Line { to: end, .. } = &mut strip.instructions[before].shape
                    && from.x <= end.x
                {
                    end.x = end.x.max(to.x);
                    continue;
                }
                staff_lines.insert(place, strip.instructions.len());
            }
            strip.instructions.push(item);
        }
        let areas = part.block.measures.iter();
        let inside = areas.filter(|area| {
            let left = area.top_left.x + at.x;
            left >= Length::ZERO && (left < width || is_last)
        });
        let inside = inside.map(|area| area.clone().moved(at.x, at.y));
        strip.measures.extend(inside);
    }
    strip
}

/// Lays out a piece, with the help of what is known about it.
fn lay_out(
    score: &Score<'_>,
    size: Size,
    before: Option<Known<Part>>,
    changed: Changed<'_>,
    count: &mut u64,
) -> Known<Part> {
    // Nobody asks how measures would fit on lines.
    let (mut known, is_old) = Known::follow(score, before, changed, |_| Fit::default());
    let mut old = std::mem::take(&mut known.systems).into_iter().peekable();
    let is_kept = |part: &Part| is_old[part.measures.clone()].iter().all(|&old| old);
    let mut parts: Vec<(Range<usize>, Option<Part>)> = ranges(score, &known.spans)
        .into_iter()
        .map(|range| {
            while old
                .next_if(|part| part.measures.start < range.start)
                .is_some()
            {}
            let own = old.next_if(|part| part.measures == range);
            (range, own.filter(is_kept))
        })
        .collect();
    // All parts have the distances that the widest of each needs.
    let mut drawn = Vec::new();
    for (index, (range, part)) in parts.iter().enumerate() {
        if part.is_none() {
            drawn.push((index, Drawing::new(score, range.clone(), size)));
        }
    }
    let kept = parts.iter().filter_map(|(_, part)| part.as_ref());
    let wanted = kept.map(|part| &part.wanted);
    let wanted = wanted.chain(drawn.iter().map(|(_, own)| &own.wanted));
    let widest = |a: Vec<Length>, b: &Vec<Length>| {
        let both = a.iter().zip(b);
        both.map(|(&a, &b)| a.max(b)).collect()
    };
    let none = vec![Length::ZERO; score.context.staves.len() - 1];
    let given = wanted.fold(none, widest);
    for (index, (range, part)) in parts.iter_mut().enumerate() {
        if part.as_ref().is_some_and(|part| part.given != given) {
            *part = None;
            drawn.push((index, Drawing::new(score, range.clone(), size)));
        }
    }
    for (index, drawing) in drawn {
        *count += 1;
        let part = drawing.finish(score, &given, size, *count);
        parts[index].1 = Some(part);
    }
    known.systems = parts.into_iter().filter_map(|(_, part)| part).collect();
    known
}

/// A part whose staves do not have their places yet.
struct Drawing<'a> {
    system: System<'a>,
    floating: Vec<Floating>,
    wanted: Vec<Length>,
}

impl<'a> Drawing<'a> {
    fn new(score: &Score<'a>, measures: Range<usize>, size: Size) -> Self {
        let mut system = score.part(measures);
        let floating = draw_staves(score, &mut system, size);
        let tops: Vec<Length> = system.staves.iter().map(|staff| staff.top).collect();
        Self {
            system,
            floating,
            wanted: tops.windows(2).map(|pair| pair[1] - pair[0]).collect(),
        }
    }

    fn finish(mut self, score: &Score<'a>, given: &[Length], size: Size, number: u64) -> Part {
        let mut top = Length::ZERO;
        for (staff, &distance) in self.system.staves[1..].iter_mut().zip(given) {
            top += distance;
            staff.top = top;
        }
        let measures = self.system.measures.clone();
        let (block, _, _) = join_staves(score, self.system, self.floating, size);
        let reaches = block.instructions.iter().map(Instruction::reach);
        let reach = reaches.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        Part {
            number,
            measures,
            block,
            reach: reach.unwrap_or_default(),
            wanted: self.wanted,
            given: given.to_vec(),
        }
    }
}

/// Divides a piece where nothing goes on from one measure to the next.
fn ranges(score: &Score<'_>, spans: &HashSet<Span>) -> Vec<Range<usize>> {
    let measures = &score.context.piece.measures;
    let count = measures.len();
    let mut goes_on = vec![false; count + 1];
    let mut hold = |from: usize, to: usize| goes_on[from + 1..=to.min(count - 1)].fill(true);
    for span in spans {
        if span.from < span.to {
            hold(span.from, span.to);
        }
    }
    for (index, measure) in measures.iter().enumerate() {
        if let Some(ending) = &measure.ending
            && ending.measures > 1
            && index + 1 < count
        {
            hold(index, index + usize::from(ending.measures) - 1);
        }
    }
    let tied = |index: usize| {
        let chords = score.bar(index).staves.iter().flat_map(|own| &own.chords);
        let mut first = chords.filter(|chord| chord.at == Fraction::ZERO);
        first.any(|chord| {
            let mut heads = chord.heads.iter();
            heads.any(|head| score.context.tied.contains_key(&head.note.id))
        })
    };
    let mut result = Vec::new();
    let mut start = 0;
    for index in (PART..count).step_by(PART) {
        if !goes_on[index] && score.joined[index] != Joined::Within && !tied(index) {
            result.push(start..index);
            start = index;
        }
    }
    result.push(start..count);
    result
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

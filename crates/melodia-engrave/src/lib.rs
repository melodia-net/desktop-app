//! Turns a score into pages of drawing instructions: spacing, beams, stems,
//! slurs, collisions, systems and pages.
//!
//! Layout uses whole-number [`Length`]s throughout, so the same score gives the
//! same pages on every platform. Screen, print, PDF and images all draw the
//! same instructions.
//!
//! The way from a score to a page:
//!
//! 1. `bar` finds the stems, beams, accidentals and dots of each measure.
//! 2. `spacing` decides how far notes are apart and which measures share a
//!    line.
//! 3. `system` puts a line of measures on its staves, and `marks` and `curve`
//!    add everything around the notes.
//! 4. `page` puts the systems and the texts on pages.
//!
//! Everything is laid out at full size, with 24 EVPU between two staff lines,
//! and only scaled when it goes on the page.

mod bar;
mod beam;
mod booklet;
mod chord;
mod crop;
mod crossing;
mod curve;
mod directions;
mod excerpt;
mod harmony;
mod ink;
mod layouter;
mod lyrics;
mod marks;
mod page;
mod quick;
mod rests;
mod signature;
mod spacing;
mod strip;
mod strokes;
mod system;
#[cfg(test)]
mod tests;
mod words;

use melodia_model::{Element, Fraction, Length, MeasureId, PieceId, StaffId};
pub use melodia_text::{FontId, GlyphId};

pub use booklet::booklet;
pub use crop::Cropped;
pub use excerpt::{Excerpt, excerpt, lines_of, stacked};
pub use layouter::{Changed, Layouter, layout, layout_of};

pub use page::{TextPlace, margins_of, text_place};
pub use strip::{strips, strips_of};

/// A laid-out page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Width of the paper.
    pub width: Length,
    /// Height of the paper.
    pub height: Length,
    /// What to draw, from back to front.
    pub instructions: Vec<Instruction>,
    /// Where each measure is, in reading order.
    pub measures: Vec<MeasureArea>,
}

/// One thing to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    /// What it belongs to, for selecting and moving it.
    pub element: Option<Element>,
    /// What it looks like.
    pub shape: Shape,
}

/// The look of an [`Instruction`]. Everything is black.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A straight line with square ends that stop exactly at its points.
    Line {
        /// Where the line starts.
        from: Point,
        /// Where the line ends.
        to: Point,
        /// Full width of the stroke, centred on the line.
        thickness: Length,
    },
    /// A closed shape, such as a beam or a slur.
    Fill(Vec<PathStep>),
    /// Music symbols or text.
    Glyphs(GlyphRun),
}

/// One step along the outline of a shape. The last point joins the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStep {
    /// Starts at a point.
    Move(Point),
    /// A straight line to a point.
    Line(Point),
    /// A cubic curve with its two controls and its end.
    Curve(Point, Point, Point),
}

/// Glyphs of one font in one size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphRun {
    /// The font.
    pub font: FontId,
    /// The size of the font.
    pub size: Length,
    /// The glyphs with their places.
    pub glyphs: Vec<PlacedGlyph>,
    /// The text that the glyphs stand for, so that it can be searched and
    /// copied.
    pub text: String,
}

/// A glyph with its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedGlyph {
    /// The number of the glyph in its font.
    pub id: GlyphId,
    /// Where its origin is: on the baseline, at its left.
    pub at: Point,
    /// The byte of the text at which its characters start.
    pub cluster: u32,
}

/// A position measured from the top left corner of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    /// Distance from the left edge.
    pub x: Length,
    /// Distance from the top edge.
    pub y: Length,
}

/// The part of a page that a measure takes up, from the top line of the first
/// staff to the bottom line of the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeasureArea {
    /// The piece.
    pub piece: PieceId,
    /// The measure.
    pub measure: MeasureId,
    /// Its index in the piece.
    pub index: usize,
    /// The top left corner.
    pub top_left: Point,
    /// The bottom right corner.
    pub bottom_right: Point,
    /// Where notes and rests start: the time from the start of the measure and
    /// the left edge of the notes, in order. A measure of nothing but a
    /// centred rest has none.
    pub moments: Vec<(Fraction, Length)>,
    /// The staves that are shown, from the top.
    pub staves: Vec<StaffArea>,
}

impl MeasureArea {
    fn moved(mut self, x: Length, y: Length) -> Self {
        for corner in [&mut self.top_left, &mut self.bottom_right] {
            corner.x += x;
            corner.y += y;
        }
        for (_, moment) in &mut self.moments {
            *moment += x;
        }
        for staff in &mut self.staves {
            staff.top += y;
        }
        self
    }
}

/// Where a staff is on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaffArea {
    /// The staff.
    pub staff: StaffId,
    /// The height of its top line.
    pub top: Length,
    /// The distance from one line to the next.
    pub space: Length,
}

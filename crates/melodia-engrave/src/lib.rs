//! Turns a score into pages of drawing instructions: spacing, beams, stems,
//! slurs, collisions, systems and pages.
//!
//! Layout uses whole-number [`Length`]s throughout, so the same score gives the
//! same pages on every platform. Screen, print, PDF and images all draw the
//! same instructions.

use melodia_model::{Document, Length};

/// The distance between two staff lines.
const STAFF_SPACE: Length = Length::from_evpu(24);
const STAFF_LINE_THICKNESS: Length = Length::from_evpu(3);

/// A laid-out page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Width of the paper.
    pub width: Length,
    /// Height of the paper.
    pub height: Length,
    /// What to draw, from back to front.
    pub instructions: Vec<Instruction>,
}

/// One thing to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Instruction {
    /// A straight line with square ends that stop exactly at its points.
    Line {
        /// Where the line starts.
        from: Point,
        /// Where the line ends.
        to: Point,
        /// Full width of the stroke, centred on the line.
        thickness: Length,
    },
}

/// A position measured from the top left corner of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    /// Distance from the left edge.
    pub x: Length,
    /// Distance from the top edge.
    pub y: Length,
}

/// Lays out a document.
#[must_use]
pub fn layout(document: &Document) -> Vec<Page> {
    let page = &document.page;
    let instructions = document
        .staves
        .iter()
        .flat_map(|staff| {
            (0..5).map(move |line| {
                let y = page.margin + staff.top + STAFF_SPACE * line;
                Instruction::Line {
                    from: Point { x: page.margin, y },
                    to: Point {
                        x: page.width - page.margin,
                        y,
                    },
                    thickness: STAFF_LINE_THICKNESS,
                }
            })
        })
        .collect();
    vec![Page {
        width: page.width,
        height: page.height,
        instructions,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_staff_has_five_evenly_spaced_lines_between_the_margins() {
        let document = Document::default();
        let pages = layout(&document);

        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].instructions.len(), 5);
        for (index, instruction) in (0..).zip(&pages[0].instructions) {
            let Instruction::Line { from, to, .. } = instruction;
            assert_eq!(from.x, document.page.margin);
            assert_eq!(to.x, document.page.width - document.page.margin);
            assert_eq!(from.y, document.page.margin + STAFF_SPACE * index);
            assert_eq!(to.y, from.y);
        }
    }
}

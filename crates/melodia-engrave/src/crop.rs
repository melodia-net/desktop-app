//! Pages without the white around the music, for putting into other documents.

use melodia_model::Length;
use melodia_text::Font;

use crate::ink::{Rect, glyph_box};
use crate::{Instruction, Page, PathStep, Point, Shape};

/// A page that was cut down to what is drawn on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cropped {
    /// What is left of the page.
    pub page: Page,
    /// Where its top left corner was on the whole page.
    pub at: Point,
}

impl Page {
    /// Cuts the page down to what is drawn on it, with a margin around it as far
    /// as the page reaches. An empty page gives nothing.
    #[must_use]
    pub fn cropped(&self, margin: Length) -> Option<Cropped> {
        let drawn = self.instructions.iter().filter_map(Instruction::area);
        let drawn = drawn.reduce(Rect::union)?;
        let area = Rect::new(
            (drawn.left - margin).max(Length::ZERO),
            (drawn.top - margin).max(Length::ZERO),
            (drawn.right + margin).min(self.width),
            (drawn.bottom + margin).min(self.height),
        );
        (area.left < area.right && area.top < area.bottom).then(|| frame(self, area))
    }
}

/// The part of a page inside an area.
pub(crate) fn frame(page: &Page, area: Rect) -> Cropped {
    let items = page.instructions.iter().cloned();
    let areas = page.measures.iter().cloned();
    let page = Page {
        width: area.width(),
        height: area.bottom - area.top,
        instructions: items
            .map(|item| item.moved(-area.left, -area.top))
            .collect(),
        measures: areas.map(|own| own.moved(-area.left, -area.top)).collect(),
    };
    let at = Point {
        x: area.left,
        y: area.top,
    };
    Cropped { page, at }
}

impl Instruction {
    /// The box around what can be seen of it.
    pub(crate) fn area(&self) -> Option<Rect> {
        match &self.shape {
            Shape::Line {
                from,
                to,
                thickness,
            } => {
                // Square ends do not reach past the points of a line, but a
                // slanting one has corners beside them.
                let half = *thickness / 2;
                let (across, along) = match (from.x == to.x, from.y == to.y) {
                    (true, _) => (half, Length::ZERO),
                    (_, true) => (Length::ZERO, half),
                    _ => (half, half),
                };
                Some(Rect::new(
                    from.x.min(to.x) - across,
                    from.y.min(to.y) - along,
                    from.x.max(to.x) + across,
                    from.y.max(to.y) + along,
                ))
            }
            Shape::Fill(steps) => outline_area(steps),
            Shape::Glyphs(run) => {
                let font = Font::get(run.font);
                let glyphs = run.glyphs.iter();
                // A space has a place, but nothing to see.
                let seen = glyphs.filter(|glyph| {
                    let bounds = font.bounds(glyph.id);
                    bounds.left < bounds.right && bounds.bottom < bounds.top
                });
                seen.map(|glyph| glyph_box(font, run.size, glyph))
                    .reduce(Rect::union)
            }
        }
    }
}

/// The box around a closed shape. A curve stays well inside its control points,
/// so it is followed from one end to the other.
fn outline_area(steps: &[PathStep]) -> Option<Rect> {
    /// How many parts of a curve are looked at.
    const PARTS: i32 = 16;

    let mut area: Option<Rect> = None;
    let mut add = |at: Point| {
        let own = Rect::new(at.x, at.y, at.x, at.y);
        area = Some(area.map_or(own, |area| area.union(own)));
    };
    let mut last = Point::default();
    for step in steps {
        match *step {
            PathStep::Move(to) | PathStep::Line(to) => {
                add(to);
                last = to;
            }
            PathStep::Curve(a, b, to) => {
                for part in 1..=PARTS {
                    let left = PARTS - part;
                    let shares = [
                        left * left * left,
                        3 * left * left * part,
                        3 * left * part * part,
                        part * part * part,
                    ];
                    let whole = PARTS * PARTS * PARTS;
                    let along = |of: fn(&Point) -> Length| {
                        let points = [last, a, b, to];
                        let parts = points.iter().zip(shares);
                        parts.map(|(at, share)| of(at).scale(share, whole)).sum()
                    };
                    add(Point {
                        x: along(|at| at.x),
                        y: along(|at| at.y),
                    });
                }
                last = to;
            }
        }
    }
    area
}

#[cfg(test)]
mod tests {
    use melodia_model::Document;

    use super::*;
    use crate::layout;

    const fn at(x: i32, y: i32) -> Point {
        Point {
            x: Length::from_evpu(x),
            y: Length::from_evpu(y),
        }
    }

    fn page(shape: Shape) -> Page {
        Page {
            width: Length::from_evpu(1000),
            height: Length::from_evpu(1000),
            instructions: vec![Instruction {
                element: None,
                shape,
            }],
            measures: Vec::new(),
        }
    }

    #[test]
    fn only_the_white_goes_away() {
        let line = page(Shape::Line {
            from: at(100, 200),
            to: at(500, 200),
            thickness: Length::from_evpu(4),
        });
        let cropped = line.cropped(Length::from_evpu(10)).unwrap();
        assert_eq!(cropped.at, at(90, 188));
        assert_eq!(cropped.page.width, Length::from_evpu(420));
        assert_eq!(cropped.page.height, Length::from_evpu(24));

        // The margin ends where the paper does.
        let cropped = line.cropped(Length::from_evpu(2000)).unwrap();
        assert_eq!((cropped.page, cropped.at), (line, at(0, 0)));
    }

    #[test]
    fn a_curve_counts_and_not_its_controls() {
        let arch = page(Shape::Fill(vec![
            PathStep::Move(at(100, 400)),
            PathStep::Curve(at(100, 200), at(300, 200), at(300, 400)),
        ]));
        // Its middle is three quarters of the way to the controls.
        let cropped = arch.cropped(Length::ZERO).unwrap();
        assert_eq!(cropped.at, at(100, 250));
        assert_eq!(cropped.page.height, Length::from_evpu(150));
    }

    #[test]
    fn measures_move_with_the_music_and_empty_pages_give_nothing() {
        let mut page = layout(&Document::default()).remove(0);
        let cropped = page.cropped(Length::ZERO).unwrap();
        let (before, after) = (&page.measures[0], &cropped.page.measures[0]);
        assert_eq!(before.top_left.x - cropped.at.x, after.top_left.x);
        assert!(after.bottom_right.x <= cropped.page.width);

        page.instructions.clear();
        assert_eq!(page.cropped(Length::ZERO), None);
    }
}

//! Finds where on the pages the music that is heard is written.

use melodia_engrave::{MeasureArea, Page, Point};
use melodia_model::{Fraction, Length, PieceId};
use melodia_play::Place;

/// A place in the music, with what it takes to find it on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Heard {
    pub(crate) piece: PieceId,
    pub(crate) place: Place,
    /// How long the measure is.
    pub(crate) length: Fraction,
    /// Changes each time that someone chooses where to play from.
    pub(crate) starts: usize,
    pub(crate) is_playing: bool,
}

/// A line across a system, in inches from the top left of its page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Line {
    pub(crate) page: usize,
    pub(crate) x: f64,
    pub(crate) top: f64,
    pub(crate) bottom: f64,
}

impl Line {
    /// A line down a page between two points.
    pub(crate) fn new(page: usize, from: Point, to: Length) -> Self {
        Self {
            page,
            x: from.x.to_inches(),
            top: from.y.to_inches(),
            bottom: to.to_inches(),
        }
    }
}

/// Nothing if the measure is on no page.
pub(crate) fn find(pages: &[Page], heard: &Heard) -> Option<Line> {
    pages.iter().enumerate().find_map(|(page, content)| {
        let is_here =
            |area: &&MeasureArea| area.piece == heard.piece && area.index == heard.place.measure;
        let area = content.measures.iter().find(is_here)?;
        Some(Line {
            page,
            x: across(area, heard.place.at, heard.length),
            top: area.top_left.y.to_inches(),
            bottom: area.bottom_right.y.to_inches(),
        })
    })
}

/// Moves evenly from each note to the next, and to the end of the measure.
pub(crate) fn across(area: &MeasureArea, at: Fraction, length: Fraction) -> f64 {
    let next = area.moments.partition_point(|(time, _)| *time <= at);
    let first = area.moments.first();
    let (from, left) = match next.checked_sub(1) {
        Some(last) => area.moments[last],
        // Before the first note, wait at it. Clefs and keys take no time.
        None => (Fraction::ZERO, first.map_or(area.top_left.x, |(_, x)| *x)),
    };
    let end = (length, area.bottom_right.x);
    let (to, right) = area.moments.get(next).copied().unwrap_or(end);
    let (left, right) = (left.to_inches(), right.to_inches());
    let whole = (to - from).to_f64();
    if whole <= 0.0 {
        return left;
    }
    let share = (at - from).to_f64() / whole;
    left + (right - left) * share.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use melodia_engrave::Point;
    use melodia_model::{Length, MeasureId};

    use super::*;

    fn point(x: i32, y: i32) -> Point {
        Point {
            x: Length::from_evpu(x),
            y: Length::from_evpu(y),
        }
    }

    /// Two measures of 4/4 on the second page, 800 EVPU wide.
    fn pages(piece: PieceId, measures: [MeasureId; 2]) -> Vec<Page> {
        let moments = [(0, 200), (1, 300), (2, 500)];
        let moments =
            moments.map(|(quarters, x)| (Fraction::new(quarters, 4), Length::from_evpu(x)));
        let area = |index: usize, left, right, moments: &[_]| MeasureArea {
            piece,
            measure: measures[index],
            index,
            top_left: point(left, 288),
            bottom_right: point(right, 576),
            moments: moments.to_vec(),
            staves: Vec::new(),
        };
        let page = |measures| Page {
            width: Length::from_evpu(2000),
            height: Length::from_evpu(2000),
            instructions: Vec::new(),
            measures,
        };
        let areas = vec![area(0, 100, 900, &moments), area(1, 900, 1700, &[])];
        vec![page(Vec::new()), page(areas)]
    }

    #[test]
    fn the_cursor_moves_from_note_to_note() {
        let document = melodia_model::Document::with_instrument("", &[], 2);
        let piece = &document.pieces[0];
        let pages = pages(piece.id, [piece.measures[0].id, piece.measures[1].id]);
        let find = |measure, eighths| {
            let heard = Heard {
                piece: piece.id,
                place: Place {
                    measure,
                    at: Fraction::new(eighths, 8),
                },
                length: Fraction::WHOLE,
                starts: 0,
                is_playing: true,
            };
            super::find(&pages, &heard)
        };
        let expect = |measure, eighths, evpu: f64| {
            let line = find(measure, eighths).unwrap();
            assert!((line.x * 288.0 - evpu).abs() < 0.01, "{line:?}");
            assert_eq!((line.page, line.top, line.bottom), (1, 1.0, 2.0));
        };
        expect(0, 0, 200.0);
        expect(0, 1, 250.0);
        expect(0, 3, 400.0);
        expect(0, 4, 500.0);
        // The last note goes on to the barline.
        expect(0, 6, 700.0);
        // A measure of rest has no notes to go by.
        expect(1, 0, 900.0);
        expect(1, 4, 1300.0);
        assert_eq!(find(2, 0), None);
    }
}

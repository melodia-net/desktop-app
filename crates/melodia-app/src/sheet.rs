//! Arranges pages beside and below each other.

use egui::{Pos2, Rect, Vec2, vec2};
use melodia_engrave::Page;
use serde::{Deserialize, Serialize};

use crate::page;

pub(crate) const PAGE_GAP: f32 = 16.0;

/// How the pages of Page View lie next to each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Arrangement {
    /// One below the other.
    #[default]
    Single,
    /// Left and right pages together, as in an open book.
    Facing,
    /// As many beside each other as the window has room for.
    Rows,
    /// The strips of Scroll View, which join into one long system.
    Strips,
}

/// Where each page is, in points from the top left of the whole score.
pub(crate) struct Sheet {
    pub(crate) pages: Vec<Rect>,
    /// The first page of each row, or each strip.
    stops: Vec<usize>,
    pub(crate) size: Vec2,
}

impl Sheet {
    pub(crate) fn new(pages: &[Page], scale: f32, window: Vec2, arrangement: Arrangement) -> Self {
        let sizes: Vec<Vec2> = pages.iter().map(|page| page::size(page, scale)).collect();
        if arrangement == Arrangement::Strips {
            return Self::strips(&sizes, window);
        }
        let widest = sizes.iter().map(|size| size.x).fold(0.0, f32::max);
        let (across, gap) = match arrangement {
            // The two pages of a spread touch.
            Arrangement::Facing => (2, 0.0),
            Arrangement::Rows => (fitting(window.x, widest), PAGE_GAP),
            Arrangement::Single | Arrangement::Strips => (1, 0.0),
        };
        // Page 1 of a book is a right-hand page.
        let skipped = usize::from(arrangement == Arrangement::Facing && pages.len() > 1);
        let across = across.min(pages.len() + skipped).max(1);
        let row_width = to_f32(across) * (widest + gap) - gap;
        let width = (row_width + 2.0 * PAGE_GAP).max(window.x);

        let mut placed = Vec::with_capacity(pages.len());
        let mut stops = Vec::new();
        let mut top = PAGE_GAP;
        while placed.len() < sizes.len() {
            let first = placed.len();
            let column = if first == 0 { skipped } else { 0 };
            let row = &sizes[first..(first + across - column).min(sizes.len())];
            let height = row.iter().map(|size| size.y).fold(0.0, f32::max);
            for (index, size) in row.iter().enumerate() {
                let left = to_f32(column + index) * (widest + gap);
                // Pages of a spread meet in the middle, others are centred.
                let shift = match arrangement {
                    Arrangement::Facing if (column + index) % 2 == 0 && across > 1 => {
                        widest - size.x
                    }
                    Arrangement::Facing if across > 1 => 0.0,
                    _ => (widest - size.x) / 2.0,
                };
                let corner = Pos2::new((width - row_width) / 2.0 + left + shift, top);
                placed.push(Rect::from_min_size(corner, *size));
            }
            stops.push(first);
            top += height + PAGE_GAP;
        }
        // A score shorter than the window stands in its middle.
        let spare = ((window.y - top) / 2.0).max(0.0);
        for paper in &mut placed {
            *paper = paper.translate(vec2(0.0, spare));
        }
        Self {
            pages: placed,
            stops,
            size: vec2(width, top.max(window.y)),
        }
    }

    fn strips(sizes: &[Vec2], window: Vec2) -> Self {
        let tallest = sizes.iter().map(|size| size.y).fold(0.0, f32::max);
        let height = tallest.max(window.y);
        let mut left = 0.0;
        let pages: Vec<Rect> = sizes
            .iter()
            .map(|size| {
                let paper = Rect::from_min_size(Pos2::new(left, (height - tallest) / 2.0), *size);
                left = paper.right();
                paper
            })
            .collect();
        Self {
            stops: (0..pages.len()).collect(),
            pages,
            size: vec2(left.max(window.x), height),
        }
    }

    /// How much a window must hold to show a page, or a spread, or the height
    /// of the strips.
    pub(crate) fn unit(page: &Page, arrangement: Arrangement) -> Vec2 {
        let mut size = page::size(page, 1.0);
        if arrangement == Arrangement::Facing {
            size.x *= 2.0;
        }
        size
    }

    pub(crate) fn pages_in(&self, view: Rect) -> Vec<usize> {
        (0..self.pages.len())
            .filter(|index| self.pages[*index].intersects(view))
            .collect()
    }

    /// The first page that is mostly visible, or the one that shows the most.
    pub(crate) fn current_page(&self, view: Rect) -> usize {
        let share = |paper: &Rect| {
            let visible = paper.intersect(view);
            if visible.is_positive() {
                visible.area() / paper.area().min(view.area())
            } else {
                0.0
            }
        };
        let mut most = (0, 0.0);
        for (index, paper) in self.pages.iter().enumerate() {
            let share = share(paper);
            if share >= 0.5 {
                return index;
            }
            if share > most.1 {
                most = (index, share);
            }
        }
        most.0
    }

    /// The first page of the row after or before the one that a page is in.
    pub(crate) fn stop_from(&self, page: usize, forward: bool) -> usize {
        let row = self.stops.partition_point(|stop| *stop <= page).max(1) - 1;
        let row = if forward {
            (row + 1).min(self.stops.len().saturating_sub(1))
        } else {
            row.saturating_sub(1)
        };
        self.stops.get(row).copied().unwrap_or(0)
    }

    /// Finds a point as a page and a fraction of its size, which stays the
    /// same at every scale.
    pub(crate) fn position(&self, point: Vec2) -> (usize, Vec2) {
        let point = point.to_pos2();
        let nearest = (0..self.pages.len()).min_by(|a, b| {
            let distance = |index: usize| self.pages[index].distance_sq_to_pos(point);
            distance(*a).total_cmp(&distance(*b))
        });
        let index = nearest.unwrap_or(0);
        let paper = self.pages[index];
        (index, (point - paper.min) / paper.size())
    }

    pub(crate) fn point(&self, (index, fraction): (usize, Vec2)) -> Vec2 {
        let paper = self.pages[index];
        (paper.min + fraction * paper.size()).to_vec2()
    }
}

/// How many pages of a width fit beside each other.
fn fitting(window: f32, page: f32) -> usize {
    let mut count = 1;
    while to_f32(count + 1) * (page + PAGE_GAP) + PAGE_GAP <= window && count < 100 {
        count += 1;
    }
    count
}

#[expect(
    clippy::cast_precision_loss,
    reason = "few pages lie beside each other"
)]
fn to_f32(count: usize) -> f32 {
    count as f32
}

#[cfg(test)]
mod tests {
    use melodia_model::Length;

    use super::*;

    fn pages(count: usize) -> Vec<Page> {
        let page = Page {
            width: Length::from_mm(210),
            height: Length::from_mm(297),
            instructions: Vec::new(),
            measures: Vec::new(),
        };
        vec![page; count]
    }

    const WINDOW: Vec2 = vec2(1000.0, 700.0);

    #[test]
    fn a_book_opens_with_a_right_hand_page() {
        let sheet = Sheet::new(&pages(4), 0.4, WINDOW, Arrangement::Facing);
        let [one, two, three, four] = sheet.pages[..] else {
            panic!("four pages")
        };
        assert!(two.top() > one.bottom());
        assert!((two.right() - three.left()).abs() < 0.01);
        assert!((one.left() - three.left()).abs() < 0.01);
        assert!((two.left() - four.left()).abs() < 0.01);
        assert_eq!(sheet.stop_from(0, true), 1);
        assert_eq!(sheet.stop_from(2, true), 3);
        assert_eq!(sheet.stop_from(3, true), 3);
        assert_eq!(sheet.stop_from(3, false), 1);
    }

    #[test]
    fn rows_hold_as_many_pages_as_fit() {
        let sheet = Sheet::new(&pages(7), 0.25, WINDOW, Arrangement::Rows);
        let in_first_row = sheet
            .pages
            .iter()
            .filter(|paper| paper.top() <= sheet.pages[0].top());
        assert_eq!(in_first_row.count(), 4);
        for paper in &sheet.pages {
            assert!(paper.left() >= PAGE_GAP && paper.right() <= WINDOW.x - PAGE_GAP);
        }
    }

    #[test]
    fn strips_join_without_a_gap() {
        let sheet = Sheet::new(&pages(3), 1.0, WINDOW, Arrangement::Strips);
        assert!((sheet.pages[0].right() - sheet.pages[1].left()).abs() < f32::EPSILON);
    }

    #[test]
    fn a_point_keeps_its_place_on_the_page() {
        for arrangement in [Arrangement::Single, Arrangement::Facing, Arrangement::Rows] {
            let small = Sheet::new(&pages(5), 0.5, WINDOW, arrangement);
            let large = Sheet::new(&pages(5), 2.0, WINDOW, arrangement);
            let point = small.pages[3].center().to_vec2();
            let moved = large.point(small.position(point));
            assert!((moved - large.pages[3].center().to_vec2()).length() < 0.1);
        }
    }

    #[test]
    fn a_score_without_pages_is_just_empty() {
        for arrangement in [
            Arrangement::Single,
            Arrangement::Facing,
            Arrangement::Rows,
            Arrangement::Strips,
        ] {
            let sheet = Sheet::new(&[], 1.0, WINDOW, arrangement);
            assert!(sheet.pages.is_empty());
            assert_eq!(sheet.size, WINDOW);
            assert_eq!(sheet.stop_from(0, true), 0);
        }
    }
}

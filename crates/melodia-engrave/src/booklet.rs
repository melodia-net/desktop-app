//! Puts pages side by side on sheets that are folded into a booklet.

use melodia_model::Length;

use crate::Page;

/// The sides of the sheets of a booklet, front and back in turn. Each holds two
/// pages. The sheets are put on each other and folded in the middle, and then
/// the pages follow each other. Pages at the end stay empty if there are too
/// few for whole sheets.
#[must_use]
pub fn booklet(pages: Vec<Page>) -> Vec<Page> {
    let width = pages.iter().map(|page| page.width).max();
    let height = pages.iter().map(|page| page.height).max();
    let (Some(width), Some(height)) = (width, height) else {
        return Vec::new();
    };
    let count = pages.len().next_multiple_of(4);
    let mut pages: Vec<Option<Page>> = pages.into_iter().map(Some).collect();
    pages.resize_with(count, || None);
    let sides = (0..count / 2).map(|side| {
        let (near, far) = (side, count - 1 - side);
        // On a front the later page is on the left, and on a back on the right.
        let (left, right) = if side.is_multiple_of(2) {
            (far, near)
        } else {
            (near, far)
        };
        let mut sheet = Page {
            width: width * 2,
            height,
            instructions: Vec::new(),
            measures: Vec::new(),
        };
        for (index, x) in [(left, Length::ZERO), (right, width)] {
            let Some(page) = pages[index].take() else {
                continue;
            };
            // Smaller pages stay at the fold and at the top.
            let x = if x == Length::ZERO {
                width - page.width
            } else {
                x
            };
            let items = page.instructions.into_iter();
            let items = items.map(|item| item.moved(x, Length::ZERO));
            sheet.instructions.extend(items);
            let areas = page.measures.into_iter();
            let areas = areas.map(|area| area.moved(x, Length::ZERO));
            sheet.measures.extend(areas);
        }
        sheet
    });
    sides.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Instruction, Point, Shape};

    /// A page with a line as long as its number.
    fn page(number: i32) -> Page {
        let end = |x| Point { x, y: Length::ZERO };
        Page {
            width: Length::from_mm(210),
            height: Length::from_mm(297),
            instructions: vec![Instruction {
                element: None,
                shape: Shape::Line {
                    from: end(Length::ZERO),
                    to: end(Length::from_evpu(number)),
                    thickness: Length::from_evpu(1),
                },
            }],
            measures: Vec::new(),
        }
    }

    /// The numbers of the pages on the left and on the right. 0 is empty.
    fn numbers(sheet: &Page) -> [i32; 2] {
        let mut found = [0; 2];
        for item in &sheet.instructions {
            let Shape::Line { from, to, .. } = &item.shape else {
                panic!("only lines");
            };
            let number = (to.x - from.x).units() / Length::from_evpu(1).units();
            found[usize::from(from.x > Length::ZERO)] = number;
        }
        found
    }

    #[test]
    fn folded_sheets_have_their_pages_in_order() {
        let sides = |count: i32| -> Vec<[i32; 2]> {
            let sheets = booklet((1..=count).map(page).collect());
            assert!(
                sheets
                    .iter()
                    .all(|own| own.width == Length::from_mm(210) * 2)
            );
            sheets.iter().map(numbers).collect()
        };
        assert_eq!(sides(8), [[8, 1], [2, 7], [6, 3], [4, 5]]);
        assert_eq!(sides(5), [[0, 1], [2, 0], [0, 3], [4, 5]]);
        assert_eq!(sides(1), [[0, 1], [0, 0]]);
        assert!(sides(0).is_empty());
    }
}

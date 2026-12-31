//! A made-up score that stands in for real music, to try the interface with.

use melodia_engrave::{Instruction, Page, Point, Shape};
use melodia_model::Length;

const SPACE: i32 = 24;
const STAVES: i32 = 18;
const STAFF_DISTANCE: i32 = 160;
const MEASURES: i32 = 6;
const NOTES: i32 = 8;

/// Pages as full as an orchestral score, each different.
pub(crate) fn orchestral_score(pages: i32) -> Vec<Page> {
    (0..pages).map(page).collect()
}

/// The same kind of music as one long system, in strips that touch.
pub(crate) fn orchestral_strips(count: i32) -> Vec<Page> {
    let width = 2400;
    (0..count)
        .map(|number| {
            let mut pen = Pen(Vec::new());
            system(&mut pen, 0, width, 130, number);
            Page {
                width: Length::from_evpu(width),
                height: Length::from_evpu(260 + (STAVES - 1) * STAFF_DISTANCE + 4 * SPACE),
                instructions: pen.0,
                measures: Vec::new(),
            }
        })
        .collect()
}

fn page(number: i32) -> Page {
    let (paper_width, paper_height) = (Length::from_mm(210), Length::from_mm(297));
    let (left, right) = (200, paper_width.units() / 64 - 170);
    let top = 230;
    let mut pen = Pen(Vec::new());
    system(&mut pen, left, right, top, number);
    let bottom = top + (STAVES - 1) * STAFF_DISTANCE + 4 * SPACE;
    pen.line(left, top, left, bottom, 6);
    // One mark per page number, to tell pages apart.
    for mark in 0..=number % 10 {
        pen.line(left + mark * 20, 130, left + mark * 20, 170, 6);
    }
    Page {
        width: paper_width,
        height: paper_height,
        instructions: pen.0,
        measures: Vec::new(),
    }
}

fn system(pen: &mut Pen, left: i32, right: i32, top: i32, number: i32) {
    let measure = (right - left) / MEASURES;
    for staff in 0..STAVES {
        let y = top + staff * STAFF_DISTANCE;
        for line in 0..5 {
            pen.line(left, y + line * SPACE, right, y + line * SPACE, 3);
        }
        for bar in 1..=MEASURES {
            let x = left + bar * measure;
            pen.line(x, y, x, y + 4 * SPACE, 4);
        }
        for bar in 0..MEASURES {
            let start = left + bar * measure + 40;
            let step = (measure - 50) / NOTES;
            for note in 0..NOTES {
                let x = start + note * step;
                // Any pattern will do, as long as pages differ.
                let height = (note * 5 + bar * 3 + staff * 7 + number * 11) % 9;
                let head = y + height * SPACE / 2;
                pen.line(x - 14, head + 4, x + 14, head - 4, 19);
                pen.line(x + 13, head - 5, x + 13, y - 40, 3);
            }
            for group in 0..2 {
                let from = start + group * NOTES / 2 * step + 13;
                pen.line(from, y - 34, from + (NOTES / 2 - 1) * step, y - 34, 12);
            }
        }
    }
}

/// Draws lines given in EVPU.
struct Pen(Vec<Instruction>);

impl Pen {
    fn line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, thickness: i32) {
        let point = |x, y| Point {
            x: Length::from_evpu(x),
            y: Length::from_evpu(y),
        };
        let shape = Shape::Line {
            from: point(x1, y1),
            to: point(x2, y2),
            thickness: Length::from_evpu(thickness),
        };
        self.0.push(Instruction {
            element: None,
            shape,
        });
    }
}

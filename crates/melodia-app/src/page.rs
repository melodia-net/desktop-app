//! Draws one page of a score.

use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};
use melodia_engrave::{Instruction, Page, Point};
use melodia_model::Length;

/// Interface points per inch of paper at 100%.
const POINTS_PER_INCH: f32 = 96.0;

/// Draws a page's instructions onto paper that is already there. The result
/// may depend only on the page, the scale and the fonts, because it is kept
/// and moved while the score scrolls.
pub(crate) fn paint(painter: &Painter, paper: Rect, page: &Page, scale: f32) {
    let position = |point: &Point| -> Pos2 {
        paper.min + Vec2::new(to_points(point.x, scale), to_points(point.y, scale))
    };
    for instruction in &page.instructions {
        match instruction {
            Instruction::Line {
                from,
                to,
                thickness,
            } => {
                let stroke = Stroke::new(to_points(*thickness, scale), Color32::BLACK);
                painter.line_segment([position(from), position(to)], stroke);
            }
        }
    }
}

/// The size of a page's paper on screen. A scale of 1.0 is the size on paper.
pub(crate) fn size(page: &Page, scale: f32) -> Vec2 {
    Vec2::new(to_points(page.width, scale), to_points(page.height, scale))
}

#[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
fn to_points(length: Length, scale: f32) -> f32 {
    length.to_inches() as f32 * POINTS_PER_INCH * scale
}

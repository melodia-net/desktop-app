use kurbo::{Affine, BezPath, Point};
use melodia_engrave::{PathStep, Shape};
use melodia_model::Length;
use melodia_text::Font;

/// The outline of a shape, to be filled. `scale` is the number of units in an
/// inch.
///
/// This is the only place where layout turns into floating point.
#[must_use]
pub fn outline(shape: &Shape, scale: f64) -> BezPath {
    let length = |length: Length| length.to_inches() * scale;
    let point = |point: melodia_engrave::Point| Point::new(length(point.x), length(point.y));
    let mut path = BezPath::new();
    match shape {
        Shape::Line {
            from,
            to,
            thickness,
        } => {
            let (from, to) = (point(*from), point(*to));
            let along = to - from;
            if along.hypot() > 0.0 {
                let side = along.normalize().turn_90() * (length(*thickness) / 2.0);
                path.move_to(from + side);
                path.line_to(to + side);
                path.line_to(to - side);
                path.line_to(from - side);
                path.close_path();
            }
        }
        Shape::Fill(steps) => {
            for step in steps {
                match step {
                    PathStep::Move(to) => path.move_to(point(*to)),
                    PathStep::Line(to) => path.line_to(point(*to)),
                    PathStep::Curve(a, b, to) => path.curve_to(point(*a), point(*b), point(*to)),
                }
            }
            if !steps.is_empty() {
                path.close_path();
            }
        }
        Shape::Glyphs(run) => {
            let font = Font::get(run.font);
            let size = length(run.size) / f64::from(font.units_per_em());
            for glyph in &run.glyphs {
                let place = Affine::translate(point(glyph.at).to_vec2())
                    * Affine::scale_non_uniform(size, -size);
                path.extend(place * font.outline(glyph.id));
            }
        }
    }
    path
}

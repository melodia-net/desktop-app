//! Draws one page of a score.

use std::collections::HashMap;

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers};
use melodia_engrave::{FontId, GlyphId, GlyphRun, Instruction, Page, Shape as Drawing};
use melodia_model::Length;
use melodia_render::outline;
use melodia_text::Font;

/// Interface points per inch of paper at 100%.
const POINTS_PER_INCH: f32 = 96.0;

/// Draws a page's instructions onto paper that is already there. The result
/// may depend only on the page, the scale and the fonts, because it is kept
/// and moved while the score scrolls.
pub(crate) fn paint(painter: &Painter, paper: Rect, page: &Page, scale: f32) {
    paint_in(painter, paper, &page.instructions, scale, Color32::BLACK);
}

/// Draws instructions of a page in a colour.
pub(crate) fn paint_in(
    painter: &Painter,
    paper: Rect,
    instructions: &[Instruction],
    scale: f32,
    color: Color32,
) {
    let position = |point: &melodia_engrave::Point| -> Pos2 {
        paper.min + Vec2::new(to_points(point.x, scale), to_points(point.y, scale))
    };
    let mut pen = Pen::new(painter.ctx().pixels_per_point());
    let mut all = Mesh::default();
    for instruction in instructions {
        match &instruction.shape {
            Drawing::Line {
                from,
                to,
                thickness,
            } => {
                let stroke = Stroke::new(to_points(*thickness, scale), color);
                painter.line_segment([position(from), position(to)], stroke);
            }
            shape @ Drawing::Fill(_) => {
                let path = outline(shape, f64::from(POINTS_PER_INCH * scale));
                // Beams and slurs are never finer than a stem.
                pen.fill(&mut all, &path, paper.min.to_vec2(), pen.soft_edge());
            }
            Drawing::Glyphs(run) => {
                for glyph in &run.glyphs {
                    let mesh = pen.glyph(run, glyph.id, scale);
                    append(&mut all, mesh, position(&glyph.at).to_vec2());
                }
            }
        }
    }
    for vertex in &mut all.vertices {
        if vertex.color == Color32::BLACK {
            vertex.color = color;
        }
    }
    painter.add(Shape::mesh(all));
}

/// The size of a page's paper on screen. A scale of 1.0 is the size on paper.
pub(crate) fn size(page: &Page, scale: f32) -> Vec2 {
    Vec2::new(to_points(page.width, scale), to_points(page.height, scale))
}

fn to_points(length: Length, scale: f32) -> f32 {
    inches(length.to_inches(), scale)
}

/// Inches of paper on screen.
#[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
pub(crate) fn inches(length: f64, scale: f32) -> f32 {
    length as f32 * POINTS_PER_INCH * scale
}

fn append(all: &mut Mesh, part: &Mesh, offset: Vec2) {
    let first = count(all.vertices.len());
    let moved = part.vertices.iter().map(|vertex| Vertex {
        pos: vertex.pos + offset,
        ..*vertex
    });
    all.vertices.extend(moved);
    all.indices
        .extend(part.indices.iter().map(|index| first + index));
}

fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

/// Turns outlines into triangles with soft edges.
struct Pen {
    tessellator: FillTessellator,
    /// Each glyph is only worked out once in each size.
    glyphs: HashMap<(FontId, GlyphId, Length), Mesh>,
    pixel: f32,
}

impl Pen {
    fn new(pixels_per_point: f32) -> Self {
        Self {
            tessellator: FillTessellator::new(),
            glyphs: HashMap::new(),
            pixel: 1.0 / pixels_per_point.max(0.1),
        }
    }

    fn soft_edge(&self) -> f32 {
        self.pixel / 2.0
    }

    fn glyph(&mut self, run: &GlyphRun, id: GlyphId, scale: f32) -> &Mesh {
        let key = (run.font, id, run.size);
        if !self.glyphs.contains_key(&key) {
            let font = Font::get(run.font);
            let size = f64::from(to_points(run.size, scale)) / f64::from(font.units_per_em());
            let flip = kurbo::Affine::scale_non_uniform(size, -size);
            let mut mesh = Mesh::default();
            // An edge wider than the thinnest strokes would eat them.
            let thinnest = to_points(run.size, scale) * 0.015;
            let edge = self.soft_edge().min(thinnest);
            self.fill(&mut mesh, &(flip * font.outline(id)), Vec2::ZERO, edge);
            self.glyphs.insert(key, mesh);
        }
        &self.glyphs[&key]
    }

    /// Fills an outline. The colour fades out over twice the `edge`, half of it
    /// inside and half outside.
    fn fill(&mut self, mesh: &mut Mesh, path: &kurbo::BezPath, offset: Vec2, edge: f32) {
        let tolerance = self.pixel / 10.0;
        let contours = contours(path, tolerance);
        // The outer contours decide which side is inside.
        let area: f32 = contours.iter().map(|contour| signed_area(contour)).sum();
        let outwards = if area > 0.0 { edge } else { -edge };
        let mut inside = Path::builder();
        for contour in &contours {
            let normals = normals(contour);
            let first = count(mesh.vertices.len());
            let total = count(contour.len());
            for (index, (&at, &normal)) in contour.iter().zip(&normals).enumerate() {
                let inner = at - normal * outwards;
                let outer = at + normal * outwards;
                let to = point(inner.x, inner.y);
                if index == 0 {
                    inside.begin(to);
                } else {
                    inside.line_to(to);
                }
                for (pos, color) in [(inner, Color32::BLACK), (outer, Color32::TRANSPARENT)] {
                    mesh.vertices.push(Vertex {
                        pos: pos + offset,
                        uv: WHITE_UV,
                        color,
                    });
                }
                let own = first + count(index) * 2;
                let next = first + (count(index) + 1) % total * 2;
                mesh.add_triangle(own, own + 1, next);
                mesh.add_triangle(own + 1, next + 1, next);
            }
            inside.end(true);
        }
        let mut buffers: VertexBuffers<Pos2, u32> = VertexBuffers::new();
        let result = self.tessellator.tessellate_path(
            &inside.build(),
            &FillOptions::non_zero().with_tolerance(tolerance),
            &mut BuffersBuilder::new(&mut buffers, |vertex: FillVertex<'_>| {
                let at = vertex.position();
                Pos2::new(at.x, at.y)
            }),
        );
        // A shape that cannot be filled still shows its edge.
        if result.is_ok() {
            let first = count(mesh.vertices.len());
            let vertices = buffers.vertices.into_iter().map(|at| Vertex {
                pos: at + offset,
                uv: WHITE_UV,
                color: Color32::BLACK,
            });
            mesh.vertices.extend(vertices);
            mesh.indices
                .extend(buffers.indices.into_iter().map(|index| first + index));
        }
    }
}

/// The closed polygons of an outline, without points that fall together.
#[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
fn contours(path: &kurbo::BezPath, tolerance: f32) -> Vec<Vec<Pos2>> {
    use kurbo::PathEl::{LineTo, MoveTo};
    let mut contours: Vec<Vec<Pos2>> = Vec::new();
    kurbo::flatten(path, f64::from(tolerance), |element| {
        let (MoveTo(at) | LineTo(at)) = element else {
            return;
        };
        let at = Pos2::new(at.x as f32, at.y as f32);
        if matches!(element, MoveTo(_)) || contours.is_empty() {
            contours.push(Vec::new());
        }
        if let Some(contour) = contours.last_mut()
            && contour.last().is_none_or(|last| last.distance(at) > NEAR)
        {
            contour.push(at);
        }
    });
    for contour in &mut contours {
        while contour.len() > 1 && contour[0].distance(contour[contour.len() - 1]) <= NEAR {
            contour.pop();
        }
    }
    contours.retain(|contour| contour.len() > 2);
    contours
}

/// Points closer than this are the same.
const NEAR: f32 = 1e-3;

fn signed_area(contour: &[Pos2]) -> f32 {
    let next = contour.iter().cycle().skip(1);
    let double: f32 = contour
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    double / 2.0
}

/// The direction away from the shape at every corner of a polygon that has its
/// inside on the right. Longer at sharp corners, so that edges stay parallel.
fn normals(contour: &[Pos2]) -> Vec<Vec2> {
    let count = contour.len();
    let side = |from: Pos2, to: Pos2| {
        let along = (to - from).normalized();
        Vec2::new(along.y, -along.x)
    };
    (0..count)
        .map(|index| {
            let at = contour[index];
            let before = side(contour[(index + count - 1) % count], at);
            let after = side(at, contour[(index + 1) % count]);
            let middle = (before + after) / 2.0;
            // Very sharp corners would stick out like needles.
            middle / middle.length_sq().max(0.25)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_move_outwards_on_every_side() {
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let square: Vec<Pos2> = square.map(|(x, y)| Pos2::new(x, y)).into();
        assert!(signed_area(&square) > 0.0);
        let normals = normals(&square);
        let grown: Vec<Pos2> = square
            .iter()
            .zip(&normals)
            .map(|(&at, &n)| at + n)
            .collect();
        assert_eq!(grown[0], Pos2::new(-1.0, -1.0));
        assert_eq!(grown[2], Pos2::new(11.0, 11.0));
    }
}

use std::collections::HashMap;

use krilla::geom::{PathBuilder, Point};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use melodia_engrave::{FontId, GlyphRun, Page, PathStep, Shape};
use melodia_model::Length;

use crate::RenderError;

/// Writes pages as a PDF file. Fonts are embedded, so it prints and looks the
/// same everywhere, and its text can be searched.
///
/// # Errors
/// When a page has no size or the file cannot be put together.
pub fn pdf(pages: &[Page], title: &str) -> Result<Vec<u8>, RenderError> {
    let mut fonts = HashMap::new();
    for id in FontId::ALL {
        let data = melodia_text::Font::get(id).data();
        let font = Font::new(data.into(), 0);
        let font = font.ok_or_else(|| RenderError::Format(format!("{id:?} is damaged")))?;
        fonts.insert(id, font);
    }
    let mut document = krilla::Document::new();
    for page in pages {
        let settings = PageSettings::from_wh(points(page.width), points(page.height));
        let settings = settings.ok_or(RenderError::PageSize)?;
        let mut paper = document.start_page_with(settings);
        let mut surface = paper.surface();
        for instruction in &page.instructions {
            draw(&mut surface, &instruction.shape, &fonts);
        }
        surface.finish();
        paper.finish();
    }
    let metadata = Metadata::new().creator("Melodia".to_owned());
    document.set_metadata(if title.is_empty() {
        metadata
    } else {
        metadata.title(title.to_owned())
    });
    let failed = |error| RenderError::Format(format!("{error:?}"));
    document.finish().map_err(failed)
}

/// PDF counts in points of 1/72 inch.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a page is far smaller than the exact range"
)]
fn points(length: Length) -> f32 {
    (length.to_inches() * 72.0) as f32
}

fn point(point: melodia_engrave::Point) -> (f32, f32) {
    (points(point.x), points(point.y))
}

fn draw(surface: &mut Surface<'_>, shape: &Shape, fonts: &HashMap<FontId, Font>) {
    let mut path = PathBuilder::new();
    match shape {
        Shape::Line {
            from,
            to,
            thickness,
        } => {
            let (from, to) = (point(*from), point(*to));
            path.move_to(from.0, from.1);
            path.line_to(to.0, to.1);
            surface.set_fill(None);
            // Strokes, because viewers draw thin ones evenly.
            surface.set_stroke(Some(Stroke {
                width: points(*thickness),
                ..Stroke::default()
            }));
        }
        Shape::Fill(steps) => {
            for step in steps {
                match step {
                    PathStep::Move(to) => {
                        let (x, y) = point(*to);
                        path.move_to(x, y);
                    }
                    PathStep::Line(to) => {
                        let (x, y) = point(*to);
                        path.line_to(x, y);
                    }
                    PathStep::Curve(a, b, to) => {
                        let (a, b, to) = (point(*a), point(*b), point(*to));
                        path.cubic_to(a.0, a.1, b.0, b.1, to.0, to.1);
                    }
                }
            }
            path.close();
            surface.set_stroke(None);
            surface.set_fill(Some(Fill::default()));
        }
        Shape::Glyphs(run) => {
            surface.set_stroke(None);
            surface.set_fill(Some(Fill::default()));
            if let Some(font) = fonts.get(&run.font) {
                draw_glyphs(surface, run, font);
            }
            return;
        }
    }
    if let Some(path) = path.finish() {
        surface.draw_path(&path);
    }
}

fn draw_glyphs(surface: &mut Surface<'_>, run: &GlyphRun, font: &Font) {
    let size = points(run.size);
    let Some(first) = run.glyphs.first() else {
        return;
    };
    if size <= 0.0 {
        return;
    }
    let start = point(first.at);
    let ends = || run.glyphs.iter().skip(1);
    let glyphs: Vec<KrillaGlyph> = run
        .glyphs
        .iter()
        .enumerate()
        .map(|(index, glyph)| {
            let from = usize::try_from(glyph.cluster).unwrap_or(0);
            let later = ends().map(|next| usize::try_from(next.cluster).unwrap_or(0));
            let to = later.filter(|&next| next > from).min();
            let next = run.glyphs.get(index + 1);
            let advance = next.map_or(Length::ZERO, |next| next.at.x - glyph.at.x);
            KrillaGlyph {
                glyph_id: GlyphId::new(glyph.id.into()),
                text_range: from..to.unwrap_or(run.text.len()),
                x_advance: points(advance) / size,
                x_offset: 0.0,
                y_offset: points(first.at.y - glyph.at.y) / size,
                y_advance: 0.0,
                location: None,
            }
        })
        .collect();
    let start = Point::from_xy(start.0, start.1);
    surface.draw_glyphs(start, &glyphs, font.clone(), &run.text, size, false);
}

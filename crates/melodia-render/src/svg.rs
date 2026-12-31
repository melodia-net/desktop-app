use std::collections::BTreeMap;
use std::fmt::Write;

use kurbo::{Affine, BezPath};
use melodia_engrave::{FontId, GlyphId, Page, Shape};
use melodia_model::Length;
use melodia_text::Font;

use crate::outline;

/// Draws a page as an SVG file. Symbols and letters are shapes, so it looks the
/// same in programs that do not have the fonts.
#[must_use]
pub fn svg(page: &Page) -> String {
    let mut glyphs: BTreeMap<(FontId, GlyphId), String> = BTreeMap::new();
    let mut body = String::new();
    for instruction in &page.instructions {
        match &instruction.shape {
            Shape::Line {
                from,
                to,
                thickness,
            } => push(
                &mut body,
                format_args!(
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#000\" stroke-width=\"{}\"/>\n",
                    unit(from.x),
                    unit(from.y),
                    unit(to.x),
                    unit(to.y),
                    unit(*thickness)
                ),
            ),
            shape @ Shape::Fill(_) => {
                let path = outline(shape, UNITS_PER_INCH);
                push(&mut body, format_args!("<path d=\"{}\"/>\n", steps(&path)));
            }
            Shape::Glyphs(run) => {
                let font = Font::get(run.font);
                let size = run.size.to_inches() * UNITS_PER_INCH / GLYPH_UNITS;
                for glyph in &run.glyphs {
                    glyphs.entry((run.font, glyph.id)).or_insert_with(|| {
                        let scale = GLYPH_UNITS / f64::from(font.units_per_em());
                        let flip = Affine::scale_non_uniform(scale, -scale);
                        steps(&(flip * font.outline(glyph.id)))
                    });
                    push(
                        &mut body,
                        format_args!(
                            "<use xlink:href=\"#{}\" transform=\"translate({} {}) scale({size:.4})\"/>\n",
                            name(run.font, glyph.id),
                            unit(glyph.at.x),
                            unit(glyph.at.y),
                        ),
                    );
                }
            }
        }
    }
    let mut file = start(page);
    file.push_str("<defs>\n");
    for ((font, glyph), path) in glyphs {
        // A space has no outline, but may be used all the same.
        push(
            &mut file,
            format_args!("<path id=\"{}\" d=\"{path}\"/>\n", name(font, glyph)),
        );
    }
    file.push_str("</defs>\n");
    file.push_str(&body);
    file.push_str("</svg>\n");
    file
}

/// Draws a page as an SVG file of nothing but shapes, for programs that only
/// know the simplest parts of SVG.
pub(crate) fn shapes(page: &Page) -> String {
    let mut file = start(page);
    for instruction in &page.instructions {
        let path = outline(&instruction.shape, UNITS_PER_INCH);
        if !path.is_empty() {
            push(&mut file, format_args!("<path d=\"{}\"/>\n", steps(&path)));
        }
    }
    file.push_str("</svg>\n");
    file
}

fn start(page: &Page) -> String {
    let millimetres = |length: Length| number(length.to_inches() * 25.4);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{}mm\" height=\"{}mm\" viewBox=\"0 0 {} {}\">\n",
        millimetres(page.width),
        millimetres(page.height),
        unit(page.width),
        unit(page.height),
    )
}

/// CSS pixels, which other programs expect in an SVG file.
const UNITS_PER_INCH: f64 = 96.0;
/// The size at which the shapes of glyphs are stored.
const GLYPH_UNITS: f64 = 100.0;

fn push(text: &mut String, part: std::fmt::Arguments<'_>) {
    // Writing to a string cannot fail.
    let _ = text.write_fmt(part);
}

fn name(font: FontId, glyph: GlyphId) -> String {
    let letter = match font {
        FontId::Bravura => 'm',
        FontId::FinaleMaestro => 'f',
        FontId::Serif => 'r',
        FontId::SerifItalic => 'i',
        FontId::SerifBold => 'b',
        FontId::SerifBoldItalic => 'z',
    };
    format!("{letter}{glyph}")
}

fn unit(length: Length) -> String {
    number(length.to_inches() * UNITS_PER_INCH)
}

/// Two decimals are finer than any printer.
fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

fn steps(path: &BezPath) -> String {
    use kurbo::PathEl::{ClosePath, CurveTo, LineTo, MoveTo, QuadTo};
    let point = |point: &kurbo::Point| format!("{} {}", number(point.x), number(point.y));
    let mut text = String::new();
    for element in path.elements() {
        match element {
            MoveTo(to) => push(&mut text, format_args!("M{}", point(to))),
            LineTo(to) => push(&mut text, format_args!("L{}", point(to))),
            QuadTo(a, to) => push(&mut text, format_args!("Q{} {}", point(a), point(to))),
            CurveTo(a, b, to) => push(
                &mut text,
                format_args!("C{} {} {}", point(a), point(b), point(to)),
            ),
            ClosePath => text.push('Z'),
        }
    }
    text
}

//! Drawings before they have a place on the page.

use std::cell::Cell;

use melodia_model::{Element, Length};
use melodia_text::{Font, FontId};

use crate::{GlyphRun, Instruction, PathStep, PlacedGlyph, Point, Shape};

/// Hundredths of a staff space, at full size.
pub(crate) const fn sp(hundredths: i32) -> Length {
    Length::from_evpu(24).scale(hundredths, 100)
}

/// The size of the music font in which a staff is as high as it should be.
pub(crate) const STAFF_HEIGHT: Length = sp(400);

/// The height of a staff position, counted in half spaces upwards from the
/// middle line, below the top line of the staff.
pub(crate) fn y_of(position: i32) -> Length {
    (sp(100) * (4 - position)) / 2
}

/// A box in a drawing. Downwards is positive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rect {
    pub(crate) left: Length,
    pub(crate) top: Length,
    pub(crate) right: Length,
    pub(crate) bottom: Length,
}

impl Rect {
    pub(crate) fn new(left: Length, top: Length, right: Length, bottom: Length) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub(crate) fn moved(self, x: Length, y: Length) -> Self {
        Self {
            left: self.left + x,
            top: self.top + y,
            right: self.right + x,
            bottom: self.bottom + y,
        }
    }

    /// Applies a change to every distance from zero.
    pub(crate) fn map(self, change: impl Fn(Length) -> Length) -> Self {
        Self {
            left: change(self.left),
            top: change(self.top),
            right: change(self.right),
            bottom: change(self.bottom),
        }
    }

    pub(crate) fn width(self) -> Length {
        self.right - self.left
    }

    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

thread_local! {
    static MUSIC_FONT: Cell<FontId> = const { Cell::new(FontId::Bravura) };
}

/// Does something with the music font of a document. Everything in this crate
/// that measures or draws symbols uses it.
pub(crate) fn with_music_font<T>(name: &str, action: impl FnOnce() -> T) -> T {
    struct Restore(FontId);
    impl Drop for Restore {
        fn drop(&mut self) {
            MUSIC_FONT.set(self.0);
        }
    }
    let _restore = Restore(MUSIC_FONT.replace(FontId::music(name)));
    action()
}

/// The font for a symbol. What the chosen font lacks is taken from Bravura,
/// which has everything.
pub(crate) fn font_for(symbol: char) -> FontId {
    let font = MUSIC_FONT.get();
    if Font::get(font).glyph(symbol).is_some() {
        font
    } else {
        FontId::Bravura
    }
}

/// The box around a music symbol whose origin is at zero.
pub(crate) fn symbol_box(symbol: char, size: u16) -> Rect {
    let font = Font::get(font_for(symbol));
    let em = STAFF_HEIGHT.scale(i32::from(size), 100);
    let unit = |units: i32| em.scale(units, font.units_per_em());
    let bounds = font.glyph(symbol).unwrap_or_default().bounds;
    Rect::new(
        unit(bounds.left),
        -unit(bounds.top),
        unit(bounds.right),
        -unit(bounds.bottom),
    )
}

/// How far a music symbol moves the next one.
pub(crate) fn symbol_advance(symbol: char, size: u16) -> Length {
    let font = Font::get(font_for(symbol));
    let em = STAFF_HEIGHT.scale(i32::from(size), 100);
    let glyph = font.glyph(symbol).unwrap_or_default();
    em.scale(glyph.advance, font.units_per_em())
}

/// A stretch of text in one font.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub(crate) font: FontId,
    pub(crate) size: Length,
    pub(crate) text: String,
}

/// Things to draw, with their boxes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ink {
    pub(crate) items: Vec<Instruction>,
}

impl Ink {
    fn add(&mut self, element: Option<Element>, shape: Shape) {
        self.items.push(Instruction { element, shape });
    }

    /// Draws a music symbol with its origin at a point, and returns its box.
    pub(crate) fn symbol(
        &mut self,
        element: Option<Element>,
        symbol: char,
        at: Point,
        size: u16,
    ) -> Rect {
        let em = STAFF_HEIGHT.scale(i32::from(size), 100);
        self.symbol_at_size(element, symbol, at, em);
        symbol_box(symbol, size).moved(at.x, at.y)
    }

    /// Draws a music symbol at any size of the font.
    pub(crate) fn symbol_at_size(
        &mut self,
        element: Option<Element>,
        symbol: char,
        at: Point,
        size: Length,
    ) {
        let font = font_for(symbol);
        let Some(glyph) = Font::get(font).glyph(symbol) else {
            return;
        };
        self.add(
            element,
            Shape::Glyphs(GlyphRun {
                font,
                size,
                glyphs: vec![PlacedGlyph {
                    id: glyph.id,
                    at,
                    cluster: 0,
                }],
                text: symbol.to_string(),
            }),
        );
    }

    /// Draws text from a point on its baseline, and returns its box.
    pub(crate) fn text(&mut self, element: Option<Element>, runs: &[Run], at: Point) -> Rect {
        let mut x = at.x;
        let mut area = Rect::new(at.x, at.y, at.x, at.y);
        for run in runs {
            let font = Font::get(run.font);
            let unit = |units: i32| run.size.scale(units, font.units_per_em());
            let (shaped, width) = font.shape(&run.text);
            let glyphs: Vec<PlacedGlyph> = shaped
                .iter()
                .map(|glyph| PlacedGlyph {
                    id: glyph.id,
                    at: Point {
                        x: x + unit(glyph.x),
                        y: at.y - unit(glyph.y),
                    },
                    cluster: glyph.cluster,
                })
                .collect();
            for glyph in &glyphs {
                area = area.union(glyph_box(font, run.size, glyph));
            }
            x += unit(width);
            area.right = area.right.max(x);
            if !glyphs.is_empty() {
                self.add(
                    element,
                    Shape::Glyphs(GlyphRun {
                        font: run.font,
                        size: run.size,
                        glyphs,
                        text: run.text.clone(),
                    }),
                );
            }
        }
        area
    }

    pub(crate) fn line(
        &mut self,
        element: Option<Element>,
        from: Point,
        to: Point,
        thickness: Length,
    ) {
        self.add(
            element,
            Shape::Line {
                from,
                to,
                thickness,
            },
        );
    }

    /// Draws an upright line, centred on `x`.
    pub(crate) fn upright(
        &mut self,
        element: Option<Element>,
        x: Length,
        (top, bottom): (Length, Length),
        thickness: Length,
    ) {
        self.line(
            element,
            Point { x, y: top },
            Point { x, y: bottom },
            thickness,
        );
    }

    pub(crate) fn fill(&mut self, element: Option<Element>, steps: Vec<PathStep>) {
        self.add(element, Shape::Fill(steps));
    }

    /// Draws everything at another size, from zero.
    pub(crate) fn scaled(self, percent: u16) -> Self {
        if percent == 100 {
            return self;
        }
        let items = self.items.into_iter();
        Self {
            items: items.map(|item| item.scaled(percent)).collect(),
        }
    }

    pub(crate) fn append(&mut self, other: Self, x: Length, y: Length) {
        let moved = other.items.into_iter().map(|item| item.moved(x, y));
        self.items.extend(moved);
    }
}

/// The box around text that starts at zero.
pub(crate) fn text_box(runs: &[Run]) -> Rect {
    let origin = Point {
        x: Length::ZERO,
        y: Length::ZERO,
    };
    Ink::default().text(None, runs, origin)
}

pub(crate) fn glyph_box(font: &Font, size: Length, glyph: &PlacedGlyph) -> Rect {
    let unit = |units: i32| size.scale(units, font.units_per_em());
    let bounds = font.bounds(glyph.id);
    Rect::new(
        glyph.at.x + unit(bounds.left),
        glyph.at.y - unit(bounds.top),
        glyph.at.x + unit(bounds.right),
        glyph.at.y - unit(bounds.bottom),
    )
}

impl Instruction {
    /// Applies a change to every point, and another to every size.
    fn map(self, point: impl Fn(Point) -> Point, size: impl Fn(Length) -> Length) -> Self {
        let shape = match self.shape {
            Shape::Line {
                from,
                to,
                thickness,
            } => Shape::Line {
                from: point(from),
                to: point(to),
                thickness: size(thickness),
            },
            Shape::Fill(steps) => Shape::Fill(
                steps
                    .into_iter()
                    .map(|step| match step {
                        PathStep::Move(to) => PathStep::Move(point(to)),
                        PathStep::Line(to) => PathStep::Line(point(to)),
                        PathStep::Curve(a, b, to) => PathStep::Curve(point(a), point(b), point(to)),
                    })
                    .collect(),
            ),
            Shape::Glyphs(run) => Shape::Glyphs(GlyphRun {
                size: size(run.size),
                glyphs: run
                    .glyphs
                    .into_iter()
                    .map(|glyph| PlacedGlyph {
                        at: point(glyph.at),
                        ..glyph
                    })
                    .collect(),
                ..run
            }),
        };
        Self { shape, ..self }
    }

    pub(crate) fn moved(self, x: Length, y: Length) -> Self {
        self.map(
            |point| Point {
                x: point.x + x,
                y: point.y + y,
            },
            |size| size,
        )
    }

    pub(crate) fn scaled(self, percent: u16) -> Self {
        let scale = |length: Length| length.scale(i32::from(percent), 100);
        self.map(
            |point| Point {
                x: scale(point.x),
                y: scale(point.y),
            },
            scale,
        )
    }
}

/// The outer edge of what is drawn above or below a staff.
#[derive(Clone, Debug)]
pub(crate) struct Profile {
    /// The extreme height in each strip of [`STRIP`] width.
    strips: Vec<Option<Length>>,
    above: bool,
}

const STRIP: Length = sp(25);

impl Profile {
    pub(crate) const fn new(above: bool) -> Self {
        Self {
            strips: Vec::new(),
            above,
        }
    }

    /// The same outline with every distance changed. Strips that a change pulls
    /// apart stay together.
    pub(crate) fn map(&self, change: impl Fn(Length) -> Length) -> Self {
        let mut result = Self::new(self.above);
        for (index, edge) in self.strips.iter().enumerate() {
            let (Some(edge), Ok(index)) = (*edge, i32::try_from(index)) else {
                continue;
            };
            let left = STRIP * index - sp(2000);
            // Up to just before the next strip.
            let right = left + STRIP - Length::from_units(1);
            let (left, right, edge) = (change(left), change(right), change(edge));
            result.add(Rect::new(left, edge, right, edge));
        }
        result
    }

    fn range(left: Length, right: Length) -> std::ops::Range<usize> {
        // Things can stick out a little to the left of the system.
        let index = |x: Length| {
            let strip = (x + sp(2000)).units().div_euclid(STRIP.units());
            usize::try_from(strip).unwrap_or(0)
        };
        index(left)..index(right) + 1
    }

    fn outer(&self, a: Length, b: Length) -> Length {
        if self.above { a.min(b) } else { a.max(b) }
    }

    pub(crate) fn add(&mut self, area: Rect) {
        let range = Self::range(area.left, area.right);
        if self.strips.len() < range.end {
            self.strips.resize(range.end, None);
        }
        let edge = if self.above { area.top } else { area.bottom };
        for index in range {
            let known = self.strips[index].unwrap_or(edge);
            self.strips[index] = Some(self.outer(known, edge));
        }
    }

    /// The outermost height between two places, if anything is there.
    pub(crate) fn edge(&self, left: Length, right: Length) -> Option<Length> {
        let range = Self::range(left, right);
        let end = range.end.min(self.strips.len());
        let strips = self.strips.get(range.start..end)?;
        strips
            .iter()
            .flatten()
            .copied()
            .reduce(|a, b| self.outer(a, b))
    }

    /// The outermost height of all.
    pub(crate) fn outermost(&self) -> Option<Length> {
        let strips = self.strips.iter().flatten().copied();
        strips.reduce(|a, b| self.outer(a, b))
    }

    /// The distance between the zero lines of two staves at which what hangs
    /// below the upper one just touches what stands on the lower one.
    pub(crate) fn touching(below: &Self, above: &Self) -> Length {
        let pairs = below.strips.iter().zip(&above.strips);
        pairs
            .filter_map(|(below, above)| Some((*below)? - (*above)?))
            .max()
            .unwrap_or(Length::ZERO)
    }
}

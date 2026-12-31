//! Clefs, key signatures, time signatures and barlines.

use melodia_model::{
    Alteration, Barline, Clef, ClefSign, Element, Engraving, KeySignature, Length, TimePart,
    TimeSignature, TimeSymbol,
};
use melodia_text::smufl;

use crate::Point;
use crate::ink::{Ink, Rect, sp, symbol_advance, symbol_box, y_of};
use crate::page::Size;

/// The symbol of a clef, and the line it is on.
fn clef_symbol(clef: Clef) -> (char, i32) {
    let symbol = match (clef.sign, clef.octave) {
        (ClefSign::G, -2) => smufl::G_CLEF_15MB,
        (ClefSign::G, -1) => smufl::G_CLEF_8VB,
        (ClefSign::G, 1) => smufl::G_CLEF_8VA,
        (ClefSign::G, 2) => smufl::G_CLEF_15MA,
        (ClefSign::G, _) => smufl::G_CLEF,
        (ClefSign::F, -2) => smufl::F_CLEF_15MB,
        (ClefSign::F, -1) => smufl::F_CLEF_8VB,
        (ClefSign::F, 1) => smufl::F_CLEF_8VA,
        (ClefSign::F, 2) => smufl::F_CLEF_15MA,
        (ClefSign::F, _) => smufl::F_CLEF,
        (ClefSign::C, _) => smufl::C_CLEF,
        (ClefSign::Percussion, _) => smufl::UNPITCHED_CLEF,
        (ClefSign::Tab, _) => smufl::TAB_CLEF,
    };
    (symbol, (i32::from(clef.line) - 3) * 2)
}

pub(crate) fn clef_box(clef: Clef, size: u16) -> Rect {
    let (symbol, position) = clef_symbol(clef);
    symbol_box(symbol, size).moved(Length::ZERO, y_of(position))
}

pub(crate) fn draw_clef(ink: &mut Ink, element: Element, clef: Clef, x: Length, size: u16) -> Rect {
    let (symbol, position) = clef_symbol(clef);
    let at = Point {
        x,
        y: y_of(position),
    };
    ink.symbol(Some(element), symbol, at, size)
}

/// The accidentals of a key signature with their staff positions.
///
/// A key without sharps or flats shows naturals for what the old one had.
fn key_accidentals(
    key: KeySignature,
    old: Option<KeySignature>,
    clef: Clef,
) -> Vec<(Alteration, i32)> {
    // Staff positions in the treble clef, in the order they are added.
    const SHARPS: [i32; 7] = [4, 1, 5, 2, -1, 3, 0];
    const FLATS: [i32; 7] = [0, 3, -1, 2, -2, 1, -3];
    if matches!(clef.sign, ClefSign::Percussion | ClefSign::Tab) {
        return Vec::new();
    }
    let (fifths, alteration) = match (key.fifths, old) {
        (0, Some(old)) => (old.fifths, Alteration::NATURAL),
        (fifths, _) => {
            let alteration = if fifths > 0 {
                Alteration::SHARP
            } else {
                Alteration::FLAT
            };
            (fifths, alteration)
        }
    };
    // Other clefs move the same letters by up to three positions.
    let shift = (30 - clef.bottom_line() + 3).rem_euclid(7) - 3;
    let places = if fifths > 0 { SHARPS } else { FLATS };
    places
        .into_iter()
        .take(usize::from(fifths.unsigned_abs()))
        .map(|place| {
            let mut position = place + shift;
            // Sharps would leave the staff in the tenor clef.
            if fifths > 0 && shift == 1 && position > 4 {
                position -= 7;
            }
            (alteration, position)
        })
        .collect()
}

pub(crate) fn key_width(key: KeySignature, old: Option<KeySignature>, clef: Clef) -> Length {
    let mut ink = Ink::default();
    let element = Element::Signature(0.into(), 0.into());
    draw_key(&mut ink, element, (key, old), clef, Length::ZERO)
        .map_or(Length::ZERO, |area| area.right)
}

pub(crate) fn draw_key(
    ink: &mut Ink,
    element: Element,
    (key, old): (KeySignature, Option<KeySignature>),
    clef: Clef,
    mut x: Length,
) -> Option<Rect> {
    let mut area: Option<Rect> = None;
    for (alteration, position) in key_accidentals(key, old, clef) {
        let symbol = crate::chord::accidental_symbol(alteration);
        let at = Point {
            x,
            y: y_of(position),
        };
        let own = ink.symbol(Some(element), symbol, at, 100);
        area = Some(area.map_or(own, |area| area.union(own)));
        x += symbol_advance(symbol, 100);
        if alteration == Alteration::NATURAL {
            x += sp(15);
        }
    }
    area
}

/// Draws a time signature on one staff and returns its width.
pub(crate) fn draw_time(
    ink: &mut Ink,
    element: Option<Element>,
    time: &TimeSignature,
    x: Length,
) -> Length {
    let mut single = |symbol| {
        let area = ink.symbol(element, symbol, Point { x, y: sp(200) }, 100);
        area.right - x
    };
    match &time.symbol {
        TimeSymbol::Common => single(smufl::TIME_COMMON),
        TimeSymbol::Cut => single(smufl::TIME_CUT),
        TimeSymbol::Hidden => Length::ZERO,
        TimeSymbol::As(shown) => draw_time(ink, element, shown, x),
        TimeSymbol::Numbers => {
            let mut right = x;
            for (number, part) in time.parts.iter().enumerate() {
                if number > 0 {
                    let plus = smufl::TIME_PLUS;
                    right += sp(20);
                    ink.symbol(
                        element,
                        plus,
                        Point {
                            x: right,
                            y: sp(200),
                        },
                        100,
                    );
                    right += symbol_advance(plus, 100) + sp(20);
                }
                right += draw_fraction(ink, element, part, right);
            }
            right - x
        }
    }
}

fn draw_fraction(ink: &mut Ink, element: Option<Element>, part: &TimePart, x: Length) -> Length {
    let digits = |number: u32| -> Vec<char> {
        let text = number.to_string();
        text.chars()
            .filter_map(|digit| digit.to_digit(10))
            .map(|digit| smufl::nth(smufl::TIME_0, digit))
            .collect()
    };
    let mut above = Vec::new();
    for (number, &count) in part.counts.iter().enumerate() {
        if number > 0 {
            above.push(smufl::TIME_PLUS);
        }
        above.extend(digits(u32::from(count)));
    }
    let unit = part.unit.length().denominator();
    let below = digits(u32::try_from(unit).unwrap_or(1));
    let width = |symbols: &[char]| -> Length {
        symbols
            .iter()
            .map(|&symbol| symbol_advance(symbol, 100))
            .sum()
    };
    let full = width(&above).max(width(&below));
    for (symbols, y) in [(above, sp(100)), (below, sp(300))] {
        let mut x = x + (full - width(&symbols)) / 2;
        for symbol in symbols {
            ink.symbol(element, symbol, Point { x, y }, 100);
            x += symbol_advance(symbol, 100);
        }
    }
    full
}

/// The parts of a barline from left to right: thick lines, thin lines and dots.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BarPart {
    Thin,
    Thick,
    Dashed,
    Dotted,
    Dots,
}

/// A barline together with the repeats at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BarlineLook {
    pub(crate) style: Barline,
    pub(crate) repeat_end: bool,
    pub(crate) repeat_start: bool,
}

impl BarlineLook {
    fn parts(self) -> Vec<BarPart> {
        use BarPart::{Dashed, Dots, Dotted, Thick, Thin};
        match (self.repeat_end, self.repeat_start) {
            (true, true) => vec![Dots, Thin, Thick, Thin, Dots],
            (true, false) => vec![Dots, Thin, Thick],
            (false, true) => vec![Thick, Thin, Dots],
            (false, false) => match self.style {
                Barline::Normal | Barline::Tick | Barline::Short => vec![Thin],
                Barline::Double => vec![Thin, Thin],
                Barline::Final => vec![Thin, Thick],
                Barline::Heavy => vec![Thick],
                Barline::Dashed => vec![Dashed],
                Barline::Dotted => vec![Dotted],
                Barline::Hidden => vec![],
            },
        }
    }

    /// Every part with its left edge.
    fn places(self, engraving: &Engraving) -> (Vec<(BarPart, Length)>, Length) {
        let mut x = Length::ZERO;
        let mut before: Option<BarPart> = None;
        let mut places = Vec::new();
        for part in self.parts() {
            if let Some(before) = before {
                let near_dots = before == BarPart::Dots || part == BarPart::Dots;
                x += if near_dots {
                    engraving.repeat_dot_gap
                } else {
                    engraving.barline_gap
                };
            }
            places.push((part, x));
            x += match part {
                BarPart::Thin | BarPart::Dashed | BarPart::Dotted => engraving.thin_barline,
                BarPart::Thick => engraving.thick_barline,
                BarPart::Dots => symbol_box(smufl::REPEAT_DOT, 100).right,
            };
            before = Some(part);
        }
        (places, x)
    }

    pub(crate) fn width(self, engraving: &Engraving) -> Length {
        self.places(engraving).1
    }

    /// Draws the lines between two heights, and the dots on the staves that
    /// start at `staves` and have that size.
    pub(crate) fn draw(
        self,
        ink: &mut Ink,
        x: Length,
        (top, bottom): (Length, Length),
        staves: &[(Length, Size)],
        engraving: &Engraving,
    ) {
        let (top, bottom) = match self.style {
            Barline::Tick if !self.repeat_end && !self.repeat_start => (top - sp(50), top + sp(50)),
            Barline::Short if !self.repeat_end && !self.repeat_start => {
                (top + sp(100), bottom - sp(100))
            }
            _ => (top, bottom),
        };
        for (part, left) in self.places(engraving).0 {
            let thickness = if part == BarPart::Thick {
                engraving.thick_barline
            } else {
                engraving.thin_barline
            };
            let middle = x + left + thickness / 2;
            match part {
                BarPart::Thin | BarPart::Thick => {
                    ink.upright(None, middle, (top, bottom), thickness);
                }
                BarPart::Dashed | BarPart::Dotted => {
                    let (dash, gap) = if part == BarPart::Dashed {
                        (sp(60), sp(40))
                    } else {
                        (thickness, sp(50) - thickness)
                    };
                    let mut y = top;
                    while y < bottom {
                        ink.upright(None, middle, (y, (y + dash).min(bottom)), thickness);
                        y += dash + gap;
                    }
                }
                BarPart::Dots => {
                    for &(staff, size) in staves {
                        for position in [1, -1] {
                            let y = staff + size.on_paper(y_of(position));
                            let at = Point { x: x + left, y };
                            ink.symbol(None, smufl::REPEAT_DOT, at, 100);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use melodia_model::{Mode, Step};

    fn letter(position: i32, clef: Clef) -> Step {
        let diatonic = clef.bottom_line() + 4 + position;
        Step::ALL[usize::try_from(diatonic.rem_euclid(7)).unwrap()]
    }

    #[test]
    fn key_signatures_mark_the_right_notes_in_every_clef() {
        for clef in [Clef::TREBLE, Clef::BASS, Clef::ALTO, Clef::TENOR] {
            for fifths in -7..=7 {
                let key = KeySignature {
                    fifths,
                    mode: Mode::Major,
                };
                let marked = key_accidentals(key, None, clef);
                assert_eq!(marked.len(), usize::from(fifths.unsigned_abs()));
                for (alteration, position) in marked {
                    assert_eq!(key.alteration(letter(position, clef)), alteration);
                    assert!((-5..=5).contains(&position), "{clef:?} {position}");
                }
            }
        }
    }
}

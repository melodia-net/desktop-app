//! Measurement units that someone can type in any field.

use melodia_model::Length;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Evpu,
    Inches,
    Centimetres,
    Points,
    Picas,
    Spaces,
}

impl Unit {
    pub(crate) const ALL: [Self; 6] = [
        Self::Evpu,
        Self::Inches,
        Self::Centimetres,
        Self::Points,
        Self::Picas,
        Self::Spaces,
    ];

    /// The key of its name in the translation files.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Evpu => "unit-evpu",
            Self::Inches => "unit-inches",
            Self::Centimetres => "unit-centimetres",
            Self::Points => "unit-points",
            Self::Picas => "unit-picas",
            Self::Spaces => "unit-spaces",
        }
    }

    fn evpu(self) -> f64 {
        match self {
            Self::Evpu => 1.0,
            Self::Inches => 288.0,
            Self::Centimetres => 288.0 / 2.54,
            Self::Points => 4.0,
            Self::Picas => 48.0,
            Self::Spaces => 24.0,
        }
    }

    fn from_suffix(suffix: &str) -> Option<Self> {
        Some(match suffix {
            "e" | "evpu" => Self::Evpu,
            "i" | "in" | "\"" => Self::Inches,
            "c" | "cm" => Self::Centimetres,
            "pt" => Self::Points,
            "p" | "pi" => Self::Picas,
            "s" | "sp" => Self::Spaces,
            _ => return None,
        })
    }

    /// Writes a length in this unit, such as "0.25".
    pub(crate) fn format(self, length: Length, decimal: char) -> String {
        let value = f64::from(length.units()) / 64.0 / self.evpu();
        // Nobody wants to read 21.0001 where 21 means the same length.
        let written = |decimals: &usize| {
            let number = format!("{value:.decimals$}");
            let read = self.parse(&number)?;
            ((read - length).abs() <= Length::from_units(1)).then_some(number)
        };
        let number = (0..=4).find_map(|decimals| written(&decimals));
        let number = number.unwrap_or_else(|| format!("{value:.4}"));
        let number = if number == "-0" { "0" } else { &number };
        number.replace('.', &decimal.to_string())
    }

    /// Reads a length. A unit typed after the number, as in "2 cm", wins over
    /// this one. A decimal comma and a decimal point both work.
    pub(crate) fn parse(self, text: &str) -> Option<Length> {
        let text = text.trim().to_lowercase();
        let end = text
            .find(|c: char| !(c.is_ascii_digit() || "+-.,".contains(c)))
            .unwrap_or(text.len());
        let (number, suffix) = text.split_at(end);
        let unit = match suffix.trim() {
            "" => self,
            suffix => Self::from_suffix(suffix)?,
        };
        let number: f64 = number.replace(',', ".").parse().ok()?;
        let units = (number * unit.evpu() * 64.0).round();
        // Longer than any paper, and safe to add up in layout.
        const LIMIT: f64 = 10_000_000.0;
        #[expect(clippy::cast_possible_truncation, reason = "checked against the limit")]
        (units.abs() <= LIMIT).then(|| Length::from_units(units as i32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_numbers_with_a_point_or_a_comma() {
        let quarter_inch = Some(Length::from_evpu(72));
        assert_eq!(Unit::Inches.parse("0.25"), quarter_inch);
        assert_eq!(Unit::Inches.parse(" 0,25 "), quarter_inch);
        assert_eq!(Unit::Inches.parse(",25"), quarter_inch);
        assert_eq!(Unit::Inches.parse("-1"), Some(Length::from_evpu(-288)));
    }

    #[test]
    fn a_typed_unit_wins() {
        assert_eq!(Unit::Evpu.parse("2,54 cm"), Some(Length::from_evpu(288)));
        assert_eq!(Unit::Centimetres.parse("12e"), Some(Length::from_evpu(12)));
        assert_eq!(Unit::Inches.parse("1.5s"), Some(Length::from_evpu(36)));
    }

    #[test]
    fn rejects_what_is_not_a_length() {
        for text in ["", "abc", "1,2,3", "4 parsecs", "99999999999", "-"] {
            assert_eq!(Unit::Evpu.parse(text), None, "{text}");
        }
    }

    #[test]
    fn writing_and_reading_gives_the_same_length() {
        for unit in Unit::ALL {
            assert_eq!(Unit::Centimetres.format(Length::from_mm(210), ','), "21");
            for units in [0, 1, -1, 63, 4608, 152_391] {
                let length = Length::from_units(units);
                let text = unit.format(length, ',');
                let error = unit.parse(&text).unwrap().units() - units;
                // Inches with four decimals are a little coarser than a unit.
                assert!(error.abs() <= 1, "{units} as {text} {unit:?}");
            }
        }
    }
}

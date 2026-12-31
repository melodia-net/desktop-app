use std::ops::{Add, Mul, Sub};

/// A distance on the page, stored as a whole number of 1/64 EVPU.
///
/// An EVPU is 1/288 inch, the unit Finale uses, and 1/64 EVPU is the finest
/// step Finale stores. Whole numbers keep imported positions exact and make
/// layout identical on every platform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Length(i32);

impl Length {
    const UNITS_PER_EVPU: i32 = 64;
    const UNITS_PER_INCH: i32 = 288 * Self::UNITS_PER_EVPU;

    /// No distance.
    pub const ZERO: Self = Self(0);

    /// Creates a length from a count of 1/64 EVPU.
    #[must_use]
    pub const fn from_units(units: i32) -> Self {
        Self(units)
    }

    /// Creates a length from a whole number of EVPU.
    #[must_use]
    pub const fn from_evpu(evpu: i32) -> Self {
        Self(evpu * Self::UNITS_PER_EVPU)
    }

    /// Creates a length from whole millimetres, rounded to the nearest unit.
    #[must_use]
    pub const fn from_mm(mm: i32) -> Self {
        // An inch is 25.4 mm, so work in tenths of a millimetre.
        let tenths = mm as i64 * 10 * Self::UNITS_PER_INCH as i64;
        let half = if mm < 0 { -127 } else { 127 };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "exact for any paper size; an i32 of units spans 2.9 km"
        )]
        Self(((tenths + half) / 254) as i32)
    }

    /// The length as a count of 1/64 EVPU.
    #[must_use]
    pub const fn units(self) -> i32 {
        self.0
    }

    /// The length in inches, for drawing only. Layout stays in whole units.
    #[must_use]
    pub fn to_inches(self) -> f64 {
        f64::from(self.0) / f64::from(Self::UNITS_PER_INCH)
    }
}

impl Add for Length {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl Sub for Length {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}

impl Mul<i32> for Length {
    type Output = Self;

    fn mul(self, factor: i32) -> Self {
        Self(self.0 * factor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_inch_is_288_evpu() {
        assert!((Length::from_evpu(288).to_inches() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn millimetres_round_to_the_nearest_unit() {
        assert_eq!(Length::from_mm(254), Length::from_evpu(2880));
        // 210 mm is 152,390.55 units.
        assert_eq!(Length::from_mm(210).units(), 152_391);
        assert_eq!(Length::from_mm(-210).units(), -152_391);
    }
}

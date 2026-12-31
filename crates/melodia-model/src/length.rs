use std::iter::Sum;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

/// A distance on the page, stored as a whole number of 1/64 EVPU.
///
/// An EVPU is 1/288 inch, the unit Finale uses, and 1/64 EVPU is the finest
/// step Finale stores. Whole numbers keep imported positions exact and make
/// layout identical on every platform.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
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

    /// The length without its sign.
    #[must_use]
    pub const fn abs(self) -> Self {
        Self(self.0.abs())
    }

    /// The length times a ratio, rounded to the nearest unit, with halves away
    /// from zero.
    ///
    /// # Panics
    /// Panics if the denominator is not positive.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a distance on a page is far below the limit"
    )]
    pub const fn scale(self, numerator: i32, denominator: i32) -> Self {
        assert!(denominator > 0, "a ratio needs a positive denominator");
        let product = self.0 as i64 * numerator as i64;
        let half = (denominator / 2) as i64;
        let rounded = if product < 0 {
            product - half
        } else {
            product + half
        };
        Self((rounded / denominator as i64) as i32)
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

/// Rounds to the nearest unit, with halves away from zero.
impl Div<i32> for Length {
    type Output = Self;

    fn div(self, divisor: i32) -> Self {
        self.scale(divisor.signum(), divisor.abs())
    }
}

impl Neg for Length {
    type Output = Self;

    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl AddAssign for Length {
    fn add_assign(&mut self, other: Self) {
        self.0 += other.0;
    }
}

impl SubAssign for Length {
    fn sub_assign(&mut self, other: Self) {
        self.0 -= other.0;
    }
}

impl Sum for Length {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, Add::add)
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

    #[test]
    fn scaling_rounds_the_same_way_on_both_sides_of_zero() {
        let length = Length::from_units(5);
        assert_eq!(length / 2, Length::from_units(3));
        assert_eq!(-length / 2, Length::from_units(-3));
        assert_eq!(length / -2, Length::from_units(-3));
        assert_eq!(length.scale(2, 3), Length::from_units(3));
    }
}

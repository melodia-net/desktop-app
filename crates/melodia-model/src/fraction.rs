use std::cmp::Ordering;
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

/// An exact amount of musical time, as a fraction of a whole note.
///
/// A quarter note is 1/4. The same type holds durations and positions within a
/// measure, so tuplets never drift. It is always in lowest terms.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Fraction {
    numerator: i64,
    denominator: i64,
}

impl Fraction {
    /// No time at all, or the start of a measure.
    pub const ZERO: Self = Self {
        numerator: 0,
        denominator: 1,
    };
    /// A whole note.
    pub const WHOLE: Self = Self {
        numerator: 1,
        denominator: 1,
    };
    /// A quarter note.
    pub const QUARTER: Self = Self {
        numerator: 1,
        denominator: 4,
    };

    /// Creates a fraction in lowest terms.
    ///
    /// # Panics
    /// Panics if the denominator is zero, or if the result does not fit. Check
    /// numbers that come from a file with [`Fraction::checked_new`].
    #[must_use]
    pub fn new(numerator: i64, denominator: i64) -> Self {
        Self::reduce(i128::from(numerator), i128::from(denominator))
            .expect("a fraction needs a denominator other than zero")
    }

    /// Creates a fraction, or nothing if the denominator is zero.
    #[must_use]
    pub fn checked_new(numerator: i64, denominator: i64) -> Option<Self> {
        Self::reduce(i128::from(numerator), i128::from(denominator))
    }

    /// The top number. It carries the sign.
    #[must_use]
    pub const fn numerator(self) -> i64 {
        self.numerator
    }

    /// The bottom number. It is always positive.
    #[must_use]
    pub const fn denominator(self) -> i64 {
        self.denominator
    }

    /// The largest whole number that is not above this fraction.
    #[must_use]
    pub const fn floor(self) -> i64 {
        self.numerator.div_euclid(self.denominator)
    }

    /// The nearest approximation, for playback clocks and drawing only.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "musical fractions have small numbers"
    )]
    pub fn to_f64(self) -> f64 {
        self.numerator as f64 / self.denominator as f64
    }

    fn reduce(numerator: i128, denominator: i128) -> Option<Self> {
        if denominator == 0 {
            return None;
        }
        // Nearly always the numbers are small, and then this is much quicker.
        if let (Ok(numerator), Ok(denominator)) =
            (i32::try_from(numerator), i32::try_from(denominator))
            && denominator > 0
        {
            let divisor = quick_gcd(numerator.unsigned_abs(), denominator.unsigned_abs());
            return Some(Self {
                numerator: i64::from(numerator) / i64::from(divisor),
                denominator: i64::from(denominator) / i64::from(divisor),
            });
        }
        let divisor = gcd(numerator, denominator) * denominator.signum();
        Some(Self {
            numerator: i64::try_from(numerator / divisor).ok()?,
            denominator: i64::try_from(denominator / divisor).ok()?,
        })
    }

    fn exact(numerator: i128, denominator: i128) -> Self {
        Self::reduce(numerator, denominator).expect("musical time out of range")
    }
}

/// The greatest common divisor by halving, where `b` is not zero.
fn quick_gcd(mut a: u32, mut b: u32) -> u32 {
    if a == 0 {
        return b;
    }
    let shared = (a | b).trailing_zeros();
    a >>= a.trailing_zeros();
    while b != 0 {
        b >>= b.trailing_zeros();
        if a > b {
            (a, b) = (b, a);
        }
        b -= a;
    }
    a << shared
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Default for Fraction {
    fn default() -> Self {
        Self::ZERO
    }
}

impl fmt::Debug for Fraction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for Fraction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.numerator, self.denominator)
    }
}

impl From<Fraction> for String {
    fn from(fraction: Fraction) -> Self {
        fraction.to_string()
    }
}

/// Reads what [`Display`](fmt::Display) writes, such as `3/8`.
impl TryFrom<String> for Fraction {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        // Far more than music needs, and far less than would overflow.
        const MOST: u64 = 1 << 40;
        let fits = |number: &i64| number.unsigned_abs() <= MOST;
        let (top, bottom) = text.split_once('/').ok_or("a fraction needs a slash")?;
        let number = |text: &str| text.parse().ok().filter(fits);
        number(top)
            .zip(number(bottom))
            .and_then(|(top, bottom)| Self::checked_new(top, bottom))
            .ok_or("not a usable fraction")
    }
}

impl From<i64> for Fraction {
    fn from(whole_notes: i64) -> Self {
        Self {
            numerator: whole_notes,
            denominator: 1,
        }
    }
}

impl Ord for Fraction {
    fn cmp(&self, other: &Self) -> Ordering {
        let left = i128::from(self.numerator) * i128::from(other.denominator);
        let right = i128::from(other.numerator) * i128::from(self.denominator);
        left.cmp(&right)
    }
}

impl PartialOrd for Fraction {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Add for Fraction {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        let (a, b) = (i128::from(self.numerator), i128::from(self.denominator));
        let (c, d) = (i128::from(other.numerator), i128::from(other.denominator));
        Self::exact(a * d + c * b, b * d)
    }
}

impl Neg for Fraction {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            numerator: -self.numerator,
            denominator: self.denominator,
        }
    }
}

impl Sub for Fraction {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self + -other
    }
}

impl Mul for Fraction {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self::exact(
            i128::from(self.numerator) * i128::from(other.numerator),
            i128::from(self.denominator) * i128::from(other.denominator),
        )
    }
}

impl Mul<i64> for Fraction {
    type Output = Self;

    fn mul(self, factor: i64) -> Self {
        self * Self::from(factor)
    }
}

/// Panics when dividing by zero, like whole numbers.
impl Div for Fraction {
    type Output = Self;

    fn div(self, other: Self) -> Self {
        assert!(other.numerator != 0, "division by zero");
        Self::exact(
            i128::from(self.numerator) * i128::from(other.denominator),
            i128::from(self.denominator) * i128::from(other.numerator),
        )
    }
}

impl AddAssign for Fraction {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl SubAssign for Fraction {
    fn sub_assign(&mut self, other: Self) {
        *self = *self - other;
    }
}

impl Sum for Fraction {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, Add::add)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_in_lowest_terms_with_a_positive_denominator() {
        assert_eq!(Fraction::new(6, 8), Fraction::new(3, 4));
        assert_eq!(Fraction::new(1, -4), Fraction::new(-1, 4));
        assert_eq!(Fraction::new(0, -7), Fraction::ZERO);
        assert_eq!(Fraction::checked_new(1, 0), None);
        assert_eq!(Fraction::checked_new(1, i64::MIN), None);
    }

    #[test]
    fn calculates_exactly() {
        let third: Fraction = std::iter::repeat_n(Fraction::new(1, 12), 3).sum();
        assert_eq!(third, Fraction::QUARTER);
        assert_eq!(
            Fraction::new(1, 2) / Fraction::new(3, 2),
            Fraction::new(1, 3)
        );
        assert!(Fraction::new(1, 3) > Fraction::new(5, 16));
        assert_eq!(Fraction::new(-1, 4).floor(), -1);
    }
}

use serde::{Deserialize, Serialize};

use crate::{Fraction, is_default};

/// The written shape of a note or rest, without dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum NoteValue {
    N4096th,
    N2048th,
    N1024th,
    N512th,
    N256th,
    N128th,
    N64th,
    N32nd,
    N16th,
    Eighth,
    Quarter,
    Half,
    Whole,
    /// Two whole notes.
    Breve,
    /// Four whole notes.
    Longa,
    /// Eight whole notes.
    Maxima,
}

impl NoteValue {
    /// All values, from the shortest.
    pub const ALL: [Self; 16] = [
        Self::N4096th,
        Self::N2048th,
        Self::N1024th,
        Self::N512th,
        Self::N256th,
        Self::N128th,
        Self::N64th,
        Self::N32nd,
        Self::N16th,
        Self::Eighth,
        Self::Quarter,
        Self::Half,
        Self::Whole,
        Self::Breve,
        Self::Longa,
        Self::Maxima,
    ];

    /// How long the value lasts.
    #[must_use]
    pub fn length(self) -> Fraction {
        Fraction::new(1 << self as i64, 4096)
    }

    /// The number of flags or beams: 1 for an eighth note.
    #[must_use]
    pub const fn flags(self) -> u8 {
        (Self::Quarter as u8).saturating_sub(self as u8)
    }

    /// Whether the note has a stem.
    #[must_use]
    pub const fn has_stem(self) -> bool {
        (self as u8) < Self::Whole as u8
    }
}

/// A written duration: a note value with its dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Duration {
    /// The shape of the note or rest.
    pub value: NoteValue,
    /// How many dots follow it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dots: u8,
}

impl Duration {
    /// Creates a duration with dots.
    #[must_use]
    pub const fn dotted(value: NoteValue, dots: u8) -> Self {
        Self { value, dots }
    }

    /// How long it lasts as written, outside any tuplet.
    #[must_use]
    pub fn length(self) -> Fraction {
        // Each dot adds half of what the one before it added.
        let halves = 1i64 << self.dots.min(32);
        self.value.length() * Fraction::new(2 * halves - 1, halves)
    }

    /// The one written duration that lasts exactly this long, if there is one.
    #[must_use]
    pub fn from_length(length: Fraction) -> Option<Self> {
        NoteValue::ALL.into_iter().rev().find_map(|value| {
            (0..=4)
                .map(|dots| Self { value, dots })
                .find(|duration| duration.length() == length)
        })
    }
}

impl From<NoteValue> for Duration {
    fn from(value: NoteValue) -> Self {
        Self { value, dots: 0 }
    }
}

/// A tuplet that begins on an entry: `count` units in the time of
/// `normal_count` normal units.
///
/// It covers entries until `count` units are used up. Tuplets that begin on the
/// same entry are listed from the outside in, and an inner one counts towards
/// the outer one with the time it really takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tuplet {
    /// The number of units played, such as 3 in a triplet.
    pub count: u16,
    /// The unit that is played.
    pub unit: Duration,
    /// The number of units whose time it takes, such as 2 in a triplet.
    pub normal_count: u16,
    /// The unit whose time it takes. Usually the same as `unit`.
    pub normal_unit: Duration,
    /// What is printed with it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub number: TupletNumber,
    /// Whether a bracket is printed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bracket: TupletBracket,
    /// The side it is on.
    #[serde(default, skip_serializing_if = "is_default")]
    pub placement: Placement,
}

impl Tuplet {
    /// Creates a tuplet with automatic appearance. A triplet of eighth notes is
    /// `Tuplet::new(3, 2, NoteValue::Eighth)`.
    #[must_use]
    pub fn new(count: u16, normal_count: u16, unit: impl Into<Duration>) -> Self {
        let unit = unit.into();
        Self {
            count,
            unit,
            normal_count,
            normal_unit: unit,
            number: TupletNumber::Count,
            bracket: TupletBracket::Auto,
            placement: Placement::Auto,
        }
    }

    /// The written time that it covers.
    #[must_use]
    pub fn written_length(&self) -> Fraction {
        self.unit.length() * i64::from(self.count)
    }

    /// The time that it really takes.
    #[must_use]
    pub fn real_length(&self) -> Fraction {
        self.normal_unit.length() * i64::from(self.normal_count)
    }

    /// Real time divided by written time: 2/3 for a triplet.
    #[must_use]
    pub fn ratio(&self) -> Fraction {
        if self.count == 0 {
            return Fraction::WHOLE;
        }
        self.real_length() / self.written_length()
    }
}

/// What is printed with a tuplet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TupletNumber {
    /// Nothing.
    Hidden,
    /// The number of units, such as 3.
    #[default]
    Count,
    /// The ratio, such as 3:2.
    Ratio,
}

/// Whether a tuplet has a bracket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TupletBracket {
    /// Only where no beam already shows the group.
    #[default]
    Auto,
    /// Always.
    Shown,
    /// Never.
    Hidden,
}

/// The side of the notes that something is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum Placement {
    #[default]
    Auto,
    Above,
    Below,
}

/// A time signature. Most have one part with one count: 4/4.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeSignature {
    /// The parts, added together: 2/4 + 3/8 has two.
    #[serde(default, skip_serializing_if = "is_default")]
    pub parts: Vec<TimePart>,
    /// What is printed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub symbol: TimeSymbol,
}

/// One part of a time signature.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimePart {
    /// The counts above, added together: 3+2/8 has two.
    #[serde(default, skip_serializing_if = "is_default")]
    pub counts: Vec<u16>,
    /// The unit below.
    pub unit: NoteValue,
}

/// How a time signature is printed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeSymbol {
    /// As numbers.
    #[default]
    Numbers,
    /// The C of common time.
    Common,
    /// The crossed C of cut time.
    Cut,
    /// Not printed.
    Hidden,
    /// Printed as another time signature.
    As(Box<TimeSignature>),
}

impl TimeSignature {
    /// Creates a time signature such as 3/4.
    #[must_use]
    pub fn new(count: u16, unit: NoteValue) -> Self {
        Self {
            parts: vec![TimePart {
                counts: vec![count],
                unit,
            }],
            symbol: TimeSymbol::Numbers,
        }
    }

    /// The length of a full measure.
    #[must_use]
    pub fn length(&self) -> Fraction {
        self.beats().into_iter().sum()
    }

    /// The length of each beat, in order. Compound time has dotted beats: 6/8
    /// has two of 3/8, and 3/8 has one. Added counts, as in 3+2/8, are a beat each.
    #[must_use]
    pub fn beats(&self) -> Vec<Fraction> {
        let mut beats = Vec::new();
        for part in &self.parts {
            let unit = part.unit.length();
            for &count in &part.counts {
                let compound = count > 3 && count % 3 == 0;
                if part.counts.len() > 1 || (count == 3 && part.unit < NoteValue::Quarter) {
                    beats.push(unit * i64::from(count));
                } else if compound {
                    let beat = unit * 3;
                    beats.extend(std::iter::repeat_n(beat, usize::from(count / 3)));
                } else {
                    beats.extend(std::iter::repeat_n(unit, usize::from(count)));
                }
            }
        }
        beats
    }
}

impl Default for TimeSignature {
    fn default() -> Self {
        Self::new(4, NoteValue::Quarter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_add_half_each_time() {
        let quarter = NoteValue::Quarter;
        assert_eq!(Duration::from(quarter).length(), Fraction::new(1, 4));
        assert_eq!(Duration::dotted(quarter, 1).length(), Fraction::new(3, 8));
        assert_eq!(Duration::dotted(quarter, 2).length(), Fraction::new(7, 16));
        assert_eq!(
            Duration::from_length(Fraction::new(7, 16)),
            Some(Duration::dotted(quarter, 2))
        );
        assert_eq!(Duration::from_length(Fraction::new(5, 8)), None);
    }

    #[test]
    fn values_know_their_flags_and_stems() {
        assert_eq!(NoteValue::Half.flags(), 0);
        assert_eq!(NoteValue::Eighth.flags(), 1);
        assert_eq!(NoteValue::N1024th.flags(), 8);
        assert!(NoteValue::Half.has_stem());
        assert!(!NoteValue::Whole.has_stem());
    }

    #[test]
    fn beats_follow_the_time_signature() {
        let beats = |count, unit| TimeSignature::new(count, unit).beats();
        assert_eq!(beats(3, NoteValue::Quarter), [Fraction::QUARTER; 3]);
        assert_eq!(beats(6, NoteValue::Eighth), [Fraction::new(3, 8); 2]);
        assert_eq!(beats(3, NoteValue::Eighth), [Fraction::new(3, 8)]);

        let mut five = TimeSignature::new(3, NoteValue::Eighth);
        five.parts[0].counts.push(2);
        assert_eq!(five.beats(), [Fraction::new(3, 8), Fraction::QUARTER]);
        assert_eq!(five.length(), Fraction::new(5, 8));
    }
}

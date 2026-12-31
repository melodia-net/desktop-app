use serde::{Deserialize, Serialize};

/// The seven note names, from C upwards.
use crate::is_default;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum Step {
    C,
    D,
    E,
    F,
    G,
    A,
    B,
}

impl Step {
    /// All steps, from C upwards.
    pub const ALL: [Self; 7] = [
        Self::C,
        Self::D,
        Self::E,
        Self::F,
        Self::G,
        Self::A,
        Self::B,
    ];

    /// Semitones above C.
    #[must_use]
    pub const fn semitones(self) -> i32 {
        [0, 2, 4, 5, 7, 9, 11][self as usize]
    }

    /// Place in the circle of fifths: F is -1, C is 0, G is 1.
    const fn fifths(self) -> i32 {
        [0, 2, 4, -1, 1, 3, 5][self as usize]
    }
}

/// How far a note is raised or lowered from its step.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct Alteration {
    quarter_tones: i8,
}

impl Alteration {
    /// Lowered by two semitones.
    pub const DOUBLE_FLAT: Self = Self::semitones(-2);
    /// Lowered by a semitone.
    pub const FLAT: Self = Self::semitones(-1);
    /// Not altered.
    pub const NATURAL: Self = Self::semitones(0);
    /// Raised by a semitone.
    pub const SHARP: Self = Self::semitones(1);
    /// Raised by two semitones.
    pub const DOUBLE_SHARP: Self = Self::semitones(2);

    /// Creates an alteration from whole semitones.
    #[must_use]
    pub const fn semitones(semitones: i8) -> Self {
        Self {
            quarter_tones: semitones.saturating_mul(2),
        }
    }

    /// Creates an alteration from quarter tones, for microtonal music.
    #[must_use]
    pub const fn quarter_tones(quarter_tones: i8) -> Self {
        Self { quarter_tones }
    }

    /// The alteration in quarter tones: 2 for a sharp.
    #[must_use]
    pub const fn in_quarter_tones(self) -> i8 {
        self.quarter_tones
    }
}

/// A sounding pitch with its spelling. C sharp and D flat are different.
///
/// Scores always store what is heard. The written pitch of a transposing
/// instrument, or of notes under an 8va line, is worked out when it is drawn.
/// That way a score and its linked parts share the same notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pitch {
    /// The note name.
    pub step: Step,
    /// How the step is raised or lowered.
    #[serde(default, skip_serializing_if = "is_default")]
    pub alteration: Alteration,
    /// The octave, which starts at C. Middle C is C4.
    pub octave: i8,
}

impl Pitch {
    /// Creates a pitch. Middle C is `Pitch::new(Step::C, Alteration::NATURAL, 4)`.
    #[must_use]
    pub const fn new(step: Step, alteration: Alteration, octave: i8) -> Self {
        Self {
            step,
            alteration,
            octave,
        }
    }

    /// Steps above C0, ignoring alterations. Middle C is 28.
    #[must_use]
    pub const fn diatonic(self) -> i32 {
        self.octave as i32 * 7 + self.step as i32
    }

    /// Quarter tones on the MIDI scale: twice the MIDI key. Middle C is 120.
    #[must_use]
    pub const fn midi_quarter_tones(self) -> i32 {
        let key = (self.octave as i32 + 1) * 12 + self.step.semitones();
        key * 2 + self.alteration.quarter_tones as i32
    }

    /// The pitch moved by an interval, keeping its spelling consistent.
    #[must_use]
    pub fn transposed(self, by: Interval) -> Self {
        let diatonic = self.diatonic() + by.steps;
        let natural = Self::natural(diatonic);
        let target = self.midi_quarter_tones() + by.semitones * 2;
        let alteration = target - natural.midi_quarter_tones();
        Self {
            alteration: Alteration::quarter_tones(
                i8::try_from(alteration).unwrap_or(if alteration < 0 { i8::MIN } else { i8::MAX }),
            ),
            ..natural
        }
    }

    fn natural(diatonic: i32) -> Self {
        let index = usize::try_from(diatonic.rem_euclid(7)).unwrap_or(0);
        let octave = diatonic.div_euclid(7);
        Self {
            step: Step::ALL[index],
            alteration: Alteration::NATURAL,
            octave: i8::try_from(octave).unwrap_or(if octave < 0 { i8::MIN } else { i8::MAX }),
        }
    }
}

/// A distance between two pitches, upwards or downwards.
///
/// A minor third up is 2 steps and 3 semitones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interval {
    /// Staff positions moved. An octave is 7.
    pub steps: i32,
    /// Semitones moved. An octave is 12.
    pub semitones: i32,
}

impl Interval {
    /// No movement.
    pub const UNISON: Self = Self {
        steps: 0,
        semitones: 0,
    };

    /// The same distance the other way.
    #[must_use]
    pub const fn inverted(self) -> Self {
        Self {
            steps: -self.steps,
            semitones: -self.semitones,
        }
    }

    /// How many places a key signature moves around the circle of fifths.
    #[must_use]
    pub const fn fifths(self) -> i32 {
        // A step up is 2 semitones and 2 fifths. Each semitone away from that
        // is worth 7 fifths.
        self.semitones * 7 - self.steps * 12
    }
}

/// Whether a key is major or minor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum Mode {
    #[default]
    Major,
    Minor,
}

/// A key signature, as it sounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeySignature {
    /// The number of sharps, or of flats when negative.
    pub fifths: i8,
    /// Major or minor.
    pub mode: Mode,
}

impl KeySignature {
    /// The alteration this key gives to a step.
    #[must_use]
    pub fn alteration(self, step: Step) -> Alteration {
        // Keys beyond seven sharps or flats alter some steps twice.
        let semitones = (i32::from(self.fifths) + 5 - step.fifths()).div_euclid(7);
        Alteration::semitones(i8::try_from(semitones).unwrap_or(0))
    }

    /// Writes a MIDI key as it is most often written in this key. In C, that is
    /// F and C and G sharp, and B and E flat. A minor key writes its raised
    /// seventh step in the same way.
    #[must_use]
    pub fn spell(self, key: u8) -> Pitch {
        let key = i32::from(key);
        // Twelve places in the circle of fifths hold each key of an octave
        // once: the seven notes of the scale, two below and three above.
        let lowest = i32::from(self.fifths) - 3;
        // Seven semitones are one place.
        let place = lowest + (key * 7 - lowest).rem_euclid(12);
        let alteration = (place + 1).div_euclid(7);
        let index = usize::try_from(place - alteration * 7 + 1).unwrap_or(0);
        let step = [
            Step::F,
            Step::C,
            Step::G,
            Step::D,
            Step::A,
            Step::E,
            Step::B,
        ][index];
        // B sharp and C flat belong to the octave of their step.
        let octave = (key - step.semitones() - alteration).div_euclid(12) - 1;
        let narrow = |number: i32| i8::try_from(number).unwrap_or(0);
        Pitch::new(
            step,
            Alteration::semitones(narrow(alteration)),
            narrow(octave),
        )
    }

    /// The key moved by an interval, as an instrument in B flat reads it.
    /// Keys beyond seven sharps or flats become their simpler equivalent.
    #[must_use]
    pub fn transposed(self, by: Interval) -> Self {
        let mut fifths = i32::from(self.fifths) + by.fifths();
        while fifths > 7 {
            fifths -= 12;
        }
        while fifths < -7 {
            fifths += 12;
        }
        Self {
            fifths: i8::try_from(fifths).unwrap_or(0),
            mode: self.mode,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIDDLE_C: Pitch = Pitch::new(Step::C, Alteration::NATURAL, 4);
    const TONE_UP: Interval = Interval {
        steps: 1,
        semitones: 2,
    };

    #[test]
    fn keys_are_written_as_usual() {
        let written = |fifths, keys: [u8; 12]| {
            let key = KeySignature {
                fifths,
                mode: Mode::Major,
            };
            let names = keys.map(|midi| {
                let pitch = key.spell(midi);
                assert_eq!(pitch.midi_quarter_tones(), i32::from(midi) * 2);
                let sign = match pitch.alteration.in_quarter_tones() {
                    -4 => "bb",
                    -2 => "b",
                    0 => "",
                    2 => "#",
                    _ => "x",
                };
                format!("{:?}{sign}{}", pitch.step, pitch.octave)
            });
            names.join(" ")
        };
        let octave = std::array::from_fn(|key| 60 + u8::try_from(key).unwrap());
        let c = "C4 C#4 D4 Eb4 E4 F4 F#4 G4 G#4 A4 Bb4 B4";
        assert_eq!(written(0, octave), c);
        let e_flat = "C4 Db4 D4 Eb4 E4 F4 Gb4 G4 Ab4 A4 Bb4 B4";
        assert_eq!(written(-3, octave), e_flat);
        let f_sharp = "B#3 C#4 Cx4 D#4 E4 E#4 F#4 Fx4 G#4 A4 A#4 B4";
        assert_eq!(written(6, octave), f_sharp);
        for fifths in -7..=7 {
            written(
                fifths,
                std::array::from_fn(|key| u8::try_from(key).unwrap() * 11),
            );
        }
    }

    #[test]
    fn middle_c_is_midi_key_60() {
        assert_eq!(MIDDLE_C.midi_quarter_tones(), 120);
        let b_sharp = Pitch::new(Step::B, Alteration::SHARP, 3);
        assert_eq!(b_sharp.midi_quarter_tones(), 120);
    }

    #[test]
    fn transposing_keeps_the_spelling() {
        let e = Pitch::new(Step::E, Alteration::NATURAL, 4);
        let f_sharp = Pitch::new(Step::F, Alteration::SHARP, 4);
        assert_eq!(e.transposed(TONE_UP), f_sharp);
        assert_eq!(f_sharp.transposed(TONE_UP.inverted()), e);

        let below = Pitch::new(Step::B, Alteration::FLAT, 3);
        assert_eq!(MIDDLE_C.transposed(TONE_UP.inverted()), below);
    }

    #[test]
    fn keys_alter_the_right_steps() {
        let altered = |fifths| -> Vec<Step> {
            let key = KeySignature {
                fifths,
                mode: Mode::Major,
            };
            Step::ALL
                .into_iter()
                .filter(|&step| key.alteration(step) != Alteration::NATURAL)
                .collect()
        };
        assert_eq!(altered(0), []);
        assert_eq!(altered(2), [Step::C, Step::F]);
        assert_eq!(altered(-3), [Step::E, Step::A, Step::B]);
        assert_eq!(altered(7).len(), 7);
        assert_eq!(altered(-7).len(), 7);
    }

    #[test]
    fn a_b_flat_instrument_reads_two_more_sharps() {
        let key = KeySignature::default();
        assert_eq!(key.transposed(TONE_UP).fifths, 2);
        let six_sharps = KeySignature {
            fifths: 6,
            mode: Mode::Major,
        };
        assert_eq!(six_sharps.transposed(TONE_UP).fifths, -4);
    }
}

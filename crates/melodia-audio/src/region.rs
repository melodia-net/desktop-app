//! The settings that a SoundFont gives to a note, as the SoundFont 2.04
//! specification describes them.

use std::sync::Arc;

// Generators, by their number in the file.
pub(crate) const START: usize = 0;
pub(crate) const END: usize = 1;
pub(crate) const LOOP_START: usize = 2;
pub(crate) const LOOP_END: usize = 3;
pub(crate) const START_COARSE: usize = 4;
pub(crate) const MOD_LFO_TO_PITCH: usize = 5;
pub(crate) const VIBRATO_TO_PITCH: usize = 6;
pub(crate) const MOD_ENVELOPE_TO_PITCH: usize = 7;
pub(crate) const CUTOFF: usize = 8;
pub(crate) const RESONANCE: usize = 9;
pub(crate) const MOD_LFO_TO_CUTOFF: usize = 10;
pub(crate) const MOD_ENVELOPE_TO_CUTOFF: usize = 11;
pub(crate) const END_COARSE: usize = 12;
pub(crate) const MOD_LFO_TO_VOLUME: usize = 13;
pub(crate) const REVERB: usize = 16;
pub(crate) const PAN: usize = 17;
pub(crate) const MOD_LFO_DELAY: usize = 21;
pub(crate) const MOD_LFO_FREQUENCY: usize = 22;
pub(crate) const VIBRATO_DELAY: usize = 23;
pub(crate) const VIBRATO_FREQUENCY: usize = 24;
/// The first of delay, attack, hold, decay, sustain, release, and the effect of
/// the key on hold and decay.
pub(crate) const MOD_ENVELOPE: usize = 25;
/// The same eight for the volume.
pub(crate) const VOLUME_ENVELOPE: usize = 33;
pub(crate) const INSTRUMENT: usize = 41;
pub(crate) const KEY_RANGE: usize = 43;
pub(crate) const VELOCITY_RANGE: usize = 44;
pub(crate) const LOOP_START_COARSE: usize = 45;
pub(crate) const FIXED_KEY: usize = 46;
pub(crate) const FIXED_VELOCITY: usize = 47;
pub(crate) const ATTENUATION: usize = 48;
pub(crate) const LOOP_END_COARSE: usize = 50;
pub(crate) const COARSE_TUNE: usize = 51;
pub(crate) const FINE_TUNE: usize = 52;
pub(crate) const SAMPLE: usize = 53;
pub(crate) const LOOPING: usize = 54;
pub(crate) const SCALE_TUNING: usize = 56;
pub(crate) const EXCLUSIVE: usize = 57;
pub(crate) const ROOT_KEY: usize = 58;
const COUNT: usize = 59;

/// Settings that belong to the sample, so a preset cannot change them.
const FIXED: [usize; 12] = [
    START,
    END,
    LOOP_START,
    LOOP_END,
    START_COARSE,
    END_COARSE,
    LOOP_START_COARSE,
    FIXED_KEY,
    FIXED_VELOCITY,
    LOOP_END_COARSE,
    LOOPING,
    EXCLUSIVE,
];

/// The hardware for which SoundFonts were first made turned sounds down by only
/// this much of what the file says, and SoundFonts are still tuned to it.
const ATTENUATION_SCALE: f32 = 0.4;

/// A recording of one note.
pub(crate) struct Sample {
    pub(crate) sound: Vec<i16>,
    pub(crate) loop_start: usize,
    pub(crate) loop_end: usize,
    pub(crate) rate: u32,
    /// The key that was recorded.
    pub(crate) key: u8,
    /// How far the recording is out of tune, in cents.
    pub(crate) correction: i8,
}

/// A sample with its settings, for a range of keys and velocities.
pub(crate) struct Region {
    pub(crate) keys: (u8, u8),
    pub(crate) velocities: (u8, u8),
    pub(crate) generators: Generators,
    pub(crate) modulators: Vec<Modulator>,
    pub(crate) sample: Arc<Sample>,
}

impl Region {
    pub(crate) fn plays(&self, key: u8, velocity: u8) -> bool {
        (self.keys.0..=self.keys.1).contains(&key)
            && (self.velocities.0..=self.velocities.1).contains(&velocity)
    }

    /// The settings for one note.
    pub(crate) fn settings(&self, key: u8, velocity: u8) -> Generators {
        let mut settings = self.generators.clone();
        let fixed = |generator, otherwise| {
            u8::try_from(self.generators.whole(generator)).unwrap_or(otherwise)
        };
        let key = fixed(FIXED_KEY, key);
        let velocity = fixed(FIXED_VELOCITY, velocity);
        settings.0[ATTENUATION] *= ATTENUATION_SCALE;
        for modulator in &self.modulators {
            if let Some(setting) = settings.0.get_mut(usize::from(modulator.target)) {
                *setting += modulator.value(key, velocity);
            }
        }
        settings.0[FIXED_KEY] = key.into();
        settings
    }
}

/// The value of every setting, in the units of the file.
#[derive(Clone)]
pub(crate) struct Generators([f32; COUNT]);

impl Default for Generators {
    fn default() -> Self {
        let mut values = [0.0; COUNT];
        values[CUTOFF] = 13500.0;
        for time in [MOD_LFO_DELAY, VIBRATO_DELAY] {
            values[time] = -12000.0;
        }
        for envelope in [MOD_ENVELOPE, VOLUME_ENVELOPE] {
            for time in [0, 1, 2, 3, 5] {
                values[envelope + time] = -12000.0;
            }
        }
        values[SCALE_TUNING] = 100.0;
        for unset in [FIXED_KEY, FIXED_VELOCITY, ROOT_KEY] {
            values[unset] = -1.0;
        }
        Self(values)
    }
}

impl Generators {
    /// Changes nothing when added.
    pub(crate) fn zero() -> Self {
        Self([0.0; COUNT])
    }

    pub(crate) fn set(&mut self, values: &[(u16, i16)]) {
        for (generator, value) in values {
            if let Some(setting) = self.0.get_mut(usize::from(*generator)) {
                *setting = (*value).into();
            }
        }
    }

    pub(crate) fn add(&mut self, others: &Self) {
        for (generator, (value, other)) in self.0.iter_mut().zip(others.0).enumerate() {
            if !FIXED.contains(&generator) && generator != ROOT_KEY {
                *value += other;
            }
        }
    }

    pub(crate) fn get(&self, generator: usize) -> f32 {
        self.0[generator]
    }

    #[expect(clippy::cast_possible_truncation, reason = "settings are small")]
    pub(crate) fn whole(&self, generator: usize) -> i32 {
        self.0[generator] as i32
    }

    /// A time in seconds. The file has it in cents of a second.
    pub(crate) fn seconds(&self, generator: usize) -> f32 {
        (self.0[generator].clamp(-12000.0, 8000.0) / 1200.0).exp2()
    }
}

/// Makes a setting depend on how a note is played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Modulator {
    source: u16,
    target: u16,
    amount: i16,
    amount_source: u16,
    transform: u16,
}

impl Modulator {
    /// These always work unless the file replaces them: striking a key harder
    /// makes it louder and brighter. The others in the specification follow
    /// controllers, which the synthesizer handles itself.
    pub(crate) const DEFAULTS: [Self; 2] = [
        Self {
            source: 0x502,
            target: 48,
            amount: 960,
            amount_source: 0,
            transform: 0,
        },
        Self {
            source: 0x102,
            target: 8,
            amount: -2400,
            amount_source: 0,
            transform: 0,
        },
    ];

    pub(crate) fn read(record: &[u8; 10]) -> Self {
        let field = |at| u16::from_le_bytes([record[at], record[at + 1]]);
        Self {
            source: field(0),
            target: field(2),
            amount: field(4).cast_signed(),
            amount_source: field(6),
            transform: field(8),
        }
    }

    /// Adds `others`, which replace those that do the same.
    pub(crate) fn replace(list: &mut Vec<Self>, others: &[Self]) {
        for other in others {
            let same = |modulator: &&mut Self| {
                Self {
                    amount: other.amount,
                    ..**modulator
                } == *other
            };
            match list.iter_mut().find(same) {
                Some(modulator) => *modulator = *other,
                None => list.push(*other),
            }
        }
    }

    pub(crate) fn has_effect(&self) -> bool {
        self.amount != 0
    }

    fn value(&self, key: u8, velocity: u8) -> f32 {
        let value = f32::from(self.amount)
            * curve(self.source, key, velocity)
            * curve(self.amount_source, key, velocity);
        if self.transform == 2 {
            value.abs()
        } else {
            value
        }
    }
}

/// How strongly a modulator works for a note, usually from 0 to 1.
fn curve(source: u16, key: u8, velocity: u8) -> f32 {
    let is_controller = source & 0x80 != 0;
    let input = match (is_controller, source & 0x7F) {
        // No source means that the modulator always works fully.
        (false, 0) => return 1.0,
        (false, 2) => velocity,
        (false, 3) => key,
        // Breath, volume and expression are open when nothing is connected, and
        // balance, pan and the pitch wheel are in the middle.
        (true, 2 | 7 | 11) => 127,
        (true, 8 | 10) | (false, 14) => 64,
        _ => 0,
    };
    let is_two_sided = source & 0x200 != 0;
    let mut input = if is_two_sided {
        // So that 64 is exactly the middle.
        f32::from(input) / 128.0
    } else {
        f32::from(input) / 127.0
    };
    if source & 0x100 != 0 {
        input = 1.0 - input;
    }
    let shape = |input: f32| match source >> 10 {
        1 => concave(input),
        2 => 1.0 - concave(1.0 - input),
        3 => f32::from(u8::from(input >= 0.5)),
        _ => input,
    };
    if !is_two_sided {
        shape(input)
    } else if source >> 10 == 0 || source >> 10 == 3 {
        shape(input) * 2.0 - 1.0
    } else {
        // Each half has the curve, away from the middle.
        let input = input * 2.0 - 1.0;
        shape(input.abs()).copysign(input)
    }
}

/// Slow at first and steep at the end: a straight line in decibels, over the
/// 96 that the format knows.
fn concave(input: f32) -> f32 {
    (-40.0 / 96.0 * (1.0 - input).max(1e-6).log10()).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn a_softer_note_is_turned_down() {
        let [loudness, _] = Modulator::DEFAULTS;
        assert!(close(loudness.value(60, 127), 0.0));
        // Half the velocity is 12 decibels less, in tenths of a decibel.
        assert!((loudness.value(60, 64) - 119.0).abs() < 1.0);
        assert!(close(loudness.value(60, 0), 960.0));
    }

    #[test]
    fn curves_have_the_shape_of_the_specification() {
        // Key number, straight and two-sided.
        assert!(close(curve(0x203, 64, 0), 0.0));
        assert!(close(curve(0x203, 0, 0), -1.0));
        assert!(close(curve(0x303, 0, 0), 1.0));
        // Velocity: straight, switch and convex.
        assert!(close(curve(0x002, 0, 127), 1.0));
        assert!(close(curve(0xD02, 0, 63), 1.0) && close(curve(0xD02, 0, 64), 0.0));
        assert!(curve(0x802, 0, 32) > 0.5);
        assert!(curve(0x402, 0, 96) < 0.5);
    }

    #[test]
    fn a_file_can_replace_what_velocity_does() {
        let mut list = Modulator::DEFAULTS.to_vec();
        let flat = Modulator {
            amount: 0,
            ..list[0]
        };
        Modulator::replace(&mut list, &[flat]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0], flat);
    }
}

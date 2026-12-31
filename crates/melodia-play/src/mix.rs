//! What the mixer does to each part.

use melodia_model::{Instrument, Mix, Piece, StaffId};

/// How loud a part comes out on each side, and how much of it reaches the
/// walls. 1 leaves it as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// The left side.
    pub left: f32,
    /// The right side.
    pub right: f32,
    /// The echo of the room.
    pub room: f32,
}

impl Level {
    /// Nothing at all is heard.
    pub const SILENT: Self = Self {
        left: 0.0,
        right: 0.0,
        room: 0.0,
    };
}

impl Default for Level {
    fn default() -> Self {
        Self {
            left: 1.0,
            right: 1.0,
            room: 1.0,
        }
    }
}

impl From<Mix> for Level {
    /// Leaves out whether it is muted.
    fn from(mix: Mix) -> Self {
        let share = |value: u8, usual: u8| f32::from(value.min(100)) / f32::from(usual);
        // The same curve as for a volume in the music.
        let volume = share(mix.volume, Mix::VOLUME).powi(2);
        // An instrument that moves to a side stays as loud as it was.
        let pan = f32::from(mix.pan.clamp(-100, 100)) / 100.0;
        let (right, left) = ((1.0 + pan) * std::f32::consts::FRAC_PI_4).sin_cos();
        Self {
            left: volume * left * std::f32::consts::SQRT_2,
            right: volume * right * std::f32::consts::SQRT_2,
            room: share(mix.reverb, Mix::REVERB),
        }
    }
}

/// The levels for the parts of a performance, given by the staff that each one
/// plays, as in [`Rendition::staves`](crate::Rendition::staves). `mix` says how an
/// instrument is mixed, which is [`Instrument::mix`] unless someone just tries
/// something else.
pub fn levels(piece: &Piece, staves: &[StaffId], mix: impl Fn(&Instrument) -> Mix) -> Vec<Level> {
    let is_solo = |mix: Mix| mix.solo && !mix.muted;
    let has_solo = piece.instruments.iter().any(|one| is_solo(mix(one)));
    let level = |staff: &StaffId| {
        let Some(instrument) = piece.instrument_of(*staff) else {
            return Level::default();
        };
        let mix = mix(instrument);
        if mix.muted || (has_solo && !mix.solo) {
            Level::SILENT
        } else {
            Level::from(mix)
        }
    };
    staves.iter().map(level).collect()
}

#[cfg(test)]
mod tests {
    use melodia_model::{Clef, Ids};

    use super::*;

    #[test]
    fn solo_silences_the_others() {
        let mut ids = Ids::default();
        let mut piece = Piece::new(ids.next());
        for _ in 0..3 {
            piece.add_instrument(&mut ids, "", &[Clef::TREBLE]);
        }
        let staves: Vec<_> = piece.staves.iter().map(|staff| staff.id).collect();
        let heard = |piece: &Piece| {
            let levels = levels(piece, &staves, |one| one.mix);
            let heard = levels.into_iter().map(|level| level != Level::SILENT);
            heard.collect::<Vec<_>>()
        };
        piece.instruments[0].mix.solo = true;
        assert_eq!(heard(&piece), [true, false, false]);
        piece.instruments[1].mix.muted = true;
        piece.instruments[0].mix.solo = false;
        assert_eq!(heard(&piece), [true, false, true]);
        // Muting wins.
        piece.instruments[1].mix.solo = true;
        assert_eq!(heard(&piece), [true, false, true]);
    }

    #[test]
    fn the_usual_mix_changes_nothing() {
        let level = Level::from(Mix::default());
        for (is, usual) in [(level.left, 1.0), (level.right, 1.0), (level.room, 1.0_f32)] {
            assert!((is - usual).abs() < 0.001);
        }
        let right = Mix {
            pan: 100,
            ..Mix::default()
        };
        assert!(Level::from(right).left < 0.001);
    }
}

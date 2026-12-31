//! Turns what is heard into files.

use std::{collections::BTreeMap, sync::Arc};

use melodia_audio::{Recording, Renderer, SoundBank};
use melodia_midi::write_midi;
use melodia_model::{Document, InstrumentId, Mix, Piece};
use melodia_play::{Swing, levels, perform_with};

use crate::{
    file::{Message, Written},
    player::Player,
};

/// Frames in a second, as on a CD. Every device plays that.
const RATE: u32 = 44_100;

/// How the music sounds at this moment: with the swing that is chosen and with
/// the mixer. The metronome is not part of the music.
#[derive(Clone, Debug, Default)]
pub(crate) struct Heard {
    /// Nothing where there are no instruments.
    sounds: Option<&'static [u8]>,
    swing: Option<Swing>,
    mixes: BTreeMap<InstrumentId, Mix>,
}

impl Heard {
    pub(crate) fn new(player: Option<&Player>, document: &Document) -> Self {
        let Some(player) = player else {
            return Self::default();
        };
        Self {
            sounds: Some(player.sounds),
            swing: player.swing,
            mixes: player.mixes(document),
        }
    }

    pub(crate) fn midi(&self, piece: &Piece) -> Written {
        let rendition = perform_with(piece, |_| true, self.swing);
        Written::new(write_midi(piece, &rendition))
    }

    /// A sound file of the kind that its ending says.
    pub(crate) fn sound(&self, piece: &Piece, ending: &str) -> Result<Written, Message> {
        let damaged = || Message::new("play-damaged-sounds");
        let sounds = self.sounds.ok_or_else(damaged)?;
        let mut bank = SoundBank::new(sounds).map_err(|_| damaged())?;
        let rendition = perform_with(piece, |_| true, self.swing);
        let levels = levels(piece, &rendition.staves, |one| {
            self.mixes.get(&one.id).copied().unwrap_or(one.mix)
        });
        let performance = Arc::new(rendition.performance);
        let mut renderer = Renderer::new(&mut bank, performance, RATE).map_err(|_| damaged())?;
        renderer.set_levels(&levels);
        let recording = Recording::new(renderer);
        let contents = if ending == "flac" {
            recording.flac()
        } else {
            recording.wav()
        };
        // Only very long music does not fit.
        let contents = contents.map_err(|_| Message::new("save-too-long"))?;
        Ok(Written::new(contents))
    }
}

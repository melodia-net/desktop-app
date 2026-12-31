use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use melodia_play::{CLICK, CLICK_KEYS, Event, Level, Performance, Sound};

use crate::bank::{BankError, Keys, SoundBank};
use crate::limiter::Limiter;
use crate::player::Player;
use crate::synth::Synth;

/// Turns a performance into sound in memory, faster than it would play.
pub struct Renderer {
    player: Player,
    limiter: Limiter,
    rate: u32,
}

impl Renderer {
    /// Starts at the beginning, at `rate` frames per second.
    ///
    /// # Errors
    ///
    /// Fails when the sound bank is damaged.
    pub fn new(
        bank: &mut SoundBank,
        performance: Arc<Performance>,
        rate: u32,
    ) -> Result<Self, BankError> {
        let font = bank.unpack(&keys_used(&performance))?;
        let synth = Synth::new(Arc::new(font), &performance, rate);
        let mut player = Player::new(synth, performance, None, rate);
        player.play(Duration::ZERO);
        Ok(Self {
            player,
            limiter: Limiter::new(rate),
            rate,
        })
    }

    /// Mixes the parts, in their order. Parts without a level stay as they are.
    pub fn set_levels(&mut self, levels: &[Level]) {
        for (part, level) in levels.iter().enumerate() {
            self.player.mix(part, *level);
        }
    }

    /// Frames in a second.
    #[must_use]
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Whether the performance is over. The last note can still ring after that.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        !self.player.is_playing()
    }

    /// Makes the next stretch of sound. Both sides must be equally long.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.player.render(left, right);
        self.limiter.apply(left, right);
    }
}

/// The keys that each sound of a performance needs.
pub(crate) fn keys_used(performance: &Performance) -> BTreeMap<Sound, Keys> {
    let parts = performance.parts();
    let mut used: BTreeMap<Sound, Keys> = parts.iter().map(|part| (part.sound, 0)).collect();
    for event in performance.events() {
        if let Event::NoteOn { key, .. } = event.event {
            *used.entry(parts[event.part].sound).or_default() |= 1 << key;
        }
    }
    // It may still have to count in.
    if let Some(clicks) = used.get_mut(&CLICK) {
        for key in CLICK_KEYS {
            *clicks |= 1 << key;
        }
    }
    used
}

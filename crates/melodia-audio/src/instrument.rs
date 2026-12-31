use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use melodia_play::{Event, Level, Part, Performance, Sound};
use web_time::Instant;

use crate::bank::{Font, Keys, SoundBank};
use crate::clock::Clock;
use crate::output::{Command, Output};
use crate::player::Player;
use crate::synth::Synth;
use crate::unpacker::Unpacker;

/// How long the sound card stays open after the last key. Someone who plays
/// again in this time does not have to wait for it.
const IDLE: Duration = Duration::from_secs(60);
/// How often to look whether the sounds are ready.
const SOON: Duration = Duration::from_millis(15);
/// A key that has waited longer than this for the sound card stays silent. It
/// would come far too late.
const STALE: Duration = Duration::from_millis(500);

/// Sounds what someone plays by hand, on a MIDI keyboard for example.
///
/// None of this waits, so the interface can own it. Call [`Self::update`] while
/// drawing and after each key, and again after [`Self::next_update`]. The keys
/// themselves go through [`Hands`], without the interface.
pub struct Instrument {
    unpacker: Unpacker,
    sound: Sound,
    level: Level,
    font: Option<Arc<Font>>,
    output: Option<Output>,
    /// Whether the sound card has the current sound.
    is_loaded: bool,
    hands: Hands,
}

/// Plays the keys of an [`Instrument`] from any thread, as soon as possible.
#[derive(Clone)]
pub struct Hands(Arc<Mutex<Desk>>);

struct Desk {
    /// The way to the sound thread while the sound card is open.
    output: Option<rtrb::Producer<Event>>,
    /// What was played before it was open, and when.
    waiting: Vec<(Instant, Event)>,
    /// How many hands hold each key. There can be several keyboards.
    down: BTreeMap<u8, usize>,
    last: Option<Instant>,
}

impl Desk {
    fn press(&mut self, key: u8, velocity: u8) {
        *self.down.entry(key).or_default() += 1;
        self.play(Event::NoteOn { key, velocity });
    }

    fn release(&mut self, key: u8) {
        match self.down.get_mut(&key) {
            Some(1) => self.down.remove(&key),
            Some(hands) => {
                *hands -= 1;
                return;
            }
            None => return,
        };
        self.play(Event::NoteOff { key });
    }

    fn play(&mut self, event: Event) {
        let now = Instant::now();
        self.last = Some(now);
        if let Some(output) = &mut self.output {
            // Nobody plays so much that it is full while sound comes out.
            let _ = output.push(event);
            return;
        }
        self.forget_stale(now);
        // Letting go of a key is no reason to open the sound card.
        if matches!(event, Event::NoteOn { .. }) || !self.waiting.is_empty() {
            self.waiting.push((now, event));
        }
    }

    fn forget_stale(&mut self, now: Instant) {
        self.waiting
            .retain(|(at, _)| now.saturating_duration_since(*at) < STALE);
    }

    fn is_idle(&self) -> bool {
        self.down.is_empty() && self.last.is_none_or(|last| last.elapsed() >= IDLE)
    }
}

impl std::fmt::Debug for Hands {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hands").finish_non_exhaustive()
    }
}

impl Hands {
    /// Strikes a MIDI key, with a velocity from 1 to 127.
    pub fn press(&self, key: u8, velocity: u8) {
        self.with(|desk| desk.press(key, velocity));
    }

    /// Lets go of a MIDI key. It sounds on while another hand holds it.
    pub fn release(&self, key: u8) {
        self.with(|desk| desk.release(key));
    }

    fn with<T>(&self, action: impl FnOnce(&mut Desk) -> T) -> T {
        action(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Instrument {
    /// A piano, until [`Self::set_sound`] says otherwise. The sound card opens
    /// with the first key.
    #[must_use]
    pub fn new(bank: SoundBank) -> Self {
        let mut instrument = Self {
            unpacker: Unpacker::new(bank),
            sound: Sound::PIANO,
            level: Level::default(),
            font: None,
            output: None,
            is_loaded: false,
            hands: Hands(Arc::new(Mutex::new(Desk {
                output: None,
                waiting: Vec::new(),
                down: BTreeMap::new(),
                last: None,
            }))),
        };
        instrument.unpack();
        instrument
    }

    /// The keys to play it with.
    #[must_use]
    pub fn hands(&self) -> Hands {
        self.hands.clone()
    }

    /// Changes the sound. While the sound card is open, the old one plays until
    /// the new one is unpacked.
    pub fn set_sound(&mut self, sound: Sound) {
        if self.sound != sound {
            self.sound = sound;
            self.unpack();
        }
    }

    /// Mixes it in another way.
    pub fn set_level(&mut self, level: Level) {
        if self.level != level {
            self.level = level;
            if let Some(output) = self.output.as_mut().filter(|_| self.is_loaded) {
                output.send(Command::Mix(0, level));
            }
        }
    }

    fn unpack(&mut self) {
        self.font = None;
        self.unpacker
            .request(BTreeMap::from([(self.sound, Keys::MAX)]));
    }

    /// Lets go of the sound card. Some serve only one at a time.
    pub fn leave(&mut self) {
        self.hands.with(|desk| {
            desk.output = None;
            desk.waiting.clear();
        });
        self.output = None;
        self.is_loaded = false;
    }

    /// Whether keys wait for the sound card. It helps to let go of it elsewhere
    /// before [`Self::update`].
    #[must_use]
    pub fn is_waiting(&self) -> bool {
        self.hands.with(|desk| !desk.waiting.is_empty())
    }

    /// Does what has become possible since the last time. Without a sound card
    /// nothing sounds, and the next key tries again.
    pub fn update(&mut self) {
        match self.unpacker.result() {
            Some(Ok(font)) => {
                self.font = Some(font);
                self.is_loaded = false;
            }
            // Whoever plays the score hears of damaged sounds there.
            Some(Err(_)) => self.leave(),
            None => {}
        }
        let is_idle = self.hands.with(|desk| {
            desk.forget_stale(Instant::now());
            desk.is_idle()
        });
        let is_over = |output: &mut Output| is_idle || output.is_lost();
        if self.output.as_mut().is_some_and(is_over) {
            self.leave();
        }
        let is_wanted = self.output.is_some() || self.is_waiting();
        let Some(font) = self.font.clone().filter(|_| is_wanted && !self.is_loaded) else {
            return;
        };
        if self.output.is_none() {
            self.output = Output::open(&Arc::new(Clock::new())).ok();
        }
        let Some(output) = &mut self.output else {
            self.leave();
            return;
        };
        let part = Part { sound: self.sound };
        let nothing = Arc::new(Performance::new(vec![part], Vec::new(), Vec::new()));
        let synth = Synth::new(font, &nothing, output.rate);
        let mut player = Player::new(synth, nothing, None, output.rate);
        player.mix(0, self.level);
        output.send(Command::Load(Box::new(player)));
        self.is_loaded = true;
        if let Some(mut hands) = output.take_hands() {
            self.hands.with(|desk| {
                for (_, event) in desk.waiting.drain(..) {
                    let _ = hands.push(event);
                }
                desk.output = Some(hands);
            });
        }
    }

    /// When to call [`Self::update`] at the latest, if nobody plays before.
    #[must_use]
    pub fn next_update(&self) -> Option<Duration> {
        match &self.output {
            Some(output) if self.is_loaded && self.font.is_some() && !output.is_troubled() => {
                Some(IDLE)
            }
            None if !self.is_waiting() => None,
            _ => Some(SOON),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_wait_for_the_sound_card() {
        static SOUNDS: &[u8] = include_bytes!("../sounds/MuseScore_General_Lite.sf3");
        let mut instrument = Instrument::new(SoundBank::new(SOUNDS).unwrap());
        assert_eq!(instrument.next_update(), None);
        let hands = instrument.hands();
        hands.release(60);
        assert_eq!(instrument.next_update(), None);
        std::thread::spawn(move || {
            hands.press(60, 80);
            hands.press(60, 80);
            hands.release(60);
        })
        .join()
        .unwrap();
        assert_eq!(instrument.next_update(), Some(SOON));
        let start = Instant::now();
        while instrument.next_update() == Some(SOON) && start.elapsed().as_secs() < 30 {
            std::thread::sleep(SOON);
            instrument.update();
        }
        // With a sound card they were passed on, and without one forgotten.
        assert!(!instrument.is_waiting());
        assert_eq!(instrument.output.is_some(), instrument.is_loaded);
        // The other hand still holds the key.
        assert!(!instrument.hands.with(|desk| desk.is_idle()));
        instrument.hands().release(60);
        assert!(instrument.hands.with(|desk| desk.down.is_empty()));
        instrument.leave();
        assert_eq!(instrument.next_update(), None);
    }
}

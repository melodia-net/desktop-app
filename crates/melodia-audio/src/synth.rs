use std::sync::Arc;

use melodia_play::{Event, Level, Performance, Sound};

use crate::bank::Font;
use crate::reverb::Reverb;
use crate::voice::{Note, STEP, Voice};

/// Notes that can sound at once. A piano note in stereo counts as two.
const VOICES: usize = 256;
/// Leaves room for a full orchestra above a single instrument.
const VOLUME: f32 = 0.9;
/// How much of each instrument the room gives back, and how much of what its
/// sound asks for is added to that. The room should be felt more than heard.
const ROOM: f32 = 0.035;
const EXTRA_ROOM: f32 = 0.4;
/// How fast a volume change is followed, as a part of the way for each step.
const SMOOTHING: f32 = 0.12;
/// A voice below this counts as silent.
const INAUDIBLE: f32 = 1e-9;

/// Plays the instruments of a performance. It never asks for memory after it is
/// made, so it can run on the sound thread.
pub(crate) struct Synth {
    font: Arc<Font>,
    parts: Vec<Part>,
    voices: Vec<Voice>,
    age: u64,
    rate: f32,
    reverb: Reverb,
    room: [f32; STEP],
}

struct Part {
    sound: Sound,
    /// The volume that was asked for, and the one that it has reached.
    target: f32,
    volume: f32,
    /// What the mixer asks for, and what it has reached.
    wanted: Level,
    level: Level,
    /// The volume at the start and end of the current step, on each side.
    step: [[f32; 2]; 2],
}

impl Synth {
    #[expect(clippy::cast_precision_loss, reason = "sample rates are small")]
    pub(crate) fn new(font: Arc<Font>, performance: &Performance, rate: u32) -> Self {
        let parts = performance.parts().iter().map(|part| Part {
            sound: part.sound,
            target: 1.0,
            volume: 1.0,
            wanted: Level::default(),
            level: Level::default(),
            step: [[1.0; 2]; 2],
        });
        Self {
            font,
            parts: parts.collect(),
            voices: Vec::with_capacity(VOICES),
            age: 0,
            rate: rate as f32,
            reverb: Reverb::new(rate as f32),
            room: [0.0; STEP],
        }
    }

    /// Mixes a part in another way. A click or a jump would be heard, so it
    /// takes a moment.
    pub(crate) fn mix(&mut self, part: usize, level: Level) {
        let is_silent = self.is_silent(part);
        if let Some(part) = self.parts.get_mut(part) {
            part.wanted = level;
            if is_silent {
                part.level = level;
            }
        }
    }

    fn is_silent(&self, part: usize) -> bool {
        self.voices.iter().all(|voice| voice.part != part)
    }

    pub(crate) fn send(&mut self, part: usize, event: Event) {
        match event {
            Event::NoteOn { key, velocity } => self.strike(part, key, velocity),
            Event::NoteOff { key } => {
                for voice in &mut self.voices {
                    if (voice.part, voice.key) == (part, key) {
                        voice.release();
                    }
                }
            }
            Event::Volume { level } => {
                let is_silent = self.is_silent(part);
                if let Some(part) = self.parts.get_mut(part) {
                    // The usual curve, on which half is 12 decibels less.
                    part.target = (f32::from(level.min(127)) / 127.0).powi(2);
                    // Only a sound that is heard needs a smooth change.
                    if is_silent {
                        part.volume = part.target;
                    }
                }
            }
        }
    }

    fn strike(&mut self, part: usize, key: u8, velocity: u8) {
        let Some(sound) = self.parts.get(part).map(|part| part.sound) else {
            return;
        };
        self.age += 1;
        let font = self.font.clone();
        for (index, region) in font.regions(sound).iter().enumerate() {
            if !region.plays(key, velocity) {
                continue;
            }
            let note = Note {
                part,
                key,
                region: index,
                age: self.age,
            };
            let settings = region.settings(key, velocity);
            let Some(voice) = Voice::new(&note, settings, &region.sample, self.rate) else {
                continue;
            };
            if voice.exclusive != 0 {
                for other in &mut self.voices {
                    let is_same = (other.part, other.exclusive) == (part, voice.exclusive);
                    if is_same && other.age != self.age {
                        other.cut();
                    }
                }
            }
            if self.voices.len() == VOICES {
                self.drop_one();
            }
            self.voices.push(voice);
        }
    }

    /// Makes room by ending the voice that will be missed least: one that has
    /// been let go, and then the softest.
    fn drop_one(&mut self) {
        let loudness = |voice: &Voice| {
            let level = self.parts[voice.part].level;
            voice.loudness() * level.left.max(level.right)
        };
        // Nobody hears what is muted, also while its keys are down.
        let is_missed = |voice: &Voice| !voice.is_released() && loudness(voice) > INAUDIBLE;
        let least = self.voices.iter().enumerate().min_by(|(_, a), (_, b)| {
            (is_missed(a), loudness(a))
                .partial_cmp(&(is_missed(b), loudness(b)))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        if let Some((index, _)) = least {
            self.voices.swap_remove(index);
        }
    }

    /// Lets go of every note.
    pub(crate) fn release(&mut self) {
        self.voices.iter_mut().for_each(Voice::release);
    }

    /// Puts all volumes back to where a performance starts.
    pub(crate) fn reset_volumes(&mut self) {
        for part in 0..self.parts.len() {
            self.send(part, Event::Volume { level: 127 });
        }
    }

    /// Fills both sides with sound.
    pub(crate) fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
        for (left, right) in left.chunks_mut(STEP).zip(right.chunks_mut(STEP)) {
            self.render_step(left, right);
        }
    }

    fn render_step(&mut self, left: &mut [f32], right: &mut [f32]) {
        for part in &mut self.parts {
            let (volume, level) = (part.volume, part.level);
            let follow = |now: &mut f32, wanted: f32| *now += (wanted - *now) * SMOOTHING;
            follow(&mut part.volume, part.target);
            follow(&mut part.level.left, part.wanted.left);
            follow(&mut part.level.right, part.wanted.right);
            follow(&mut part.level.room, part.wanted.room);
            let ends = |from: f32, to: f32| [from * volume * VOLUME, to * part.volume * VOLUME];
            part.step = [
                ends(level.left, part.level.left),
                ends(level.right, part.level.right),
            ];
        }
        let room = &mut self.room[..left.len()];
        room.fill(0.0);
        let mut index = 0;
        while let Some(voice) = self.voices.get_mut(index) {
            let part = &self.parts[voice.part];
            let region = &self.font.regions(part.sound)[voice.region];
            let (mut own_left, mut own_right) = ([0.0; STEP], [0.0; STEP]);
            let (own_left, own_right) = (&mut own_left[..left.len()], &mut own_right[..left.len()]);
            let sides = [&mut *own_left, &mut *own_right];
            let goes_on = voice.render(&region.sample, part.step, sides);
            let echo = (ROOM + EXTRA_ROOM * voice.reverb) * part.level.room;
            for frame in 0..left.len() {
                left[frame] += own_left[frame];
                right[frame] += own_right[frame];
                room[frame] += (own_left[frame] + own_right[frame]) * echo;
            }
            if goes_on {
                index += 1;
            } else {
                self.voices.swap_remove(index);
            }
        }
        self.reverb.render(room, left, right);
    }
}

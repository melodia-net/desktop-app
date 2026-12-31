//! Sorts what is in a MIDI file by who plays it.

use std::collections::BTreeMap;

use melodia_model::Mix;

use super::MIDDLE;
use crate::export::DRUMS;
use crate::file::{File, Message};

/// Moments are counted in this part of a tick. All places for notes and
/// triplets are then whole numbers.
pub(super) const FINE: i64 = 48;

/// A key that was played, with its moments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub(super) start: i64,
    pub(super) end: i64,
    pub(super) key: u8,
}

/// What one track plays on one channel.
#[derive(Clone, Debug, Default)]
pub(super) struct Part {
    pub(super) name: String,
    /// The port and the channel.
    place: (u8, u8),
    pub(super) program: u8,
    pub(super) is_drums: bool,
    pub(super) mix: Mix,
    pub(super) notes: Vec<Note>,
}

/// Everything in a file that a score is made from.
#[derive(Debug, Default)]
pub(super) struct Source {
    pub(super) title: String,
    /// The length of a quarter note.
    pub(super) quarter: i64,
    pub(super) parts: Vec<Part>,
    /// Tempos, time signatures and keys, in order.
    pub(super) signs: Vec<(i64, Message)>,
}

impl Source {
    pub(super) fn new(file: &File) -> Self {
        let mut source = Self {
            quarter: i64::from(file.resolution) * FINE,
            ..Self::default()
        };
        // Tracks for the same channel share what one of them says about it.
        let mut programs: BTreeMap<(u8, u8), Settings> = BTreeMap::new();
        let mut mixes: BTreeMap<(u8, u8), BTreeMap<u8, Settings>> = BTreeMap::new();
        let mut firsts: BTreeMap<(u8, u8), i64> = BTreeMap::new();
        for (index, track) in file.tracks.iter().enumerate() {
            let mut port = 0;
            let mut name = None;
            let mut parts: BTreeMap<u8, Part> = BTreeMap::new();
            let mut down: BTreeMap<(u8, u8), Vec<i64>> = BTreeMap::new();
            let end = track.last().map_or(0, |(time, _)| *time);
            for (time, message) in track {
                let time = i64::try_from(*time).unwrap_or(i64::MAX / FINE / 1024) * FINE;
                match *message {
                    Message::Key {
                        channel,
                        key,
                        velocity,
                    } => {
                        let pressed = down.entry((channel, key)).or_default();
                        if velocity > 0 {
                            pressed.push(time);
                            continue;
                        }
                        let notes = &mut parts.entry(channel).or_default().notes;
                        // Without a start it belongs to nothing.
                        if !pressed.is_empty() {
                            let start = pressed.remove(0);
                            let end = time;
                            notes.push(Note { start, end, key });
                        }
                    }
                    Message::Program { channel, program } => {
                        let programs = programs.entry((port, channel)).or_default();
                        programs.push((time, program));
                    }
                    Message::Controller {
                        channel,
                        number,
                        value,
                    } => {
                        let mix = mixes.entry((port, channel)).or_default();
                        mix.entry(number).or_default().push((time, value));
                    }
                    Message::Port(number) => port = number,
                    Message::Name(ref text) => {
                        name.get_or_insert_with(|| text.clone());
                    }
                    Message::Lyric(_) | Message::End => {}
                    Message::Tempo(_) | Message::Time(..) | Message::Signature(..) => {
                        if !file.is_timed {
                            source.signs.push((time, message.clone()));
                        }
                    }
                }
            }
            // Keys that nobody lets go of end with the track. A last one that goes
            // down as the track ends still gets a length.
            for ((channel, key), starts) in down {
                let end = i64::try_from(end).unwrap_or(0) * FINE;
                let notes = &mut parts.entry(channel).or_default().notes;
                notes.extend(starts.into_iter().map(|start| Note {
                    start,
                    end: if end > start {
                        end
                    } else {
                        start + source.quarter
                    },
                    key,
                }));
            }
            parts.retain(|_, part| !part.notes.is_empty());
            let name = name.unwrap_or_default();
            if parts.len() != 1 && index == 0 {
                source.title.clone_from(&name);
            }
            let is_alone = parts.len() == 1;
            for (channel, mut part) in parts {
                part.place = (port, channel);
                part.is_drums = channel == DRUMS;
                if is_alone {
                    part.name.clone_from(&name);
                }
                part.notes.sort_by_key(|note| (note.start, note.key));
                let first = firsts.entry(part.place).or_insert(i64::MAX);
                *first = (*first).min(part.notes[0].start);
                source.parts.push(part);
            }
        }
        for part in &mut source.parts {
            let first = firsts.get(&part.place).copied().unwrap_or(0);
            let programs = programs.get(&part.place);
            part.program = programs.map_or(0, |all| setting(all, first).unwrap_or(0));
            let mixes = mixes.get(&part.place);
            part.mix = mixes.map(|all| mix(all, first)).unwrap_or_default();
        }
        source.signs.sort_by_key(|(time, _)| *time);
        source
    }
}

/// The values that something is set to, with their moments.
type Settings = Vec<(i64, u8)>;

/// What is set when the first note comes. Many files set everything back to
/// nothing before that.
fn setting(settings: &Settings, first: i64) -> Option<u8> {
    let before = settings.iter().filter(|(at, _)| *at <= first);
    // Of several at the same moment, the last one counts.
    let last = before.max_by_key(|(at, _)| *at).or(settings.first());
    last.map(|(_, value)| *value)
}

/// Volume and side as the first note has them.
fn mix(controllers: &BTreeMap<u8, Settings>, first: i64) -> Mix {
    let get = |number| {
        let settings = controllers.get(&number);
        settings.and_then(|settings| setting(settings, first))
    };
    let share = |value: u8| u8::try_from((u16::from(value) * 100 + 63) / 127).unwrap_or(100);
    let usual = Mix::default();
    let side = |value: u8| {
        let side = (i16::from(value) - 64) * 100;
        // There is one step more to the left than to the right.
        i8::try_from(if side > 0 { side / 63 } else { side / 64 }).unwrap_or(0)
    };
    Mix {
        // Silence comes before a sound that grows, and nobody wants it to stay.
        volume: get(7)
            .filter(|value| *value > 0)
            .map_or(usual.volume, share),
        pan: get(10).map_or(usual.pan, side),
        ..usual
    }
}

/// Whether the name of a track says that it is for one hand.
fn is_hand(name: &str) -> bool {
    const HANDS: [&str; 18] = [
        "right", "left", "rh", "lh", "r.h.", "l.h.", "upper", "lower", "treble", "bass", "droite",
        "gauche", "md", "mg", "rechts", "links", "rechte", "linke",
    ];
    let name = name.to_lowercase();
    let mut words = name.split([' ', '-', '_', '(', ')', ',', ':', '/']);
    words.any(|word| HANDS.contains(&word))
}

impl Part {
    /// Whether it is for an instrument that is written on two staves.
    pub(super) fn is_keyboard(&self) -> bool {
        !self.is_drums && matches!(self.program, 0..=8 | 16..=21 | 23 | 46)
    }

    /// Whether another part is a second staff of the same instrument.
    pub(super) fn is_other_hand(&self, other: &Self) -> bool {
        if self.is_drums || other.is_drums || self.program != other.program {
            return false;
        }
        let (own, others) = (self.name.as_str(), other.name.as_str());
        let is_same_place = self.place == other.place;
        if own.is_empty() || others.is_empty() {
            return self.is_keyboard() && is_same_place;
        }
        // Voices of a choir often share a channel with the sound of a piano, so
        // different names have to speak of hands.
        if own == others {
            self.is_keyboard() || is_same_place
        } else {
            self.is_keyboard() && is_hand(own) && is_hand(others)
        }
    }

    /// The key that lies in the middle of all that are played.
    pub(super) fn middle(&self) -> u8 {
        let mut keys: Vec<u8> = self.notes.iter().map(|note| note.key).collect();
        keys.sort_unstable();
        keys.get(keys.len() / 2).copied().unwrap_or(MIDDLE)
    }

    /// Takes out what the left hand plays. Notes that are struck together within
    /// an octave stay together.
    pub(super) fn split_left(&mut self) -> Self {
        let mut left = Self {
            notes: Vec::new(),
            ..self.clone()
        };
        let mut right = Vec::new();
        for chord in self.notes.chunk_by(|a, b| a.start == b.start) {
            let keys = chord.iter().map(|note| u32::from(note.key));
            let (low, high) = (chord[0].key, chord[chord.len() - 1].key);
            let count = u32::try_from(chord.len()).unwrap_or(1);
            let is_right = keys.sum::<u32>() >= u32::from(MIDDLE) * count;
            for note in chord {
                let is_right = if high - low <= 12 {
                    is_right
                } else {
                    note.key >= MIDDLE
                };
                let hand = if is_right {
                    &mut right
                } else {
                    &mut left.notes
                };
                hand.push(*note);
            }
        }
        self.notes = right;
        left
    }
}

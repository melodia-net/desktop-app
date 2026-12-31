use std::collections::HashMap;
use std::time::Duration;

/// An instrument sound, numbered as in General MIDI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Sound {
    /// Bank 0 has the General MIDI instruments and bank 128 the drum kits.
    pub bank: u8,
    /// The instrument in the bank, from 0 to 127.
    pub program: u8,
}

impl Sound {
    /// The piano that plays when nothing else is chosen.
    pub const PIANO: Self = Self::instrument(0);

    /// A General MIDI instrument, from 0 to 127.
    #[must_use]
    pub const fn instrument(program: u8) -> Self {
        Self { bank: 0, program }
    }

    /// A drum kit. Kit 0 is the standard one.
    #[must_use]
    pub const fn drums(kit: u8) -> Self {
        Self {
            bank: 128,
            program: kit,
        }
    }
}

/// One player: usually a staff, or two staves that share an instrument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// What the player plays.
    pub sound: Sound,
}

/// A note as it is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// Index of the part that plays it.
    pub part: usize,
    /// When it starts.
    pub start: Duration,
    /// When it is let go.
    pub end: Duration,
    /// MIDI key, where 60 is middle C.
    pub key: u8,
    /// How hard it is struck, from 1 to 127.
    pub velocity: u8,
}

/// A change of a part's volume while notes sound, as in a hairpin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    /// Index of the part.
    pub part: usize,
    /// When the volume changes.
    pub time: Duration,
    /// From 0, silent, to 127, which is the volume without any change.
    pub level: u8,
}

/// Something that happens to a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A key is let go.
    NoteOff {
        /// MIDI key.
        key: u8,
    },
    /// The volume changes.
    Volume {
        /// From 0 to 127.
        level: u8,
    },
    /// A key is struck.
    NoteOn {
        /// MIDI key.
        key: u8,
        /// From 1 to 127.
        velocity: u8,
    },
}

impl Event {
    /// Events at the same moment happen in this order, so that a repeated note
    /// is let go before it is struck again.
    fn order(self) -> u8 {
        match self {
            Self::NoteOff { .. } => 0,
            Self::Volume { .. } => 1,
            Self::NoteOn { .. } => 2,
        }
    }
}

/// An [`Event`] with its moment and part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedEvent {
    /// Time since the start of the performance.
    pub time: Duration,
    /// Index of the part.
    pub part: usize,
    /// What happens.
    pub event: Event,
}

/// Everything needed to play a score: who plays, and what happens when.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Performance {
    parts: Vec<Part>,
    events: Vec<TimedEvent>,
    end: Duration,
}

impl Performance {
    /// Puts notes and volume changes in the order in which they are played.
    ///
    /// Notes and changes of a part that does not exist are left out, as are
    /// notes without length or outside the MIDI range, and changes after the
    /// last note.
    #[must_use]
    pub fn new(parts: Vec<Part>, notes: Vec<Note>, volumes: Vec<Volume>) -> Self {
        let mut events = Vec::with_capacity(notes.len() * 2 + volumes.len());
        add_notes(&mut events, notes, parts.len());
        let end = events.iter().map(|event| event.time).max();
        let end = end.unwrap_or(Duration::ZERO);
        events.extend(
            volumes
                .into_iter()
                .filter(|volume| volume.part < parts.len() && volume.time < end)
                .map(|volume| TimedEvent {
                    time: volume.time,
                    part: volume.part,
                    event: Event::Volume {
                        level: volume.level.min(127),
                    },
                }),
        );
        events.sort_by_key(|event| (event.time, event.event.order()));
        Self { parts, events, end }
    }

    /// Lets one more player join in.
    #[must_use]
    pub(crate) fn with_part(mut self, part: Part, notes: Vec<Note>) -> Self {
        self.parts.push(part);
        add_notes(&mut self.events, notes, self.parts.len());
        self.events
            .sort_by_key(|event| (event.time, event.event.order()));
        let last = self.events.last().map(|event| event.time);
        self.end = self.end.max(last.unwrap_or(Duration::ZERO));
        self
    }

    /// The players.
    #[must_use]
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// Everything that happens, in order.
    #[must_use]
    pub fn events(&self) -> &[TimedEvent] {
        &self.events
    }

    /// Makes it last at least this long, with rests after the last note.
    #[must_use]
    pub fn lasting(mut self, end: Duration) -> Self {
        self.end = self.end.max(end);
        self
    }

    /// When it is over: when the last note is let go, or later.
    #[must_use]
    pub fn end(&self) -> Duration {
        self.end
    }
}

fn add_notes(events: &mut Vec<TimedEvent>, notes: Vec<Note>, parts: usize) {
    for note in join_unisons(notes) {
        if note.part >= parts {
            continue;
        }
        let mut add = |time, event| {
            events.push(TimedEvent {
                time,
                part: note.part,
                event,
            });
        };
        add(
            note.start,
            Event::NoteOn {
                key: note.key,
                velocity: note.velocity,
            },
        );
        add(note.end, Event::NoteOff { key: note.key });
    }
}

/// An instrument has one of each key, so when two voices share a note, it is
/// struck by each and let go by the last.
fn join_unisons(mut notes: Vec<Note>) -> Vec<Note> {
    notes.retain(|note| {
        note.start < note.end && note.key < 128 && (1..128).contains(&note.velocity)
    });
    notes.sort_by_key(|note| (note.start, note.part, note.key));
    let mut joined: Vec<Note> = Vec::with_capacity(notes.len());
    let mut held: HashMap<(usize, u8), usize> = HashMap::new();
    for mut note in notes {
        if let Some(earlier) = held
            .get(&(note.part, note.key))
            .map(|&index| &mut joined[index])
            .filter(|earlier| earlier.end > note.start)
        {
            if earlier.start == note.start {
                earlier.end = earlier.end.max(note.end);
                earlier.velocity = earlier.velocity.max(note.velocity);
                continue;
            }
            note.end = note.end.max(earlier.end);
            earlier.end = note.start;
        }
        held.insert((note.part, note.key), joined.len());
        joined.push(note);
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn note(start: u64, end: u64, key: u8) -> Note {
        Note {
            part: 0,
            start: ms(start),
            end: ms(end),
            key,
            velocity: 80,
        }
    }

    fn play(notes: Vec<Note>) -> Vec<(u64, Event)> {
        let part = Part {
            sound: Sound::PIANO,
        };
        Performance::new(vec![part], notes, vec![])
            .events()
            .iter()
            .map(|event| (u64::try_from(event.time.as_millis()).unwrap(), event.event))
            .collect()
    }

    const ON: Event = Event::NoteOn {
        key: 60,
        velocity: 80,
    };
    const OFF: Event = Event::NoteOff { key: 60 };

    #[test]
    fn a_repeated_note_is_let_go_first() {
        assert_eq!(
            play(vec![note(100, 200, 60), note(0, 100, 60)]),
            [(0, ON), (100, OFF), (100, ON), (200, OFF)]
        );
    }

    #[test]
    fn a_unison_lasts_as_long_as_its_longest_note() {
        assert_eq!(
            play(vec![note(0, 100, 60), note(0, 400, 60)]),
            [(0, ON), (400, OFF)]
        );
    }

    #[test]
    fn a_held_note_survives_a_short_one_in_another_voice() {
        assert_eq!(
            play(vec![note(0, 400, 60), note(100, 200, 60)]),
            [(0, ON), (100, OFF), (100, ON), (400, OFF)]
        );
    }

    #[test]
    fn impossible_notes_are_left_out() {
        let elsewhere = Note {
            part: 1,
            ..note(0, 100, 60)
        };
        assert_eq!(play(vec![note(0, 0, 60), note(0, 100, 128), elsewhere]), []);
    }
}

use serde::{Deserialize, Serialize};

use crate::{
    Articulation, Duration, EntryId, NoteId, Pitch, Placement, StaffId, Syllable, Tuplet,
    is_default,
};

/// A note, chord or rest: everything that starts together in one voice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Its identity.
    pub id: EntryId,
    /// How long it is written.
    pub duration: Duration,
    /// The notes, from the lowest. A rest has none.
    #[serde(default, skip_serializing_if = "is_default")]
    pub notes: Vec<Note>,
    /// Tuplets that begin here, from the outside in.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tuplets: Vec<Tuplet>,
    /// Set for a grace note, which takes no time in the measure and belongs to
    /// the next entry that does.
    #[serde(default, skip_serializing_if = "is_default")]
    pub grace: Option<Grace>,
    /// The direction of the stem.
    #[serde(default, skip_serializing_if = "is_default")]
    pub stem: StemDirection,
    /// How it is beamed to the entry before it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub beam: Beam,
    /// Staff positions from the middle line to a rest, upwards. Automatic when
    /// not set.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rest_position: Option<i8>,
    /// Repeated strokes.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tremolo: Option<Tremolo>,
    /// Marks on the note, from the nearest outwards.
    #[serde(default, skip_serializing_if = "is_default")]
    pub articulations: Vec<Articulation>,
    /// Lyrics sung on it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub lyrics: Vec<Syllable>,
    /// Size in percent. Usually 100.
    #[serde(default = "full_size", skip_serializing_if = "is_full_size")]
    pub size: u16,
    /// Takes its time but is not printed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
    /// Printed but not played, as cue notes are.
    #[serde(default, skip_serializing_if = "is_default")]
    pub silent: bool,
}

const fn full_size() -> u16 {
    100
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde asks for it")]
const fn is_full_size(size: &u16) -> bool {
    *size == full_size()
}

impl Entry {
    /// Creates a rest.
    #[must_use]
    pub fn rest(id: EntryId, duration: impl Into<Duration>) -> Self {
        Self {
            id,
            duration: duration.into(),
            notes: Vec::new(),
            tuplets: Vec::new(),
            grace: None,
            stem: StemDirection::Auto,
            beam: Beam::Auto,
            rest_position: None,
            tremolo: None,
            articulations: Vec::new(),
            lyrics: Vec::new(),
            size: 100,
            hidden: false,
            silent: false,
        }
    }

    /// Creates a note or chord. The notes are put in order.
    #[must_use]
    pub fn chord(id: EntryId, duration: impl Into<Duration>, mut notes: Vec<Note>) -> Self {
        notes.sort_by_key(|note| (note.pitch.diatonic(), note.pitch.midi_quarter_tones()));
        Self {
            notes,
            ..Self::rest(id, duration)
        }
    }

    /// Whether it is a rest.
    #[must_use]
    pub const fn is_rest(&self) -> bool {
        self.notes.is_empty()
    }
}

/// One notehead of an entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    /// Its identity.
    pub id: NoteId,
    /// What it sounds.
    pub pitch: Pitch,
    /// The General MIDI drum that it plays, on a percussion staff. The pitch
    /// then only says where it is drawn. Chosen from the position and the
    /// notehead when not set.
    #[serde(default, skip_serializing_if = "is_default")]
    pub drum: Option<u8>,
    /// A tie that starts here.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tie: Option<Tie>,
    /// Draws the end of a tie that has no visible start, as in a second ending.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tie_from_nowhere: bool,
    /// Whether the accidental is printed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub accidental: AccidentalDisplay,
    /// The shape of the notehead.
    #[serde(default, skip_serializing_if = "is_default")]
    pub head: NoteHead,
    /// Another staff of the same instrument to draw it on.
    #[serde(default, skip_serializing_if = "is_default")]
    pub cross_staff: Option<StaffId>,
}

impl Note {
    /// Creates a note with automatic appearance.
    #[must_use]
    pub const fn new(id: NoteId, pitch: Pitch) -> Self {
        Self {
            id,
            pitch,
            drum: None,
            tie: None,
            tie_from_nowhere: false,
            accidental: AccidentalDisplay::Auto,
            head: NoteHead::Normal,
            cross_staff: None,
        }
    }
}

/// A tie to the next note of the same pitch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tie {
    /// The side it curves to.
    #[serde(default, skip_serializing_if = "is_default")]
    pub placement: Placement,
    /// Rings on without a second note.
    #[serde(default, skip_serializing_if = "is_default")]
    pub let_ring: bool,
}

/// Whether an accidental is printed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccidentalDisplay {
    /// Where the key and the notes before it require one.
    #[default]
    Auto,
    /// Always.
    Shown,
    /// Always, in parentheses.
    Parenthesised,
    /// Never.
    Hidden,
}

/// The shape of a notehead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteHead {
    /// The usual shape for the duration.
    #[default]
    Normal,
    /// A cross.
    Cross,
    /// A diamond, as for harmonics.
    Diamond,
    /// A triangle.
    Triangle,
    /// A slash, as for rhythms.
    Slash,
    /// Nothing.
    Hidden,
}

/// The direction of a stem.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StemDirection {
    /// From the position of the notes and the other voices.
    #[default]
    Auto,
    /// Up.
    Up,
    /// Down.
    Down,
    /// No stem at all.
    Hidden,
}

/// How an entry is beamed to the one before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Beam {
    /// By the time signature.
    #[default]
    Auto,
    /// Not joined: a new beam may start here.
    Break,
    /// Joined, also across a beat or a rest.
    Join,
    /// Joined by this many beams only, so that shorter values show their groups.
    Partial(u8),
}

/// A grace note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grace {
    /// A line through the stem.
    #[serde(default, skip_serializing_if = "is_default")]
    pub slashed: bool,
}

/// Repeated strokes on a note, or between two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tremolo {
    /// This many strokes through the stem.
    Repeated(u8),
    /// This many beams between this entry and the next one.
    WithNext(u8),
}

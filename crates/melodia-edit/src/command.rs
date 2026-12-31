use std::fmt;
use std::sync::Arc;

use melodia_model::{
    AccidentalDisplay, Alteration, ArticulationKind, Barline, Beam, Clef, Duration, EntryId,
    Fraction, Grace, InstrumentId, Interval, KeySignature, LAYERS, LayoutId, MarkId, MeasureId,
    Mix, NoteId, PageFormat, Pitch, Placement, StaffId, StemDirection, Tie, TimeSignature, Tremolo,
    Tuplet,
};

use crate::{
    Changed, Clip, Corner, Extent, KeyNotes, LayoutEdit, MarkEdit, NewExpression, NewLine,
    PartEdit, Place, Region, Shift, Spelling, WordEdit,
};

/// A change to a score.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Writes an entry over what is at a place. Music that is only partly
    /// covered makes room, and everything after it stays where it is.
    Enter {
        /// Where it starts.
        place: Place,
        /// What to write.
        entry: NewEntry,
    },
    /// Writes an entry at a place and moves what follows in the measure later.
    Insert {
        /// Where it starts.
        place: Place,
        /// What to write.
        entry: NewEntry,
    },
    /// Writes a tuplet over what is at a place. It holds the entry, then rests.
    EnterTuplet {
        /// Where it starts.
        place: Place,
        /// The tuplet.
        tuplet: Tuplet,
        /// Its first entry.
        entry: NewEntry,
    },
    /// Makes an entry the first of a new tuplet, which is filled with rests.
    StartTuplet {
        /// The entry.
        entry: EntryId,
        /// The tuplet.
        tuplet: Tuplet,
    },
    /// Takes entries out. What follows in the measure moves earlier. A tuplet is
    /// filled up with rests, and goes with its last note.
    Delete(Vec<EntryId>),
    /// Takes single notes out of their chords. An entry goes with its last
    /// note.
    DeleteNotes(Vec<NoteId>),
    /// Adds notes to a chord, or turns a rest into a note. Pitches that are
    /// already there are left out.
    AddNotes {
        /// The entry.
        entry: EntryId,
        /// What to add.
        pitches: Vec<Pitch>,
    },
    /// Changes notes, chords and rests as a whole.
    EditEntries {
        /// Which ones.
        entries: Vec<EntryId>,
        /// What to change.
        edit: EntryEdit,
    },
    /// Changes single notes.
    EditNotes {
        /// Which ones.
        notes: Vec<NoteId>,
        /// What to change.
        edit: NoteEdit,
    },
    /// Fills voices with rests to the end of their measures. Each place stands
    /// for its voice. A voice without entries stays empty.
    FillWithRests(Vec<Place>),
    /// Adds empty measures at the end of a piece, given by one of its measures.
    /// A final barline moves along.
    AddMeasures {
        /// Any measure of the piece.
        piece_of: MeasureId,
        /// How many.
        count: usize,
    },
    /// Puts empty measures before a measure.
    InsertMeasures {
        /// The measure that they come before.
        before: MeasureId,
        /// How many.
        count: usize,
    },
    /// Leaves rests where there was music, and takes the marks out too.
    Clear(Region),
    /// Writes copied music over what is there. A piece grows when it is too
    /// short.
    Paste {
        /// The copied music.
        clip: Arc<Clip>,
        /// Where it starts, on the upper of its staves.
        at: Corner,
    },
    /// Writes copied music before what is there, which moves later. Whole
    /// measures of all staves come as new measures. Other music moves what
    /// follows on its staves alone.
    InsertClip {
        /// The copied music.
        clip: Arc<Clip>,
        /// Where it starts, on the upper of its staves.
        at: Corner,
    },
    /// Moves notes and chord symbols up or down.
    Transpose {
        /// The music.
        region: Region,
        /// How far.
        by: Shift,
        /// The notes that were there stay too.
        keep: bool,
    },
    /// Spells notes again. They sound the same.
    Respell(Region, Spelling),
    /// Puts the music of each layer into another one, for whole measures. It
    /// replaces what is there.
    SendLayers {
        /// The measures and staves.
        region: Region,
        /// Where each layer goes. Nothing leaves it alone.
        to: [Option<usize>; LAYERS],
        /// Whether the music also stays where it was.
        copies: bool,
    },
    /// Makes a measure a pickup with this length, which does not count when
    /// measures are numbered, or an ordinary one again. When its music does not
    /// fit, the pickup is a new measure before it.
    SetPickup {
        /// The measure.
        measure: MeasureId,
        /// How long.
        length: Option<Fraction>,
    },
    /// Changes measures as a whole.
    EditMeasures {
        /// Which ones.
        measures: Vec<MeasureId>,
        /// What to change.
        edit: MeasureEdit,
    },
    /// Takes measures out of the score, with everything in them. A piece keeps
    /// at least one.
    DeleteMeasures(Vec<MeasureId>),
    /// Changes lyrics and chord symbols.
    Words(WordEdit),
    /// Changes the pages of the score or of a part. The music stays the same.
    EditLayout {
        /// The score or the part.
        layout: LayoutId,
        /// What to change.
        edit: LayoutEdit,
    },
    /// Gives the score or parts other pages.
    SetPages(Vec<(LayoutId, PageFormat)>),
    /// Makes this the list of linked parts, in this order. One that is not in
    /// it goes away, but its music stays in the score. See
    /// [`parts`](crate::parts) and [`missing_parts`](crate::missing_parts).
    SetParts(Vec<PartEdit>),
    /// Changes the clef of staves from a moment on. The notes sound as before.
    SetClef {
        /// The staves.
        staves: Vec<StaffId>,
        /// The measure, and the time in it, where the clef starts.
        from: (MeasureId, Fraction),
        /// How far it holds.
        extent: Extent,
        /// The clef.
        clef: Clef,
    },
    /// Changes the key of all staves that have none of their own.
    SetKey {
        /// The measure where it starts.
        from: MeasureId,
        /// How far it holds.
        extent: Extent,
        /// The key, as it sounds.
        key: KeySignature,
        /// What happens to the notes.
        notes: KeyNotes,
    },
    /// Changes the time signature of the score.
    SetTime {
        /// The measure where it starts.
        from: MeasureId,
        /// How far it holds.
        extent: Extent,
        /// The time signature.
        time: TimeSignature,
        /// Puts the barlines where the new time needs them. Without it, every
        /// measure keeps its notes.
        rebar: bool,
    },
    /// Puts marks on notes, chords or rests. One that is already there stays
    /// single, and rests only get what can stand on them.
    Articulate {
        /// Which ones.
        entries: Vec<EntryId>,
        /// The marks that each of them gets.
        marks: Vec<ArticulationKind>,
        /// The side that they are on.
        placement: Placement,
    },
    /// Writes an expression at places in the music.
    Express {
        /// The places. For a mark of the whole score, any staff will do.
        places: Vec<Corner>,
        /// What to write.
        expression: NewExpression,
    },
    /// Writes slurs, hairpins and other lines. Notes that come under an octave
    /// line stay on their lines and spaces, and sound in the other octave.
    Draw(Vec<NewLine>),
    /// Changes articulations, expressions or lines.
    EditMarks {
        /// Which ones.
        marks: Vec<MarkId>,
        /// What to change.
        edit: MarkEdit,
    },
    /// Takes articulations, expressions and lines out.
    DeleteMarks(Vec<MarkId>),
    /// Mixes an instrument in another way with the others. Nothing looks
    /// different after that.
    Mix {
        /// Which one.
        instrument: InstrumentId,
        /// How.
        mix: Mix,
    },
}

/// An entry that is about to be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewEntry {
    /// How long it is written.
    pub duration: Duration,
    /// The notes. A rest has none.
    pub pitches: Vec<Pitch>,
    /// Ties the notes to the next ones.
    pub tie: bool,
    /// Makes it a grace note, which is put before what is at the place and
    /// covers nothing.
    pub grace: Option<Grace>,
}

impl NewEntry {
    /// A rest.
    #[must_use]
    pub fn rest(duration: impl Into<Duration>) -> Self {
        Self::notes(duration, &[])
    }

    /// A note or chord.
    #[must_use]
    pub fn notes(duration: impl Into<Duration>, pitches: &[Pitch]) -> Self {
        Self {
            duration: duration.into(),
            pitches: pitches.to_vec(),
            tie: false,
            grace: None,
        }
    }
}

/// A change to a note, chord or rest as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryEdit {
    /// How long it is written. What follows in the measure moves along.
    Duration(Duration),
    /// Makes it a grace note, or an ordinary one again. What follows moves
    /// along.
    Grace(Option<Grace>),
    /// Turns notes into a rest.
    Rest,
    /// The direction of the stem.
    Stem(StemDirection),
    /// How it is beamed to the entry before it.
    Beam(Beam),
    /// Whether it is left out of print.
    Hidden(bool),
    /// Strokes through the stem, or none.
    Tremolo(Option<Tremolo>),
}

/// A change to a measure as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasureEdit {
    /// The barline at its end.
    Barline(Barline),
    /// Whether it counts when measures are numbered.
    Numbered(bool),
    /// Whether a repeat starts here.
    RepeatStart(bool),
    /// How many times a repeat that ends here is played in all.
    RepeatEnd(Option<u8>),
}

/// A change to a single note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteEdit {
    /// Another pitch. A tie to a note that follows takes that one along.
    Pitch(Pitch),
    /// Raises or lowers it by staff positions. It then follows the key.
    Steps(i32),
    /// Raises or lowers it by an octave or more, with the same accidental.
    Octaves(i8),
    /// Sharp, flat, natural and so on, on the same line or space. Counted from
    /// the written note, as on a transposing instrument.
    Alteration(Alteration),
    /// Raises or lowers it by semitones, on the same line or space.
    Semitones(i8),
    /// Raises or lowers it by an interval.
    Interval(Interval),
    /// Spells it as the other note with the same sound.
    Respell,
    /// Spells it again. It sounds the same.
    Spell(Spelling),
    /// A tie to the next note.
    Tie(Option<Tie>),
    /// Whether the accidental is printed.
    Accidental(AccidentalDisplay),
}

/// What came of a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    /// What looks different now.
    pub changed: Changed,
    /// The entry that was written or changed, if there is one in particular.
    pub entry: Option<EntryId>,
    /// The last note that was written or changed, if there is one in
    /// particular.
    pub note: Option<NoteId>,
}

/// Why a command changed nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// What it was about is no longer in the score.
    Gone,
    /// The measure or tuplet has no room for it.
    TooLong,
    /// The note would be higher or lower than any instrument, or have more than
    /// a double accidental.
    OutOfRange,
    /// It cannot be done to this, such as a tie on a rest.
    NotPossible,
    /// It would change nothing.
    NothingToDo,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Gone => "it is no longer in the score",
            Self::TooLong => "there is no room for it",
            Self::OutOfRange => "the note is out of range",
            Self::NotPossible => "that is not possible here",
            Self::NothingToDo => "nothing would change",
        })
    }
}

impl std::error::Error for Refusal {}

use serde::{Deserialize, Serialize};

use crate::{
    Alteration, Duration, EntryId, Fraction, GroupId, InstrumentId, Length, MarkId, MeasureId,
    NoteId, Offset, Placement, StaffId, Step, Text, is_default,
};

/// A mark on a single note, chord or rest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Articulation {
    /// Its identity.
    pub id: MarkId,
    /// What it is.
    pub kind: ArticulationKind,
    /// The side it is on.
    #[serde(default, skip_serializing_if = "is_default")]
    pub placement: Placement,
    /// The wavy line of a rolled chord goes on to the chord that is rolled at
    /// the same time on the staff below, so that both are played as one.
    #[serde(default, skip_serializing_if = "is_default")]
    pub joins_below: bool,
}

/// The marks that attach to a note.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "most names say it all")]
pub enum ArticulationKind {
    Staccato,
    /// The wedge.
    Staccatissimo,
    Tenuto,
    Accent,
    /// The upright accent.
    Marcato,
    /// The dot and line together.
    Portato,
    Fermata(FermataLength),
    Trill,
    /// The wave without a line, which starts upwards.
    ShortTrill,
    /// The wave with a line, which starts downwards.
    Mordent,
    Turn,
    InvertedTurn,
    /// A wavy line before a rolled chord.
    Arpeggio(ArpeggioDirection),
    /// The bracket before a chord that is not rolled.
    NonArpeggio,
    UpBow,
    DownBow,
    /// The small circle: a natural harmonic or an open string.
    Harmonic,
    /// The plus sign: left-hand pizzicato, stopped horn or closed hi-hat.
    Plus,
    BreathMark,
    Caesura,
    /// A fingering, such as "1" or "2-1".
    Fingering(String),
    /// Any other symbol of the music font, by its SMuFL code point.
    Symbol(char),
}

/// How long a fermata holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum FermataLength {
    Short,
    #[default]
    Normal,
    Long,
}

/// The direction in which a chord is rolled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum ArpeggioDirection {
    #[default]
    Unmarked,
    Up,
    Down,
}

/// A mark at a point in a measure: dynamics, tempo and other text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expression {
    /// Its identity.
    pub id: MarkId,
    /// Where it applies.
    pub scope: Scope,
    /// Time since the start of the measure.
    pub at: Fraction,
    /// What it is.
    pub kind: ExpressionKind,
    /// The side of the staff that it is on.
    #[serde(default, skip_serializing_if = "is_default")]
    pub placement: Placement,
    /// Takes effect in playback but is not printed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
}

/// Which staves something is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// One staff.
    Staff(StaffId),
    /// The whole piece. Printed once in the score and in every part.
    Piece,
}

/// What an expression says. The kind also decides its default look and place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpressionKind {
    /// A dynamic, optionally with words, such as "p dolce".
    Dynamic {
        /// The dynamic itself.
        dynamic: Dynamic,
        /// Words after it.
        words: Option<Text>,
    },
    /// A tempo that stays until the next one.
    Tempo(Tempo),
    /// A gradual change of tempo, such as "rit.".
    TempoChange(Text),
    /// How to play, such as "dolce".
    Expressive(Text),
    /// A playing technique, such as "pizz.".
    Technique(Text),
    /// A rehearsal mark. Numbered or lettered automatically without a text.
    RehearsalMark(Option<Text>),
}

/// A tempo mark. It may have words, a metronome mark or both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tempo {
    /// Words, such as "Allegro".
    #[serde(default, skip_serializing_if = "is_default")]
    pub words: Option<Text>,
    /// The metronome mark.
    #[serde(default, skip_serializing_if = "is_default")]
    pub metronome: Option<Metronome>,
    /// Whether the metronome mark is printed too.
    #[serde(default, skip_serializing_if = "is_default")]
    pub show_metronome: bool,
}

/// A metronome mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metronome {
    /// The note value that is counted.
    pub unit: Duration,
    /// Beats per minute, in thousandths.
    pub millibeats_per_minute: u32,
}

/// A dynamic mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "these are the marks themselves")]
pub enum Dynamic {
    Niente,
    Pppppp,
    Ppppp,
    Pppp,
    Ppp,
    Pp,
    P,
    Mp,
    Mf,
    F,
    Ff,
    Fff,
    Ffff,
    Fffff,
    Ffffff,
    Fp,
    Fz,
    Sf,
    Sfz,
    Sffz,
    Sfp,
    Sfpp,
    Rf,
    Rfz,
}

/// Something that stretches from one place to another: a slur or a line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    /// Its identity.
    pub id: MarkId,
    /// What it is.
    pub kind: LineKind,
    /// Where it starts.
    pub start: Anchor,
    /// Where it ends.
    pub end: Anchor,
    /// The side it is on.
    #[serde(default, skip_serializing_if = "is_default")]
    pub placement: Placement,
}

/// A musical position on a staff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    /// The staff.
    pub staff: StaffId,
    /// The measure.
    pub measure: MeasureId,
    /// Time since the start of the measure.
    pub at: Fraction,
}

/// What the end of a line holds on to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    /// An entry, as for slurs.
    Entry(EntryId),
    /// A point in time on a staff, as for hairpins.
    Position(Position),
}

/// The kinds of line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    /// A slur or phrase mark.
    Slur(LineStyle),
    /// Getting louder.
    Crescendo,
    /// Getting softer.
    Diminuendo,
    /// An octave line. Notes under it are written this many octaves lower than
    /// they sound: 1 for 8va, 2 for 15ma, -1 for 8vb.
    Octave(i8),
    /// The sustain pedal of a piano.
    Pedal(PedalStyle),
    /// A trill with its wavy line.
    Trill,
    /// A slide between two notes.
    Glissando(LineStyle),
    /// A bracket or plain line with text, such as "rit." with dashes.
    Text {
        /// The text at the start.
        text: Option<Text>,
        /// How the line is drawn.
        style: LineStyle,
        /// Whether the end has a hook.
        hook: bool,
    },
}

/// How a line is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    Wavy,
    /// Not drawn: only the text of the line shows.
    Hidden,
}

/// How a pedal line is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PedalStyle {
    /// "Ped." and an asterisk.
    #[default]
    Symbols,
    /// A bracket.
    Bracket,
    /// "Ped." followed by a bracket.
    SymbolAndBracket,
}

/// A syllable under a note.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Syllable {
    /// Verse, chorus or section.
    pub line: LyricLine,
    /// The text.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: Text,
    /// What connects it to the next note.
    #[serde(default, skip_serializing_if = "is_default")]
    pub connection: LyricConnection,
    /// Writes the number of the line before the text, such as "1.".
    #[serde(default, skip_serializing_if = "is_default")]
    pub numbered: bool,
    /// Where it is under its note. Nothing for the usual place.
    #[serde(default, skip_serializing_if = "is_default")]
    pub place: Option<LyricPlace>,
}

impl Syllable {
    /// A syllable in its usual place, without a number.
    #[must_use]
    pub const fn new(line: LyricLine, text: Text, connection: LyricConnection) -> Self {
        Self {
            line,
            text,
            connection,
            numbered: false,
            place: None,
        }
    }
}

/// Where a syllable is under its note: one point of the text is under one point
/// of the notehead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LyricPlace {
    /// The point of the notehead.
    pub note: LyricSide,
    /// The point of the text.
    pub text: LyricSide,
}

impl LyricPlace {
    /// The middle of the text under the middle of the notehead.
    pub const CENTRED: Self = Self {
        note: LyricSide::Centre,
        text: LyricSide::Centre,
    };

    /// Both start at the left.
    pub const LEFT: Self = Self {
        note: LyricSide::Left,
        text: LyricSide::Left,
    };
}

/// A point of a notehead or of a syllable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum LyricSide {
    Left,
    Centre,
    Right,
}

/// One line of lyrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum LyricLine {
    Verse(u8),
    Chorus(u8),
    Section(u8),
}

/// What follows a syllable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricConnection {
    /// The word is complete.
    #[default]
    End,
    /// The word goes on: hyphens.
    Hyphen,
    /// The last syllable of a word is held: a line.
    Extender,
}

/// A chord symbol above a staff.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChordSymbol {
    /// Its identity.
    pub id: MarkId,
    /// The staff.
    pub staff: StaffId,
    /// Time since the start of the measure.
    pub at: Fraction,
    /// The root, as it sounds. None is "N.C.".
    #[serde(default, skip_serializing_if = "is_default")]
    pub root: Option<ChordNote>,
    /// What follows the root, such as "m7" or "maj7(#11)".
    #[serde(default, skip_serializing_if = "is_default")]
    pub suffix: String,
    /// The bass note after a slash.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bass: Option<ChordNote>,
}

/// The name of a note in a chord symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChordNote {
    /// The note name.
    pub step: Step,
    /// How it is altered.
    #[serde(default, skip_serializing_if = "is_default")]
    pub alteration: Alteration,
}

/// Text or a small drawing that belongs to a measure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeasureText {
    /// Its identity.
    pub id: MarkId,
    /// Where it applies.
    pub scope: Scope,
    /// Time since the start of the measure.
    pub at: Fraction,
    /// The text.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: Text,
    /// The side of the staff that it is on.
    #[serde(default, skip_serializing_if = "is_default")]
    pub placement: Placement,
    /// Lines that are drawn with the text or instead of it, such as the strokes
    /// that divide two systems. They are measured from the start of the text.
    #[serde(default, skip_serializing_if = "is_default")]
    pub strokes: Vec<Stroke>,
}

/// A straight line of a drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    /// Where it starts.
    pub from: Offset,
    /// Where it ends.
    pub to: Offset,
    /// How thick it is.
    pub thickness: Length,
}

/// Anything on the page that can be moved by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Element {
    /// A whole note, chord or rest.
    Entry(EntryId),
    /// The stem of an entry.
    Stem(EntryId),
    /// The beam that starts at an entry.
    Beam(EntryId),
    /// The nth tuplet that starts at an entry.
    Tuplet(EntryId, u8),
    /// The lyrics of an entry.
    Lyric(EntryId, LyricLine),
    /// A notehead.
    Note(NoteId),
    /// The accidental of a note.
    Accidental(NoteId),
    /// The dots of a note.
    Dots(NoteId),
    /// The tie that starts at a note.
    Tie(NoteId, Segment),
    /// An articulation, expression, chord symbol or text.
    Mark(MarkId),
    /// A line or slur.
    Line(MarkId, Segment),
    /// The time signature, key or clef at the start of a measure on a staff.
    Signature(StaffId, MeasureId),
    /// The number of a measure.
    MeasureNumber(MeasureId),
    /// The name of an instrument.
    InstrumentName(InstrumentId),
    /// The bracket or name of a group.
    Group(GroupId),
}

/// A piece of something that is split over systems: 0 is the first system.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Segment(pub u16);

/// The part of an [`Element`] that was moved.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Handle {
    /// All of it.
    #[default]
    Whole,
    /// The start, or the left end.
    Start,
    /// The end, the right end, or the tip of a stem.
    End,
    /// The first control point of a slur or tie, measured from its start:
    /// `x` along the line to the other end, as if that were 2048 EVPU away,
    /// and `y` away from that line. So the shape follows the notes. See
    /// [`Adjustments`](crate::Adjustments).
    ControlStart,
    /// The second control point of a slur or tie, measured from its end in the
    /// same way.
    ControlEnd,
    /// The distance between the two sides, as of a hairpin.
    Opening,
    /// The end of the first part of a slur that goes on in the next system. Its
    /// `End` is always at the last note.
    EndAtBreak,
    /// Like `ControlStart`, for that first part.
    ControlStartAtBreak,
    /// Like `ControlEnd`, for that first part.
    ControlEndAtBreak,
}

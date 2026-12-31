use std::collections::BTreeMap;
use std::fmt;

/// Why a file could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// It is another kind of file.
    NotFinale,
    /// The file is incomplete or was changed.
    Damaged,
    /// The helper could not make sense of it, for this technical reason.
    Unreadable(String),
    /// There are no staves or measures in it.
    Empty,
    /// It is far larger than any score.
    TooLarge,
    /// Reading took too long and was stopped.
    TimedOut,
    /// The helper program is not where it should be.
    ReaderMissing,
    /// The helper program stopped or gave a strange answer.
    ReaderFailed(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFinale => f.write_str("this is not a Finale file"),
            Self::Damaged => f.write_str("the file is damaged"),
            Self::Unreadable(reason) => write!(f, "the file could not be read: {reason}"),
            Self::Empty => f.write_str("the file has no staves or measures"),
            Self::TooLarge => f.write_str("the file is too large"),
            Self::TimedOut => f.write_str("reading the file took too long"),
            Self::ReaderMissing => f.write_str("the program that reads Finale files is missing"),
            Self::ReaderFailed(reason) => {
                write!(f, "the program that reads Finale files failed: {reason}")
            }
        }
    }
}

impl std::error::Error for ImportError {}

/// What to tell someone after a file was read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The version of Finale that saved the file.
    pub saved_by: Option<Version>,
    /// What was left out or changed, and how often.
    pub losses: BTreeMap<Loss, usize>,
    /// Problems in the file itself, in technical English.
    pub problems: Vec<String>,
}

impl Report {
    pub(crate) fn lose(&mut self, loss: Loss) {
        *self.losses.entry(loss).or_default() += 1;
    }
}

/// A version of Finale, such as 27.4 or 2012.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it all")]
pub struct Version {
    pub major: i64,
    pub minor: i64,
}

/// Something in a Finale file that Melodia left out or had to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Loss {
    /// A key that is neither major nor minor became C major.
    Key,
    /// A time signature that Melodia cannot print became a plain one.
    TimeSignature,
    /// A specially drawn barline became an ordinary one.
    Barline,
    /// A repeat instruction kept its text, but does nothing in playback.
    Jump,
    /// Measure letters became numbers, or the text after them was left out.
    MeasureNumbers,
    /// The bracket of an ending is printed though it was hidden.
    HiddenEnding,
    /// A clef with an unknown sign became a treble clef.
    Clef,
    /// Staff lines with special spacing became evenly spaced.
    StaffLines,
    /// A choice in a staff's settings that Melodia does not have.
    StaffSetting,
    /// A staff changes its name partway.
    NameChange,
    /// A bracket or name that is only for some measures now covers the piece.
    Group,
    /// An odd note value is printed as the nearest one. It lasts as in Finale.
    Duration,
    /// A tuplet was removed, because its numbers make no sense.
    Tuplet,
    /// Notes in a layer start at another time than in Finale.
    Timing,
    /// A special notehead became an ordinary one.
    NoteHead,
    /// A note is drawn on its own staff instead of another instrument's.
    CrossStaff,
    /// A drawn or unknown articulation was left out.
    Articulation,
    /// A drawn expression was left out.
    ShapeExpression,
    /// The frame around a text was left out.
    Enclosure,
    /// A mark for only the score, or only the parts, is now in both.
    OnlySomeLayouts,
    /// The shape that was made by hand for a slur over two systems became
    /// automatic.
    SlurShape,
    /// A line or its text could not be drawn as it was.
    Line,
    /// Part of a chord symbol was left out.
    ChordSymbol,
    /// A fretboard diagram was left out.
    Fretboard,
    /// A symbol, or an automatic text such as the date, was left out of a text.
    TextSymbol,
    /// A text is on more pages or at another side than it was.
    PageText,
}

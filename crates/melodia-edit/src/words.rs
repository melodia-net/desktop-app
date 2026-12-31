//! Changes the words under the notes and the chord symbols over them, and reads
//! both from what someone types.

use melodia_model::{
    Alteration, ChordNote, ChordSymbol, EntryId, Fraction, Interval, Length, LyricLine, LyricStyle,
    MeasureId, Pitch, StaffId, Step, Syllable,
};

use crate::change::Change;
use crate::command::Refusal;
use crate::enter::Written;
use crate::verse::{self, LyricVoice};
use crate::{find, modify};

/// A change to the words or the chord symbols of a score.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WordEdit {
    /// Puts syllables under notes, or takes them away.
    Lyrics(Vec<LyricEdit>),
    /// Writes a chord symbol in the place of the one that is there.
    Chord {
        /// Where it goes.
        spot: ChordSpot,
        /// What it says, as it sounds. Nothing takes it away.
        name: Option<ChordName>,
    },
    /// Writes all words of a line of lyrics anew. They go under the notes that
    /// have words already, one after the other. What is left waits.
    Verse {
        /// Whose words.
        voice: LyricVoice,
        /// The line of lyrics.
        line: LyricLine,
        /// The words, with hyphens between their syllables.
        text: String,
    },
    /// Puts the next waiting word under a note.
    Assign {
        /// The note.
        entry: EntryId,
        /// The line of lyrics.
        line: LyricLine,
        /// Goes on with the notes after it until no word waits.
        all: bool,
        /// Where to take words from if none wait for the voice of the note.
        from: LyricVoice,
    },
    /// Moves the words from a note on by one note.
    Shift {
        /// The first note.
        entry: EntryId,
        /// The line of lyrics.
        line: LyricLine,
        /// To later notes. Otherwise to earlier ones, over the first word.
        later: bool,
        /// Moves only what comes before the next note without a word.
        to_gap: bool,
    },
    /// Copies a line of lyrics to the notes of another voice that start at the
    /// same time.
    Clone {
        /// Whose words.
        from: LyricVoice,
        /// Who gets them.
        to: LyricVoice,
        /// The line of lyrics.
        line: LyricLine,
    },
    /// Whether playback plays the chord symbols.
    PlayChords(bool),
    /// Changes how all lyrics are numbered and placed.
    Style(LyricStyle),
    /// How much lower the lyrics of a staff are than those of others.
    LowerStaff(StaffId, Length),
}

/// What is sung on a note in one line of lyrics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LyricEdit {
    /// The note or chord.
    pub entry: EntryId,
    /// The line of lyrics.
    pub line: LyricLine,
    /// What is sung there, in that line. Nothing takes it away.
    pub syllable: Option<Syllable>,
}

/// A moment over a staff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChordSpot {
    /// The staff.
    pub staff: StaffId,
    /// The measure.
    pub measure: MeasureId,
    /// Time since the start of the measure.
    pub at: Fraction,
}

/// What a chord symbol says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChordName {
    /// The root. None is "N.C.".
    pub root: Option<ChordNote>,
    /// What follows the root, such as "m7".
    pub suffix: String,
    /// The bass note after a slash.
    pub bass: Option<ChordNote>,
}

impl WordEdit {
    pub(crate) fn apply(&self, change: &mut Change<'_>) -> Result<Written, Refusal> {
        match self {
            Self::Lyrics(edits) => {
                for edit in edits {
                    edit.apply(change)?;
                }
                Ok((None, None))
            }
            Self::Chord { spot, name } => {
                write_chord(change, *spot, name.as_ref())?;
                Ok((None, None))
            }
            Self::Verse { voice, line, text } => verse::write(change, *voice, *line, text),
            Self::Assign {
                entry,
                line,
                all,
                from,
            } => verse::assign(change, *entry, *line, *all, *from),
            Self::Shift {
                entry,
                line,
                later,
                to_gap,
            } => verse::shift(change, *entry, *line, *later, *to_gap),
            Self::PlayChords(plays) => {
                change.silence_chords(!plays);
                Ok((None, None))
            }
            Self::Style(style) => {
                *change.lyric_style() = *style;
                Ok((None, None))
            }
            Self::LowerStaff(id, lower) => {
                let mut pieces = change.document().pieces.iter();
                let piece = pieces.position(|piece| piece.staff(*id).is_some());
                let staves = change.staves(piece.ok_or(Refusal::Gone)?);
                let mut own = staves.iter_mut().filter(|staff| staff.id == *id);
                if let Some(staff) = own.next() {
                    staff.lower_lyrics = *lower;
                }
                Ok((None, None))
            }
            Self::Clone { from, to, line } => verse::clone(change, *from, *to, *line),
        }
    }
}

impl LyricEdit {
    pub(crate) fn apply(&self, change: &mut Change<'_>) -> Result<(), Refusal> {
        let (slot, index) = change.find_entry(self.entry)?;
        change.go_on_from(slot);
        let is_rest = slot.entries(change.document()).1[index].is_rest();
        if is_rest && self.syllable.is_some() {
            return Err(Refusal::NotPossible);
        }
        modify::entry(change, self.entry, |entry| {
            entry.lyrics.retain(|syllable| syllable.line != self.line);
            if let Some(syllable) = &self.syllable {
                let place = entry.lyrics.partition_point(|own| own.line < self.line);
                let syllable = Syllable {
                    line: self.line,
                    ..syllable.clone()
                };
                entry.lyrics.insert(place, syllable);
            }
        })
    }
}

fn write_chord(
    change: &mut Change<'_>,
    spot: ChordSpot,
    name: Option<&ChordName>,
) -> Result<(), Refusal> {
    let (piece, index) = find::measure(change.document(), spot.measure)?;
    let own = &change.document().pieces[piece];
    if own.staff(spot.staff).is_none() {
        return Err(Refusal::Gone);
    }
    if spot.at < Fraction::ZERO || spot.at >= own.measure_length(index) {
        return Err(Refusal::NotPossible);
    }
    let (measure, ids) = change.measure(piece, index);
    let chords = &mut measure.chords;
    let old = chords
        .iter()
        .position(|own| (own.staff, own.at) == (spot.staff, spot.at));
    match (old, name) {
        (Some(old), None) => {
            chords.remove(old);
        }
        (None, None) => {}
        // The old one keeps its place on the page.
        (Some(old), Some(name)) => {
            let own = &mut chords[old];
            own.root = name.root;
            own.suffix.clone_from(&name.suffix);
            own.bass = name.bass;
        }
        (None, Some(name)) => {
            let place = chords.partition_point(|own| own.at <= spot.at);
            let symbol = ChordSymbol {
                id: ids.next(),
                staff: spot.staff,
                at: spot.at,
                root: name.root,
                suffix: name.suffix.clone(),
                bass: name.bass,
            };
            chords.insert(place, symbol);
        }
    }
    Ok(())
}

impl From<&ChordSymbol> for ChordName {
    fn from(symbol: &ChordSymbol) -> Self {
        Self {
            root: symbol.root,
            suffix: symbol.suffix.clone(),
            bass: symbol.bass,
        }
    }
}

impl ChordName {
    /// Reads a chord symbol as Finale does: a letter from A to G in either case,
    /// its accidentals, the suffix, and a bass note after a slash. A comma keeps
    /// a suffix that starts with an accidental apart from the root, as in
    /// `G,b9`. Nothing if it does not start with a note.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let letters = text.replace(['.', ' '], "");
        if letters.eq_ignore_ascii_case("nc") {
            return Some(Self::default());
        }
        let (root, rest) = read_note(text)?;
        let rest = rest.strip_prefix(',').unwrap_or(rest);
        // `_` and `|` are Finale's keys for a bass note below or beside.
        let bass = rest.rfind(['/', '_', '|']).and_then(|slash| {
            let (bass, end) = read_note(rest[slash + 1..].trim())?;
            end.is_empty().then_some((slash, bass))
        });
        let (suffix, bass) = match bass {
            Some((slash, bass)) => (&rest[..slash], Some(bass)),
            None => (rest, None),
        };
        // Finale's keys for the circles of diminished chords.
        let suffix = suffix.trim();
        let suffix = if let Some(rest) = suffix.strip_prefix('o') {
            format!("°{rest}")
        } else {
            suffix.replace('%', "ø")
        };
        Some(Self {
            root: Some(root),
            suffix,
            bass,
        })
    }

    /// The same chord some way higher or lower.
    #[must_use]
    pub fn transposed(&self, by: Interval) -> Self {
        let note = |note: ChordNote| {
            let moved = Pitch::new(note.step, note.alteration, 4).transposed(by);
            ChordNote {
                step: moved.step,
                alteration: moved.alteration,
            }
        };
        Self {
            root: self.root.map(note),
            suffix: self.suffix.clone(),
            bass: self.bass.map(note),
        }
    }
}

/// What someone would type for it.
impl std::fmt::Display for ChordName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Some(root) = self.root else {
            return f.write_str("N.C.");
        };
        write_note(f, root)?;
        if self.suffix.starts_with(['b', '#', '♭', '♯', 'x']) {
            f.write_str(",")?;
        }
        f.write_str(&self.suffix)?;
        if let Some(bass) = self.bass {
            f.write_str("/")?;
            write_note(f, bass)?;
        }
        Ok(())
    }
}

fn write_note(f: &mut std::fmt::Formatter<'_>, note: ChordNote) -> std::fmt::Result {
    let sign = match note.alteration {
        Alteration::DOUBLE_FLAT => "bb",
        Alteration::FLAT => "b",
        Alteration::SHARP => "#",
        Alteration::DOUBLE_SHARP => "##",
        _ => "",
    };
    // A step is named after its letter.
    write!(f, "{:?}{sign}", note.step)
}

fn read_note(text: &str) -> Option<(ChordNote, &str)> {
    let letter = text.chars().next()?.to_ascii_uppercase();
    let step = match letter {
        'A' => Step::A,
        'B' => Step::B,
        'C' => Step::C,
        'D' => Step::D,
        'E' => Step::E,
        'F' => Step::F,
        'G' => Step::G,
        _ => return None,
    };
    let rest = &text[1..];
    let signs = [
        ("bb", Alteration::DOUBLE_FLAT),
        ("♭♭", Alteration::DOUBLE_FLAT),
        ("##", Alteration::DOUBLE_SHARP),
        ("♯♯", Alteration::DOUBLE_SHARP),
        ("x", Alteration::DOUBLE_SHARP),
        ("b", Alteration::FLAT),
        ("♭", Alteration::FLAT),
        ("#", Alteration::SHARP),
        ("♯", Alteration::SHARP),
    ];
    let found = signs
        .iter()
        .find_map(|(sign, alteration)| Some((*alteration, rest.strip_prefix(sign)?)));
    let (alteration, rest) = found.unwrap_or((Alteration::NATURAL, rest));
    Some((ChordNote { step, alteration }, rest))
}

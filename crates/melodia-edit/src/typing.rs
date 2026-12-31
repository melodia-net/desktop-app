//! Typing words and chord symbols straight into the score, as in Finale.
//!
//! The window shows a text field at one note. When someone goes on to the next
//! one, what was typed is written into the score. Everything here works on that
//! text, so that it can be tested without a window.

use std::collections::BTreeSet;

use melodia_model::{
    Document, Entry, EntryId, Fraction, Interval, LyricConnection, LyricLine, StaffId, Syllable,
    Text, TextContent, timed,
};

use crate::find::{self, Slot};
use crate::{ChordName, ChordSpot, Command, Done, Editor, LyricEdit, Refusal, WordEdit};

/// Where typing goes on after a syllable or a chord.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    /// To the next note, after a complete word. Lyrics: Space.
    Next,
    /// To the next note, in the middle of a word. Lyrics: a hyphen.
    Hyphen,
    /// To the next note, which changes nothing here.
    Right,
    /// To the note before.
    Left,
    /// To the measure after this one. For chords.
    NextMeasure,
    /// To the measure before this one. For chords.
    PreviousMeasure,
    /// To the line of lyrics with the number before.
    LineUp,
    /// To the line of lyrics with the number after.
    LineDown,
    /// Nowhere: typing ends.
    Stay,
}

/// Words that are being typed under the notes of one voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LyricTyping {
    entry: EntryId,
    line: LyricLine,
    /// The last word is held by the notes that someone went over since.
    holds: bool,
}

impl LyricTyping {
    /// Starts at a note. On a rest, or a note that only goes on with the one
    /// before, nobody sings a new syllable.
    #[must_use]
    pub fn start(document: &Document, entry: EntryId, line: LyricLine) -> Option<Self> {
        let voice = Voice::of(document, entry)?;
        voice.is_sung(voice.now).then_some(Self {
            entry,
            line,
            holds: false,
        })
    }

    /// The note that is being given words.
    #[must_use]
    pub const fn entry(&self) -> EntryId {
        self.entry
    }

    /// The line of lyrics.
    #[must_use]
    pub const fn line(&self) -> LyricLine {
        self.line
    }

    /// What is sung there now.
    #[must_use]
    pub fn text(&self, document: &Document) -> String {
        let entry = find::entry(document, self.entry);
        let found = entry.ok().and_then(|(slot, index)| {
            let entry = &slot.entries(document).1[index];
            syllable(entry, self.line)
        });
        found.map_or_else(String::new, |own| own.text.to_plain())
    }

    /// Writes what was typed at this note, and goes on.
    ///
    /// # Errors
    /// Says why nothing was written. Typing then stays where it is. That the
    /// score already said the same is no error.
    pub fn leave(
        &mut self,
        editor: &mut Editor,
        typed: &str,
        go: Go,
    ) -> Result<Option<Done>, Refusal> {
        let document = editor.document();
        let voice = Voice::of(document, self.entry).ok_or(Refusal::Gone)?;
        let mut edits = Vec::new();
        let typed = typed.trim_matches([' ', '-', '\n', '\r', '\t']);
        if typed.is_empty() {
            self.pass_by(&voice, go, &mut edits);
        } else {
            self.write(&voice, typed, go, &mut edits);
        }
        let result = match editor.run(&Command::Words(WordEdit::Lyrics(edits))) {
            Ok(done) => Some(done),
            Err(Refusal::NothingToDo) => None,
            Err(refusal) => return Err(refusal),
        };
        self.go(editor.document(), go);
        Ok(result)
    }

    /// Puts a syllable at this note.
    fn write(&mut self, voice: &Voice<'_>, typed: &str, go: Go, edits: &mut Vec<LyricEdit>) {
        let old = syllable(voice.entries[voice.now], self.line);
        let next = voice.next_sung(voice.now);
        let before = old.map(|old| old.connection);
        let is_tied = voice.is_tied_on(voice.now);
        // More notes sing it, unless the next one has its own syllable.
        let is_held = before == Some(LyricConnection::Extender)
            && next.is_some_and(|next| syllable(voice.entries[next], self.line).is_none());
        let connection = match (go, before) {
            (Go::Hyphen, _) => LyricConnection::Hyphen,
            (Go::Next, _) if is_tied || is_held => LyricConnection::Extender,
            (Go::Next, _) => LyricConnection::End,
            (_, Some(LyricConnection::Hyphen)) => LyricConnection::Hyphen,
            _ if is_tied || is_held => LyricConnection::Extender,
            _ => LyricConnection::End,
        };
        self.holds = is_tied && connection == LyricConnection::Extender && !is_held;
        if self.holds && go == Go::Stay {
            self.end_line(voice, next, edits);
        }
        let mut new = old
            .cloned()
            .unwrap_or_else(|| Syllable::new(self.line, Text::default(), connection));
        new.connection = connection;
        new.text = with_words(&new.text, typed);
        edits.push(self.edit(voice.entries[voice.now], Some(new)));

        // The word before is held no longer than up to here.
        if let Some(last) = voice.last_with(self.line, voice.now)
            && let Some(own) = syllable(voice.entries[last], self.line)
            && own.connection == LyricConnection::Extender
            && voice.next_sung(last) == Some(voice.now)
            && !voice.is_tied_on(last)
        {
            edits.push(self.connect(voice.entries[last], own, LyricConnection::End));
        }
    }

    /// Goes over a note without a syllable of its own.
    fn pass_by(&mut self, voice: &Voice<'_>, go: Go, edits: &mut Vec<LyricEdit>) {
        let here = voice.entries[voice.now];
        let old = syllable(here, self.line);
        let last = voice.last_with(self.line, voice.now);
        let last = last.filter(|&last| voice.reaches(last, voice.now));
        let before = last.and_then(|last| {
            let entry = voice.entries[last];
            Some((entry, syllable(entry, self.line)?))
        });
        // An empty syllable is where the line after a word ends. Only the space
        // bar and the hyphen take it away.
        let had_words = old.is_some_and(|old| !old.text.runs.is_empty());
        if had_words || (old.is_some() && matches!(go, Go::Next | Go::Hyphen)) {
            edits.push(self.edit(here, None));
        }
        let before = before.filter(|(_, own)| !own.text.runs.is_empty());
        match (go, before) {
            (Go::Hyphen, Some((entry, own))) => {
                edits.push(self.connect(entry, own, LyricConnection::Hyphen));
            }
            (Go::Next, Some((entry, own))) if own.connection == LyricConnection::End => {
                edits.push(self.connect(entry, own, LyricConnection::Extender));
                self.holds = true;
            }
            (Go::Next, Some(_)) if old.is_some() && !had_words => self.holds = true,
            _ => {}
        }
        if self.holds && !matches!(go, Go::Next | Go::Hyphen | Go::Right) {
            self.end_line(voice, Some(voice.now), edits);
            self.holds = false;
        }
    }

    /// Ends the line after a held word before a note, which would go on to the
    /// next rest otherwise.
    fn end_line(&self, voice: &Voice<'_>, at: Option<usize>, edits: &mut Vec<LyricEdit>) {
        let Some(at) = at.filter(|&at| syllable(voice.entries[at], self.line).is_none()) else {
            return;
        };
        let end = Syllable::new(self.line, Text::default(), LyricConnection::End);
        edits.push(self.edit(voice.entries[at], Some(end)));
    }

    fn edit(&self, entry: &Entry, syllable: Option<Syllable>) -> LyricEdit {
        LyricEdit {
            entry: entry.id,
            line: self.line,
            syllable,
        }
    }

    fn connect(&self, entry: &Entry, old: &Syllable, connection: LyricConnection) -> LyricEdit {
        let syllable = Syllable {
            connection,
            ..old.clone()
        };
        self.edit(entry, Some(syllable))
    }

    fn go(&mut self, document: &Document, go: Go) {
        let Some(voice) = Voice::of(document, self.entry) else {
            return;
        };
        let next = match go {
            Go::Next | Go::Hyphen | Go::Right => voice.next_sung(voice.now),
            Go::Left => voice.previous_sung(voice.now),
            Go::LineUp | Go::LineDown => {
                self.line = other_line(self.line, go == Go::LineDown);
                None
            }
            Go::Stay | Go::NextMeasure | Go::PreviousMeasure => None,
        };
        if let Some(next) = next {
            self.entry = voice.entries[next].id;
        }
        if !matches!(go, Go::Next | Go::Hyphen | Go::Right) {
            self.holds = false;
        }
    }
}

fn other_line(line: LyricLine, down: bool) -> LyricLine {
    let step = |number: u8| {
        if down {
            number.saturating_add(1)
        } else {
            number.saturating_sub(1).max(1)
        }
    };
    match line {
        LyricLine::Verse(number) => LyricLine::Verse(step(number)),
        LyricLine::Chorus(number) => LyricLine::Chorus(step(number)),
        LyricLine::Section(number) => LyricLine::Section(step(number)),
    }
}

/// Other words in the look of a text. The same words keep all of their looks.
pub(crate) fn with_words(old: &Text, words: &str) -> Text {
    if old.to_plain() == words {
        return old.clone();
    }
    let mut new = Text::plain(words);
    let mut plain = old.runs.iter();
    let first = plain.find(|run| matches!(run.content, TextContent::Plain(_)));
    if let Some(first) = first {
        new.runs[0].style = first.style.clone();
    }
    new
}

pub(crate) fn syllable(entry: &Entry, line: LyricLine) -> Option<&Syllable> {
    entry.lyrics.iter().find(|own| own.line == line)
}

/// All entries of one voice of a staff, from the first measure to the last.
pub(crate) struct Voice<'a> {
    pub(crate) entries: Vec<&'a Entry>,
    /// The measure and the moment that each of them starts at.
    pub(crate) starts: Vec<(usize, Fraction)>,
    /// The entry that someone is at.
    pub(crate) now: usize,
}

impl<'a> Voice<'a> {
    pub(crate) fn of(document: &'a Document, entry: EntryId) -> Option<Self> {
        let (own, _) = find::entry(document, entry).ok()?;
        let mut voice = Self::whole(document, own);
        voice.now = voice.entries.iter().position(|own| own.id == entry)?;
        Some(voice)
    }

    /// The voice that a row of entries belongs to, from its start.
    pub(crate) fn whole(document: &'a Document, own: Slot) -> Self {
        let (mut entries, mut starts) = (Vec::new(), Vec::new());
        for (measure, content) in document.pieces[own.piece].measures.iter().enumerate() {
            let slot = Slot { measure, ..own };
            let music = content.music.get(&own.staff);
            let passages = match own.passage {
                None => vec![None],
                Some(_) => {
                    let count = music.map_or(0, |music| music.layers[own.layer].second.len());
                    (0..count).map(Some).collect()
                }
            };
            for passage in passages {
                let (start, row) = Slot { passage, ..slot }.entries(document);
                for own in timed(start, row) {
                    if own.entry.grace.is_none() {
                        entries.push(own.entry);
                        starts.push((measure, own.at));
                    }
                }
            }
        }
        Self {
            entries,
            starts,
            now: 0,
        }
    }

    /// Whether a syllable can start on an entry.
    pub(crate) fn is_sung(&self, index: usize) -> bool {
        !self.entries[index].is_rest()
            && !index.checked_sub(1).is_some_and(|before| {
                let notes = &self.entries[before].notes;
                self.entries[index].notes.iter().all(|note| {
                    let mut same = notes.iter().filter(|own| own.pitch == note.pitch);
                    same.any(|own| own.tie.is_some_and(|tie| !tie.let_ring))
                })
            })
    }

    /// Whether an entry goes on in the next one.
    pub(crate) fn is_tied_on(&self, index: usize) -> bool {
        let next = self.entries.get(index + 1);
        next.is_some_and(|next| !next.is_rest()) && !self.is_sung(index + 1)
    }

    pub(crate) fn next_sung(&self, from: usize) -> Option<usize> {
        (from + 1..self.entries.len()).find(|&index| self.is_sung(index))
    }

    fn previous_sung(&self, from: usize) -> Option<usize> {
        (0..from).rev().find(|&index| self.is_sung(index))
    }

    /// The last entry before another that has a syllable in a line.
    fn last_with(&self, line: LyricLine, before: usize) -> Option<usize> {
        let mut all = (0..before).rev();
        all.find(|&index| syllable(self.entries[index], line).is_some())
    }

    /// Whether no rest is between two entries.
    pub(crate) fn reaches(&self, from: usize, to: usize) -> bool {
        !self.entries[from..to].iter().any(|entry| entry.is_rest())
    }
}

/// Chord symbols that are being typed over a staff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChordTyping {
    spot: ChordSpot,
}

impl ChordTyping {
    /// Starts at the last note or beat up to a moment.
    #[must_use]
    pub fn start(document: &Document, spot: ChordSpot) -> Option<Self> {
        let (piece, index) = find::measure(document, spot.measure).ok()?;
        document.pieces[piece].staff(spot.staff)?;
        let moments = moments(document, piece, index, spot.staff);
        let at = moments.range(..=spot.at).next_back().copied();
        Some(Self {
            spot: ChordSpot {
                at: at.unwrap_or(Fraction::ZERO),
                ..spot
            },
        })
    }

    /// Where the chord goes.
    #[must_use]
    pub const fn spot(&self) -> ChordSpot {
        self.spot
    }

    /// The chord that is there now, as someone would type it: as written for a
    /// transposing instrument.
    #[must_use]
    pub fn text(&self, document: &Document) -> String {
        let Ok((piece, index)) = find::measure(document, self.spot.measure) else {
            return String::new();
        };
        let mut chords = document.pieces[piece].measures[index].chords.iter();
        let place = (self.spot.staff, self.spot.at);
        let found = chords.find(|own| (own.staff, own.at) == place);
        found.map_or_else(String::new, |symbol| {
            let interval = self.transposition(document, piece, index);
            ChordName::from(symbol).transposed(interval).to_string()
        })
    }

    /// How someone would type a chord here that sounds like this.
    #[must_use]
    pub fn written(&self, document: &Document, sounding: &ChordName) -> String {
        let Ok((piece, index)) = find::measure(document, self.spot.measure) else {
            return String::new();
        };
        let interval = self.transposition(document, piece, index);
        sounding.transposed(interval).to_string()
    }

    fn transposition(&self, document: &Document, piece: usize, index: usize) -> Interval {
        let ChordSpot { staff, measure, at } = self.spot;
        let place = crate::Place::new(staff, measure, at);
        // Octave lines move notes, not chord symbols.
        find::written_under(document, &document.pieces[piece], index, place, &[])
    }

    /// Writes what was typed at this moment, and goes on.
    ///
    /// # Errors
    /// Says why nothing was written. Typing then stays where it is. A text that
    /// is no chord is [`Refusal::NotPossible`].
    pub fn leave(
        &mut self,
        editor: &mut Editor,
        typed: &str,
        go: Go,
    ) -> Result<Option<Done>, Refusal> {
        let document = editor.document();
        let mut result = None;
        // What was not changed stays as it is, also where it was imported.
        if typed.trim() != self.text(document) {
            let (piece, index) = find::measure(document, self.spot.measure)?;
            let name = if typed.trim().is_empty() {
                None
            } else {
                let written = ChordName::read(typed).ok_or(Refusal::NotPossible)?;
                let interval = self.transposition(document, piece, index);
                Some(written.transposed(interval.inverted()))
            };
            let spot = self.spot;
            match editor.run(&Command::Words(WordEdit::Chord { spot, name })) {
                Ok(done) => result = Some(done),
                Err(Refusal::NothingToDo) => {}
                Err(refusal) => return Err(refusal),
            }
        }
        self.go(editor.document(), go);
        Ok(result)
    }

    fn go(&mut self, document: &Document, go: Go) {
        let Ok((piece, index)) = find::measure(document, self.spot.measure) else {
            return;
        };
        let measures = &document.pieces[piece].measures;
        let here = moments(document, piece, index, self.spot.staff);
        let at = self.spot.at;
        let (index, at) = match go {
            Go::Next | Go::Hyphen | Go::Right => {
                let later = here.iter().find(|moment| **moment > at);
                later.map_or((index + 1, Fraction::ZERO), |at| (index, *at))
            }
            Go::Left => match (here.range(..at).next_back(), index.checked_sub(1)) {
                (Some(at), _) => (index, *at),
                (None, Some(before)) => {
                    let all = moments(document, piece, before, self.spot.staff);
                    (before, all.last().copied().unwrap_or(Fraction::ZERO))
                }
                (None, None) => return,
            },
            Go::NextMeasure => (index + 1, Fraction::ZERO),
            Go::PreviousMeasure => (index.saturating_sub(1), Fraction::ZERO),
            Go::LineUp | Go::LineDown | Go::Stay => return,
        };
        if let Some(measure) = measures.get(index) {
            self.spot.measure = measure.id;
            self.spot.at = at;
        }
    }
}

/// The notes, beats and chord symbols of a staff in a measure.
fn moments(document: &Document, piece: usize, index: usize, staff: StaffId) -> BTreeSet<Fraction> {
    let piece = &document.pieces[piece];
    let measure = &piece.measures[index];
    let mut all = BTreeSet::from([Fraction::ZERO]);
    let mut beat = Fraction::ZERO;
    for length in piece.time_at(staff, index).beats() {
        all.insert(beat);
        beat += length;
    }
    let layers = measure.music.get(&staff).map(|music| &music.layers);
    for (start, entries) in layers.into_iter().flatten().flat_map(|own| own.passages()) {
        all.extend(timed(start, entries).iter().map(|own| own.at));
    }
    let chords = measure.chords.iter().filter(|own| own.staff == staff);
    all.extend(chords.map(|own| own.at));
    let length = piece.measure_length(index);
    all.retain(|at| *at < length);
    all.insert(Fraction::ZERO);
    all
}

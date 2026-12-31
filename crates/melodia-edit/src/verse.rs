//! Whole lines of lyrics, as the Lyrics window shows them: their text, and the
//! words that still wait for a note.

use std::collections::{BTreeMap, BTreeSet};

use melodia_model::{
    Document, EntryId, LyricConnection, LyricLine, LyricPlace, StaffId, Syllable, Text,
    WaitingLyrics,
};

use crate::change::Change;
use crate::command::Refusal;
use crate::enter::Written;
use crate::find::{self, Slot};
use crate::typing::{Voice, syllable, with_words};
use crate::words::LyricEdit;

/// A voice that sings: one of a layer of a staff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LyricVoice {
    /// The staff.
    pub staff: StaffId,
    /// The layer, from 0.
    pub layer: usize,
    /// Whether it is the second voice of the layer.
    pub second: bool,
}

impl LyricVoice {
    /// The first voice of a staff.
    #[must_use]
    pub const fn first(staff: StaffId) -> Self {
        Self {
            staff,
            layer: 0,
            second: false,
        }
    }

    /// The voice that an entry belongs to.
    #[must_use]
    pub fn of(document: &Document, entry: EntryId) -> Option<Self> {
        let (slot, _) = find::entry(document, entry).ok()?;
        Some(Self::of_slot(slot))
    }

    const fn of_slot(slot: Slot) -> Self {
        Self {
            staff: slot.staff,
            layer: slot.layer,
            second: slot.passage.is_some(),
        }
    }

    fn piece(self, document: &Document) -> Result<usize, Refusal> {
        let mut pieces = document.pieces.iter();
        let piece = pieces.position(|piece| piece.staff(self.staff).is_some());
        piece.ok_or(Refusal::Gone)
    }

    fn notes(self, document: &Document) -> Result<Voice<'_>, Refusal> {
        let slot = Slot {
            piece: self.piece(document)?,
            measure: 0,
            staff: self.staff,
            layer: self.layer,
            passage: self.second.then_some(0),
        };
        Ok(Voice::whole(document, slot))
    }

    fn waiting(self, document: &Document, line: LyricLine) -> &str {
        let mut all = document.pieces.iter().flat_map(|own| &own.waiting_lyrics);
        let found = all.find(|own| self.owns(own) && own.line == line);
        found.map_or("", |own| &own.text)
    }

    fn owns(self, words: &WaitingLyrics) -> bool {
        (self.staff, self.layer, self.second) == (words.staff, words.layer, words.second)
    }
}

/// A syllable in a text.
struct Token {
    word: String,
    hyphen: bool,
    /// Where the text goes on after it.
    end: usize,
}

/// A hyphen inside a syllable, which is no end of one.
const HARD_HYPHEN: char = '\u{2011}';

fn tokens(text: &str) -> Vec<Token> {
    let mut all: Vec<Token> = Vec::new();
    let mut word = String::new();
    for (at, letter) in text.char_indices() {
        let end = at + letter.len_utf8();
        let hyphen = letter == '-';
        if !hyphen && !matches!(letter, ' ' | '\n' | '\r' | '\t') {
            word.push(letter);
        } else if !word.is_empty() {
            let word = std::mem::take(&mut word);
            all.push(Token { word, hyphen, end });
        } else if let Some(last) = all.last_mut() {
            // More hyphens and spaces belong to the word before.
            last.hyphen |= hyphen;
            last.end = end;
        }
    }
    if !word.is_empty() {
        all.push(Token {
            word,
            hyphen: false,
            end: text.len(),
        });
    }
    all
}

/// A syllable as the text shows it.
fn shown(text: &Text) -> String {
    let plain = text.to_plain();
    plain.trim().replace(' ', "\u{A0}").replace('-', "\u{2011}")
}

/// The entries that have a word in a line, not only the end of one.
fn sung(voice: &Voice<'_>, line: LyricLine) -> Vec<usize> {
    let has_word = |index: &usize| word_at(voice, *index, line).is_some();
    (0..voice.entries.len()).filter(has_word).collect()
}

fn word_at<'a>(voice: &Voice<'a>, index: usize, line: LyricLine) -> Option<&'a Syllable> {
    syllable(voice.entries[index], line).filter(|own| !own.text.runs.is_empty())
}

/// All words of a line of lyrics: those under notes, then those that wait.
#[must_use]
pub fn verse_text(document: &Document, voice: LyricVoice, line: LyricLine) -> String {
    let Ok(notes) = voice.notes(document) else {
        return String::new();
    };
    let mut text = String::new();
    for index in sung(&notes, line) {
        if let Some(own) = word_at(&notes, index, line) {
            text += &shown(&own.text);
            let hyphen = own.connection == LyricConnection::Hyphen;
            text.push(if hyphen { '-' } else { ' ' });
        }
    }
    let waiting = voice.waiting(document, line);
    if waiting.is_empty() {
        text.truncate(text.trim_end_matches(' ').len());
    }
    text + waiting
}

/// A word on its way to a note.
#[derive(Clone)]
struct Word {
    text: Text,
    hyphen: bool,
    /// What came after it before, if that does not depend on its new note.
    before: Option<LyricConnection>,
    numbered: bool,
    place: Option<LyricPlace>,
}

impl Word {
    fn of(own: &Syllable) -> Self {
        Self {
            text: own.text.clone(),
            hyphen: own.connection == LyricConnection::Hyphen,
            before: Some(own.connection),
            numbered: own.numbered,
            place: own.place,
        }
    }
}

type Edits = Vec<LyricEdit>;

/// What to change so that a line of lyrics has just these words. `ends` are
/// more notes at which a held word ends.
fn lay(
    voice: &Voice<'_>,
    line: LyricLine,
    words: &BTreeMap<usize, Word>,
    mut ends: BTreeSet<usize>,
) -> Edits {
    let mut new: BTreeMap<usize, Syllable> = BTreeMap::new();
    for (&index, word) in words {
        let own = word_at(voice, index, line).map(|own| own.connection);
        let old = word.before.or(own);
        let was_held = old == Some(LyricConnection::Extender);
        let is_tied = voice.is_tied_on(index);
        let next = voice.next_sung(index);
        let is_free = next.is_some_and(|next| !words.contains_key(&next));
        let later = words.range(index + 1..).next().map(|(later, _)| *later);
        let fills_gap = is_free && later.is_some_and(|later| voice.reaches(index, later));
        let connection = if word.hyphen {
            LyricConnection::Hyphen
        } else if old == Some(LyricConnection::End) {
            LyricConnection::End
        } else if is_tied || fills_gap || (was_held && is_free) {
            LyricConnection::Extender
        } else {
            LyricConnection::End
        };
        if connection == LyricConnection::Extender {
            if was_held {
                // Where the line ended before, it ends still.
                let up_to = later.unwrap_or(voice.entries.len());
                let end = (index + 1..up_to)
                    .find(|&at| syllable(voice.entries[at], line).is_some())
                    .filter(|&at| word_at(voice, at, line).is_none());
                ends.extend(end);
            } else if is_free && !fills_gap {
                ends.extend(next);
            }
        }
        let syllable = Syllable {
            numbered: word.numbered,
            place: word.place,
            ..Syllable::new(line, word.text.clone(), connection)
        };
        new.insert(index, syllable);
    }
    for end in ends {
        new.entry(end)
            .or_insert_with(|| Syllable::new(line, Text::default(), LyricConnection::End));
    }
    let mut edits = Vec::new();
    for (index, entry) in voice.entries.iter().enumerate() {
        let wanted = new.remove(&index);
        if syllable(entry, line) != wanted.as_ref() {
            edits.push(LyricEdit {
                entry: entry.id,
                line,
                syllable: wanted,
            });
        }
    }
    edits
}

/// Changes the words under notes, and those that wait for a voice.
fn finish(
    change: &mut Change<'_>,
    line: LyricLine,
    edits: &Edits,
    waiting: &[(LyricVoice, String)],
) -> Result<Written, Refusal> {
    for edit in edits {
        edit.apply(change)?;
    }
    for (voice, text) in waiting {
        let piece = voice.piece(change.document())?;
        if voice.waiting(change.document(), line) == text {
            continue;
        }
        let all = change.waiting_lyrics(piece);
        all.retain(|own| !(voice.owns(own) && own.line == line));
        if !text.is_empty() {
            all.push(WaitingLyrics {
                staff: voice.staff,
                layer: voice.layer,
                second: voice.second,
                line,
                text: text.clone(),
            });
        }
    }
    Ok((None, None))
}

/// The words of a text one after the other at some notes, and what is left of
/// the text.
fn spread(
    voice: &Voice<'_>,
    line: LyricLine,
    text: &str,
    notes: &[usize],
) -> (BTreeMap<usize, Word>, String) {
    let tokens = tokens(text);
    let old: Vec<&Syllable> = sung(voice, line)
        .into_iter()
        .filter_map(|index| word_at(voice, index, line))
        .collect();
    let is_same = |old: &Syllable, new: &Token| shown(&old.text) == new.word;
    // Words that only moved keep their looks.
    let start = old.iter().zip(&tokens);
    let start = start.take_while(|(old, new)| is_same(old, new)).count();
    let end = old[start..].iter().rev().zip(tokens[start..].iter().rev());
    let end = end.take_while(|(old, new)| is_same(old, new)).count();
    let words = notes.iter().zip(&tokens).enumerate();
    let words = words.map(|(index, (note, token))| {
        let from_end = tokens.len() - index;
        let own = if index < start {
            old.get(index)
        } else if from_end <= end {
            old.get(old.len() - from_end)
        } else {
            None
        };
        let like = own.or_else(|| old.get(index)).or_else(|| old.last());
        let text = match (own, like) {
            (Some(own), _) => own.text.clone(),
            (None, Some(like)) => with_words(&like.text, &plain(&token.word)),
            (None, None) => Text::plain(plain(&token.word)),
        };
        let word = Word {
            text,
            hyphen: token.hyphen,
            before: None,
            numbered: own.is_some_and(|own| own.numbered),
            place: own.and_then(|own| own.place),
        };
        (*note, word)
    });
    let words = words.collect();
    let rest = match notes.len().min(tokens.len()).checked_sub(1) {
        Some(last) => text[tokens[last].end..].trim_start_matches([' ', '\n', '\r', '\t']),
        None => text,
    };
    // Spaces at the end are not worth waiting for.
    let rest = if tokens.len() > notes.len() { rest } else { "" };
    (words, rest.to_owned())
}

fn plain(word: &str) -> String {
    word.replace(HARD_HYPHEN, "-")
}

pub(crate) fn write(
    change: &mut Change<'_>,
    voice: LyricVoice,
    line: LyricLine,
    text: &str,
) -> Result<Written, Refusal> {
    let notes = voice.notes(change.document())?;
    let (words, rest) = spread(&notes, line, text, &sung(&notes, line));
    let edits = lay(&notes, line, &words, BTreeSet::new());
    finish(change, line, &edits, &[(voice, rest)])
}

pub(crate) fn assign(
    change: &mut Change<'_>,
    entry: EntryId,
    line: LyricLine,
    all: bool,
    from: LyricVoice,
) -> Result<Written, Refusal> {
    let document = change.document();
    let notes = Voice::of(document, entry).ok_or(Refusal::Gone)?;
    if !notes.is_sung(notes.now) {
        return Err(Refusal::NotPossible);
    }
    let own = LyricVoice::of(document, entry).ok_or(Refusal::Gone)?;
    let mut places = sung(&notes, line);
    let mut text = verse_text(document, own, line);
    let mut waiting = Vec::new();
    if text.is_empty() {
        // Another voice sings the same words, or gets them in its place.
        text = verse_text(document, from, line);
        if sung(&from.notes(document)?, line).is_empty() {
            waiting.push((from, String::new()));
        }
    }
    let count = tokens(&text).len();
    if places.len() >= count {
        return Err(Refusal::NothingToDo);
    }
    let mut next = Some(notes.now);
    while let Some(note) = next.filter(|_| places.len() < count) {
        if let Err(index) = places.binary_search(&note) {
            places.insert(index, note);
        }
        next = notes.next_sung(note).filter(|_| all);
    }
    let (mut words, rest) = spread(&notes, line, &text, &places);
    // The notes that someone went over hold the word before.
    if word_at(&notes, notes.now, line).is_none()
        && let Some((_, before)) = words.range_mut(..notes.now).next_back()
    {
        before.before = Some(LyricConnection::Extender);
    }
    let edits = lay(&notes, line, &words, BTreeSet::new());
    waiting.push((own, rest));
    finish(change, line, &edits, &waiting)
}

pub(crate) fn shift(
    change: &mut Change<'_>,
    entry: EntryId,
    line: LyricLine,
    later: bool,
    to_gap: bool,
) -> Result<Written, Refusal> {
    let document = change.document();
    let own = LyricVoice::of(document, entry).ok_or(Refusal::Gone)?;
    let notes = Voice::of(document, entry).ok_or(Refusal::Gone)?;
    let find = |index| word_at(&notes, index, line).map(Word::of);
    let mut words: BTreeMap<usize, Word> = sung(&notes, line)
        .into_iter()
        .filter_map(|index| Some((index, find(index)?)))
        .collect();
    let mut waiting = own.waiting(document, line).to_owned();
    // The notes that take part. A word that is not at one, as in an imported
    // score, stays.
    let mut places = Vec::new();
    let mut next = Some(notes.now).filter(|&now| notes.is_sung(now));
    while let Some(note) = next {
        places.push(note);
        // The first note may be empty when words come to it from the right.
        let is_gap = !words.contains_key(&note) && (later || places.len() > 1);
        next = notes.next_sung(note).filter(|_| !(to_gap && is_gap));
    }
    let moved: Vec<Option<Word>> = places.iter().map(|place| words.remove(place)).collect();
    if later {
        if let Some(Some(last)) = moved.last() {
            let end = if last.hyphen { "-" } else { " " };
            waiting = format!("{}{end}{waiting}", shown(&last.text));
            waiting.truncate(waiting.trim_end_matches(' ').len());
        }
        let to = places.iter().skip(1).copied();
        words.extend(to.zip(moved).filter_map(|(to, word)| Some((to, word?))));
    } else {
        let to = places.iter().copied().zip(moved.into_iter().skip(1));
        words.extend(to.filter_map(|(to, word)| Some((to, word?))));
    }
    let edits = lay(&notes, line, &words, BTreeSet::new());
    finish(change, line, &edits, &[(own, waiting)])
}

pub(crate) fn clone(
    change: &mut Change<'_>,
    from: LyricVoice,
    to: LyricVoice,
    line: LyricLine,
) -> Result<Written, Refusal> {
    let document = change.document();
    let (source, target) = (from.notes(document)?, to.notes(document)?);
    if from.piece(document)? != to.piece(document)? {
        return Err(Refusal::NotPossible);
    }
    let (mut words, mut ends) = (BTreeMap::new(), BTreeSet::new());
    for (index, entry) in source.entries.iter().enumerate() {
        let Some(own) = syllable(entry, line) else {
            continue;
        };
        let place = target.starts.binary_search(&source.starts[index]);
        let Some(place) = place.ok().filter(|&place| target.is_sung(place)) else {
            continue;
        };
        if own.text.runs.is_empty() {
            ends.insert(place);
        } else {
            words.insert(place, Word::of(own));
        }
    }
    if words.is_empty() {
        return Err(Refusal::NothingToDo);
    }
    let edits = lay(&target, line, &words, ends);
    finish(change, line, &edits, &[])
}

/// How many words of a line of lyrics wait for a note.
#[must_use]
pub fn waiting_words(document: &Document, voice: LyricVoice, line: LyricLine) -> usize {
    tokens(voice.waiting(document, line)).len()
}

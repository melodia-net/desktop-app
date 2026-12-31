//! Keeps what a command replaces, so that it can be undone.

use std::collections::BTreeSet;
use std::ops::Range;

use melodia_model::{
    Adjustments, Anchor, Document, Element, EntryId, Fraction, Handle, Ids, InstrumentId, Layer,
    Layout, Length, Line, LyricStyle, Measure, MeasureId, Mix, Note, NoteId, Offset, Passage,
    Piece, PieceId, PieceInfo, Staff, WaitingLyrics,
};

use crate::find::{self, Slot};
use crate::nodes::{Group, Room};
use crate::{Changed, Refusal};

/// A part of a score as it was. Putting it back gives the part that was there
/// in its place.
#[derive(Debug)]
enum Old {
    Measure {
        piece: usize,
        index: usize,
        measure: Box<Measure>,
    },
    /// Measures that take the place of `count` measures.
    Measures {
        piece: usize,
        at: usize,
        count: usize,
        measures: Vec<Measure>,
    },
    Lines {
        piece: usize,
        lines: Vec<Line>,
    },
    WaitingLyrics {
        piece: usize,
        words: Vec<WaitingLyrics>,
    },
    LyricStyle(LyricStyle),
    /// Whether each piece leaves its chord symbols out of playback.
    SilentChords(Vec<bool>),
    Info {
        piece: usize,
        info: PieceInfo,
    },
    /// The score or a part.
    Layout {
        index: usize,
        layout: Box<Layout>,
    },
    /// The score and all parts.
    Layouts(Vec<Layout>),
    /// The width of a measure that was set in the score or a part.
    Width {
        layout: usize,
        piece: PieceId,
        measure: MeasureId,
        width: Length,
    },
    /// Something that was moved by hand in the score or a part.
    Move {
        layout: usize,
        element: Element,
        handle: Handle,
        offset: Option<Offset>,
    },
    Mix {
        piece: usize,
        instrument: usize,
        mix: Mix,
    },
    Staves {
        piece: usize,
        staves: Vec<Staff>,
    },
}

impl Old {
    fn put_back(self, document: &mut Document) -> Self {
        match self {
            Self::Measure {
                piece,
                index,
                mut measure,
            } => {
                let now = &mut document.pieces[piece].measures[index];
                std::mem::swap(now, &mut *measure);
                Self::Measure {
                    piece,
                    index,
                    measure,
                }
            }
            Self::Measures {
                piece,
                at,
                count,
                measures,
            } => {
                let new_count = measures.len();
                let all = &mut document.pieces[piece].measures;
                let removed = all.splice(at..at + count, measures).collect();
                Self::Measures {
                    piece,
                    at,
                    count: new_count,
                    measures: removed,
                }
            }
            Self::Lines { piece, mut lines } => {
                std::mem::swap(&mut document.pieces[piece].lines, &mut lines);
                Self::Lines { piece, lines }
            }
            Self::WaitingLyrics { piece, mut words } => {
                std::mem::swap(&mut document.pieces[piece].waiting_lyrics, &mut words);
                Self::WaitingLyrics { piece, words }
            }
            Self::Info { piece, mut info } => {
                std::mem::swap(&mut document.pieces[piece].info, &mut info);
                Self::Info { piece, info }
            }
            Self::SilentChords(mut silent) => {
                for (piece, own) in document.pieces.iter_mut().zip(&mut silent) {
                    std::mem::swap(&mut piece.silent_chords, own);
                }
                Self::SilentChords(silent)
            }
            Self::LyricStyle(style) => {
                Self::LyricStyle(std::mem::replace(&mut document.styles.lyrics, style))
            }
            Self::Layout { index, mut layout } => {
                std::mem::swap(&mut document.layouts[index], &mut *layout);
                Self::Layout { index, layout }
            }
            Self::Layouts(mut layouts) => {
                std::mem::swap(&mut document.layouts, &mut layouts);
                Self::Layouts(layouts)
            }
            Self::Width {
                layout,
                piece,
                measure,
                width,
            } => {
                // It is there, or it was taken away.
                let own = document.layouts[layout].pieces.entry(piece).or_default();
                if own.measure_widths.remove(&measure).is_none() {
                    own.measure_widths.insert(measure, width);
                }
                Self::Width {
                    layout,
                    piece,
                    measure,
                    width,
                }
            }
            Self::Move {
                layout,
                element,
                handle,
                offset,
            } => {
                let moves = &mut document.layouts[layout].adjustments;
                let offset = place_by_hand(moves, element, handle, offset);
                Self::Move {
                    layout,
                    element,
                    handle,
                    offset,
                }
            }
            Self::Mix {
                piece,
                instrument,
                mut mix,
            } => {
                let now = &mut document.pieces[piece].instruments[instrument].mix;
                std::mem::swap(now, &mut mix);
                Self::Mix {
                    piece,
                    instrument,
                    mix,
                }
            }
            Self::Staves { piece, mut staves } => {
                std::mem::swap(&mut document.pieces[piece].staves, &mut staves);
                Self::Staves { piece, staves }
            }
        }
    }
}

/// Moves something, or puts it back, and returns how far it was moved.
fn place_by_hand(
    moves: &mut Adjustments,
    element: Element,
    handle: Handle,
    offset: Option<Offset>,
) -> Option<Offset> {
    let old = moves.reset(element, handle);
    if let Some(offset) = offset {
        moves.set(element, handle, offset);
    }
    old
}

/// Everything that one step replaced, in order.
#[derive(Debug)]
pub(crate) struct Log(Vec<Old>);

impl Log {
    /// Goes back, and returns the way forward again.
    pub(crate) fn put_back(self, document: &mut Document) -> Self {
        let steps = self.0.into_iter().rev();
        Self(steps.map(|old| old.put_back(document)).collect())
    }
}

/// A document that is being changed.
pub(crate) struct Change<'a> {
    document: &'a mut Document,
    log: Vec<Old>,
    /// The measures in the log, by piece and index, since measures were last
    /// added or removed.
    kept: BTreeSet<(usize, usize)>,
    /// The piece and measure where to look first for what comes next.
    near: (usize, usize),
}

impl<'a> Change<'a> {
    pub(crate) fn new(document: &'a mut Document) -> Self {
        Self {
            document,
            log: Vec::new(),
            kept: BTreeSet::new(),
            near: (0, 0),
        }
    }

    /// The row that an entry is in, and its index there.
    pub(crate) fn find_entry(&self, id: EntryId) -> Result<(Slot, usize), Refusal> {
        find::entry_from(self.document, self.near, id)
    }

    /// The row and entry that a note is in.
    pub(crate) fn find_note(&self, id: NoteId) -> Result<(Slot, EntryId, &Note), Refusal> {
        find::note_from(self.document, self.near, id)
    }

    /// Looks for what comes next at a row and after it first.
    pub(crate) fn go_on_from(&mut self, slot: Slot) {
        self.near = (slot.piece, slot.measure);
    }

    pub(crate) fn document(&self) -> &Document {
        self.document
    }

    pub(crate) fn ids(&mut self) -> &mut Ids {
        &mut self.document.ids
    }

    /// A measure to change, with a source of identities.
    pub(crate) fn measure(&mut self, piece: usize, index: usize) -> (&mut Measure, &mut Ids) {
        // Once is enough, unless measures were added or removed since.
        let measure = &mut self.document.pieces[piece].measures[index];
        if self.kept.insert((piece, index)) {
            self.log.push(Old::Measure {
                piece,
                index,
                measure: Box::new(measure.clone()),
            });
        }
        (measure, &mut self.document.ids)
    }

    /// Puts measures in the place of others.
    pub(crate) fn replace_measures(
        &mut self,
        piece: usize,
        range: Range<usize>,
        new: Vec<Measure>,
    ) {
        let (at, count) = (range.start, new.len());
        self.kept.clear();
        let all = &mut self.document.pieces[piece].measures;
        let measures = all.splice(range, new).collect();
        self.log.push(Old::Measures {
            piece,
            at,
            count,
            measures,
        });
    }

    /// The lines of a piece, to change.
    pub(crate) fn lines(&mut self, piece: usize) -> &mut Vec<Line> {
        let is_kept = |old: &Old| matches!(old, Old::Lines { piece: p, .. } if *p == piece);
        let lines = &mut self.document.pieces[piece].lines;
        if !self.log.iter().any(is_kept) {
            self.log.push(Old::Lines {
                piece,
                lines: lines.clone(),
            });
        }
        lines
    }

    /// The title of a piece and the like, to change.
    pub(crate) fn info(&mut self, piece: usize) -> &mut PieceInfo {
        let info = &mut self.document.pieces[piece].info;
        self.log.push(Old::Info {
            piece,
            info: info.clone(),
        });
        info
    }

    /// Lets playback leave out the chord symbols, or play them.
    pub(crate) fn silence_chords(&mut self, is_silent: bool) {
        let pieces = self.document.pieces.iter_mut();
        let before = pieces.map(|piece| std::mem::replace(&mut piece.silent_chords, is_silent));
        let before = before.collect();
        self.log.push(Old::SilentChords(before));
    }

    /// How lyrics are numbered and placed, to change.
    pub(crate) fn lyric_style(&mut self) -> &mut LyricStyle {
        let style = &mut self.document.styles.lyrics;
        self.log.push(Old::LyricStyle(*style));
        style
    }

    /// The words of a piece that have no note, to change.
    pub(crate) fn waiting_lyrics(&mut self, piece: usize) -> &mut Vec<WaitingLyrics> {
        let words = &mut self.document.pieces[piece].waiting_lyrics;
        self.log.push(Old::WaitingLyrics {
            piece,
            words: words.clone(),
        });
        words
    }

    /// The score or a part, to change.
    pub(crate) fn layout(&mut self, index: usize) -> &mut Layout {
        // Later entries of the log are put back first, so once is only enough
        // if this was the last.
        let is_kept = |old: &Old| matches!(old, Old::Layout { index: i, .. } if *i == index);
        let layout = &mut self.document.layouts[index];
        if !self.log.last().is_some_and(is_kept) {
            self.log.push(Old::Layout {
                index,
                layout: Box::new(layout.clone()),
            });
        }
        layout
    }

    /// The list of the score and its parts, to change.
    pub(crate) fn layouts(&mut self) -> &mut Vec<Layout> {
        let layouts = &mut self.document.layouts;
        self.log.push(Old::Layouts(layouts.clone()));
        layouts
    }

    /// Moves something in the score or a part, or puts it back.
    pub(crate) fn move_by_hand(
        &mut self,
        layout: usize,
        element: Element,
        handle: Handle,
        to: Option<Offset>,
    ) {
        let moves = &mut self.document.layouts[layout].adjustments;
        let offset = place_by_hand(moves, element, handle, to);
        if offset != to {
            self.log.push(Old::Move {
                layout,
                element,
                handle,
                offset,
            });
        }
    }

    /// Mixes an instrument in another way.
    pub(crate) fn mix(&mut self, id: InstrumentId, new: Mix) -> Result<(), Refusal> {
        let place = |(piece, content): (usize, &Piece)| {
            let instrument = content.instruments.iter().position(|one| one.id == id)?;
            Some((piece, instrument))
        };
        let pieces = self.document.pieces.iter().enumerate();
        let (piece, instrument) = pieces.filter_map(place).next().ok_or(Refusal::Gone)?;
        let now = &mut self.document.pieces[piece].instruments[instrument].mix;
        let mix = std::mem::replace(now, new);
        self.log.push(Old::Mix {
            piece,
            instrument,
            mix,
        });
        Ok(())
    }

    /// The staves of a piece, to change.
    pub(crate) fn staves(&mut self, piece: usize) -> &mut Vec<Staff> {
        let is_kept = |old: &Old| matches!(old, Old::Staves { piece: p, .. } if *p == piece);
        let staves = &mut self.document.pieces[piece].staves;
        if !self.log.iter().any(is_kept) {
            self.log.push(Old::Staves {
                piece,
                staves: staves.clone(),
            });
        }
        staves
    }

    /// Changes a row of entries as a tree. A row that ends up empty in a second
    /// voice goes away.
    pub(crate) fn entries<T>(
        &mut self,
        slot: Slot,
        act: impl FnOnce(&mut Group, Room<'_>, &mut Ids) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let piece = &self.document.pieces[slot.piece];
        let beats = piece.time_at(slot.staff, slot.measure).beats();
        let mut end = piece.measure_length(slot.measure);
        let (start, _) = slot.entries(self.document);
        let (measure, ids) = self.measure(slot.piece, slot.measure);
        let layer = &mut measure.staff_mut(slot.staff).layers[slot.layer];
        if let Some(index) = slot.passage
            && let Some(next) = layer.second.get(index + 1)
        {
            end = end.min(next.at);
        }
        let entries = match slot.passage {
            None => &mut layer.first,
            Some(index) => &mut layer.second[index].entries,
        };
        let mut group = Group::read(std::mem::take(entries));
        let room = Room {
            // Music that is too long already may stay that long.
            length: (end - start).max(group.length()),
            start,
            beats: &beats,
        };
        let result = act(&mut group, room, ids)?;
        *entries = group.write();
        if let Some(index) = slot.passage
            && entries.is_empty()
        {
            layer.second.remove(index);
        }
        Ok(result)
    }

    /// Adds an empty passage to a second voice.
    pub(crate) fn add_passage(&mut self, slot: Slot, at: Fraction) -> Slot {
        let (measure, _) = self.measure(slot.piece, slot.measure);
        let second = &mut measure.staff_mut(slot.staff).layers[slot.layer].second;
        let index = second.partition_point(|passage| passage.at <= at);
        let entries = Vec::new();
        second.insert(index, Passage { at, entries });
        Slot {
            passage: Some(index),
            ..slot
        }
    }

    /// Goes back to how it was.
    pub(crate) fn cancel(self) {
        Log(self.log).put_back(self.document);
    }

    /// Takes away lines that lost their hold, and says what changed. Nothing if
    /// the score is as it was.
    pub(crate) fn finish(mut self) -> Option<(Log, Changed)> {
        self.remove_loose_lines();
        self.forget_widths();
        let is_layout = |old: &&Old| {
            matches!(
                old,
                Old::Layout { .. } | Old::Layouts(_) | Old::Width { .. } | Old::Move { .. }
            )
        };
        // With more than one, each only makes sense after the others.
        let is_only_one = self.log.iter().filter(is_layout).count() == 1;
        // Once measures came or went, one may be in the log twice, and only all
        // steps together lead back.
        let has_moved = |old: &Old| matches!(old, Old::Measures { .. });
        let has_moved = self.log.iter().any(has_moved);
        self.log.retain(|old| match old {
            Old::Measure { .. } if has_moved => true,
            Old::Measure {
                piece,
                index,
                measure,
            } => {
                let now = self.document.pieces[*piece].measures.get(*index);
                now != Some(measure)
            }
            Old::Measures { .. } | Old::Width { .. } | Old::Move { .. } => true,
            Old::Layout { .. } | Old::Layouts(_) if !is_only_one => true,
            Old::Layout { index, layout } => self.document.layouts.get(*index) != Some(layout),
            Old::Layouts(layouts) => self.document.layouts != *layouts,
            Old::Lines { piece, lines } => self.document.pieces[*piece].lines != *lines,
            Old::Info { piece, info } => self.document.pieces[*piece].info != *info,
            Old::SilentChords(silent) => {
                let mut pieces = self.document.pieces.iter().zip(silent);
                pieces.any(|(piece, own)| piece.silent_chords != *own)
            }
            Old::LyricStyle(style) => self.document.styles.lyrics != *style,
            Old::WaitingLyrics { piece, words } => {
                self.document.pieces[*piece].waiting_lyrics != *words
            }
            Old::Mix {
                piece,
                instrument,
                mix,
            } => self.document.pieces[*piece].instruments[*instrument].mix != *mix,
            Old::Staves { piece, staves } => self.document.pieces[*piece].staves != *staves,
        });
        if self.log.is_empty() {
            return None;
        }
        let changed = self.changed();
        Some((Log(self.log), changed))
    }

    /// A width that was set for a measure no longer fits when its notes are
    /// others. It then follows the music again, as in Finale.
    fn forget_widths(&mut self) {
        let mut widths = Vec::new();
        for old in &self.log {
            let Old::Measure { piece, measure, .. } = old else {
                continue;
            };
            let piece = &self.document.pieces[*piece];
            let layouts = self.document.layouts.iter().enumerate();
            let set = layouts.filter_map(|(layout, own)| {
                let own = own.pieces.get(&piece.id)?;
                let width = *own.measure_widths.get(&measure.id)?;
                Some(Old::Width {
                    layout,
                    piece: piece.id,
                    measure: measure.id,
                    width,
                })
            });
            let set: Vec<Old> = set.collect();
            // Most measures have none.
            if set.is_empty() {
                continue;
            }
            let now = piece.measures.iter().find(|now| now.id == measure.id);
            if now.is_none_or(|now| rhythm(now) != rhythm(measure)) {
                widths.extend(set);
            }
        }
        for old in widths {
            // Putting it back is taking it away.
            let old = old.put_back(self.document);
            self.log.push(old);
        }
    }

    /// Slurs go with the notes that they start or end on, and other lines with
    /// their measures.
    fn remove_loose_lines(&mut self) {
        let mut touched = BTreeSet::new();
        for old in &self.log {
            touched.extend(match old {
                Old::Measure { piece, .. } | Old::Measures { piece, .. } => Some(*piece),
                _ => None,
            });
        }
        for piece in touched {
            let now = &self.document.pieces[piece];
            let mut held = BTreeSet::new();
            for old in &self.log {
                let measures = match old {
                    Old::Measure { measure, .. } => std::slice::from_ref(&**measure),
                    Old::Measures { measures, .. } => measures.as_slice(),
                    _ => continue,
                };
                held.extend(measures.iter().flat_map(entry_ids));
            }
            let has_moved = self
                .log
                .iter()
                .any(|old| matches!(old, Old::Measures { .. }));
            // Looking for an anchor takes time, so only look for those that were
            // in the measures that changed.
            let is_gone = |anchor: &Anchor| {
                let is_in_doubt = match anchor {
                    Anchor::Entry(id) => held.contains(id),
                    Anchor::Position(_) => has_moved,
                };
                is_in_doubt && find::anchor(now, anchor).is_none()
            };
            let is_loose = |line: &&Line| is_gone(&line.start) || is_gone(&line.end);
            let loose: BTreeSet<_> = now
                .lines
                .iter()
                .filter(is_loose)
                .map(|line| line.id)
                .collect();
            if !loose.is_empty() {
                self.lines(piece).retain(|line| !loose.contains(&line.id));
            }
        }
    }

    fn changed(&self) -> Changed {
        let mut changed = BTreeSet::new();
        for old in &self.log {
            match old {
                Old::Measure {
                    piece,
                    index,
                    measure,
                } => {
                    let now = self.document.pieces[*piece].measures.get(*index);
                    // Signatures hold on in the measures that follow.
                    if now.is_none_or(|now| signatures(now) != signatures(measure)) {
                        return Changed::Everything;
                    }
                    changed.insert(measure.id);
                }
                // They are on no page.
                Old::WaitingLyrics { .. } => {}
                Old::Width { measure, .. } => {
                    changed.insert(*measure);
                }
                Old::Measures { .. }
                | Old::Layout { .. }
                | Old::Layouts(_)
                | Old::Staves { .. }
                | Old::LyricStyle(_)
                // The music is prepared again.
                | Old::SilentChords(_)
                | Old::Info { .. }
                | Old::Move { .. } => {
                    return Changed::Everything;
                }
                Old::Mix { .. } => {}
                Old::Lines { piece, lines } => {
                    let now = &self.document.pieces[*piece];
                    let lost = lines.iter().filter(|line| !now.lines.contains(line));
                    let new = now.lines.iter().filter(|line| !lines.contains(line));
                    for line in lost.chain(new) {
                        let place = |anchor| self.measure_of(*piece, anchor);
                        let Some((from, to)) = place(&line.start).zip(place(&line.end)) else {
                            return Changed::Everything;
                        };
                        let covered = &now.measures[from.min(to)..=from.max(to)];
                        changed.extend(covered.iter().map(|measure| measure.id));
                    }
                }
            }
        }
        Changed::Measures(changed)
    }

    /// The measure that a line holds on to, or held on to before.
    fn measure_of(&self, piece: usize, anchor: &Anchor) -> Option<usize> {
        let now = find::anchor(&self.document.pieces[piece], anchor);
        now.map(|(_, (index, _))| index).or_else(|| {
            let Anchor::Entry(id) = anchor else {
                return None;
            };
            self.log.iter().find_map(|old| match old {
                Old::Measure { index, measure, .. } => entry_ids(measure)
                    .any(|entry| entry == *id)
                    .then_some(*index),
                _ => None,
            })
        })
    }
}

fn entry_ids(measure: &Measure) -> impl Iterator<Item = EntryId> {
    let layers = measure.music.values().flat_map(|music| &music.layers);
    let entries = layers.flat_map(|layer| layer.passages().flat_map(|(_, entries)| entries));
    entries.map(|entry| entry.id)
}

/// What decides how much room the notes of a measure take.
fn rhythm(measure: &Measure) -> impl PartialEq {
    let passages = measure.music.iter().flat_map(|(staff, music)| {
        let layers = music.layers.iter().flat_map(Layer::passages);
        layers.map(move |(at, entries)| (*staff, at, entries))
    });
    let rows = passages.map(|(staff, at, entries)| {
        let entries = entries.iter().map(|entry| {
            let notes = entry.notes.iter();
            let notes: Vec<_> = notes.map(|note| (note.pitch, note.accidental)).collect();
            let (grace, tuplets) = (entry.grace, entry.tuplets.clone());
            (entry.duration, entry.size, grace, tuplets, notes)
        });
        (staff, at, entries.collect::<Vec<_>>())
    });
    rows.collect::<Vec<_>>()
}

/// What a measure says that also holds in later ones.
fn signatures(measure: &Measure) -> impl PartialEq {
    let staves: Vec<_> = measure
        .music
        .iter()
        .filter(|(_, music)| music.time.is_some() || music.key.is_some() || !music.clefs.is_empty())
        .map(|(staff, music)| (*staff, music.time.clone(), music.key, music.clefs.clone()))
        .collect();
    let numbered = measure.unnumbered;
    (
        measure.time.clone(),
        measure.key,
        measure.length,
        numbered,
        staves,
    )
}

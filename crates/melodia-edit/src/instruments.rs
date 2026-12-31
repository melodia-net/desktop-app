//! Adds instruments, takes them out, moves them and changes how they are
//! written.

use std::collections::BTreeSet;

use melodia_model::{
    Anchor, Clef, Entry, EntryId, Family, GroupSymbol, InstrumentId, Interval, LayoutId, Line,
    Measure, NewInstrument, Piece, PieceId, Scope, Sound, StaffAttributes, StaffGroup, StaffId,
    Text,
};

use crate::change::Change;
use crate::command::Refusal;
use crate::enter::Written;

/// More would make a page that nobody can read.
const MOST_LINES: u8 = 20;
const SIZES: std::ops::RangeInclusive<u16> = 10..=400;

/// A change to an instrument as a whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstrumentEdit {
    /// The name before the first system.
    Name(Text),
    /// The name before later systems.
    ShortName(Text),
    /// From the sounding to the written pitch. The music sounds as before, and
    /// is written elsewhere.
    Transposition(Interval),
    /// What it sounds like.
    Sound(Sound),
    /// Makes it another instrument, which plays the same music. Its staves stay
    /// if the other one has another number of them.
    Become(NewInstrument),
}

/// A change to one staff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StaffEdit {
    /// The clef at the start.
    Clef(Clef),
    /// How it looks and what it shows.
    Attributes(StaffAttributes),
}

pub(crate) fn add(
    change: &mut Change<'_>,
    piece: PieceId,
    at: usize,
    new: &NewInstrument,
    beside: Option<InstrumentId>,
) -> Result<Written, Refusal> {
    let index = piece_index(change, piece)?;
    if new.clefs.is_empty() || new.lines > MOST_LINES {
        return Err(Refusal::NotPossible);
    }
    let (piece, ids) = change.scoring(index);
    let id = piece.insert_instrument(ids, at, new);
    if let Some(beside) = beside
        && new.family.has_bracket()
    {
        let staves = |id| {
            let found = piece.instruments.iter().find(|own| own.id == id);
            found.map(|own| own.staves.clone())
        };
        let (Some(own), Some(other)) = (staves(id), staves(beside)) else {
            return Err(Refusal::Gone);
        };
        if let Some(bracket) = share_bracket(piece, &own, &other, new.family) {
            let (first, last) = bracket;
            let mut group = StaffGroup::new(ids.next(), first, last, GroupSymbol::Bracket);
            group.joined_barlines = new.family.joins_barlines();
            piece.groups.insert(0, group);
        }
    }
    let staves = piece.instruments.iter().find(|own| own.id == id);
    let staves = staves.map(|own| own.staves.clone()).unwrap_or_default();
    place_in_score(change, index, &staves, true);
    Ok((None, None))
}

/// Makes the bracket of an instrument cover another one, or says where a new
/// one goes.
fn share_bracket(
    piece: &mut Piece,
    own: &[StaffId],
    other: &[StaffId],
    family: Family,
) -> Option<(StaffId, StaffId)> {
    let staves: Vec<StaffId> = piece.staves.iter().map(|staff| staff.id).collect();
    let span = |ids: &[StaffId]| {
        let place = |id: &StaffId| staves.iter().position(|staff| staff == id);
        Some((place(ids.first()?)?, place(ids.last()?)?))
    };
    let (own, other) = (span(own)?, span(other)?);
    let both = (own.0.min(other.0), own.1.max(other.1));
    let bracket = piece.groups.iter_mut().find_map(|group| {
        let covered = span(&[group.first, group.last])?;
        let holds = covered.0 <= other.0 && other.1 <= covered.1;
        (group.symbol == GroupSymbol::Bracket && holds).then_some((group, covered))
    });
    if let Some((group, covered)) = bracket {
        group.first = staves[covered.0.min(own.0)];
        group.last = staves[covered.1.max(own.1)];
        return None;
    }
    family
        .has_bracket()
        .then(|| (staves[both.0], staves[both.1]))
}

pub(crate) fn remove(
    change: &mut Change<'_>,
    instruments: &[InstrumentId],
) -> Result<Written, Refusal> {
    for &id in instruments {
        let (piece, place) = find(change, id)?;
        if change.document().pieces[piece].instruments.len() == 1 {
            return Err(Refusal::NotPossible);
        }
        let staves = change.document().pieces[piece].instruments[place]
            .staves
            .clone();
        remove_music(change, piece, &staves);
        let id = change.document().pieces[piece].id;
        remove_from_layouts(change, id, &staves);
        let (piece, _) = change.scoring(piece);
        let order: Vec<StaffId> = piece.staves.iter().map(|staff| staff.id).collect();
        piece.instruments.remove(place);
        piece.staves.retain(|staff| !staves.contains(&staff.id));
        piece.groups.retain_mut(|group| {
            let members = members(&order, group);
            let left: Vec<StaffId> = members
                .iter()
                .filter(|id| !staves.contains(id))
                .copied()
                .collect();
            let (Some(&first), Some(&last)) = (left.first(), left.last()) else {
                return false;
            };
            (group.first, group.last) = (first, last);
            left.len() > 1 || members.len() == 1 || stands_alone(group)
        });
    }
    Ok((None, None))
}

/// Takes everything on some staves out of the measures of a piece.
fn remove_music(change: &mut Change<'_>, piece: usize, staves: &[StaffId]) {
    let is_gone = |staff: &StaffId| staves.contains(staff);
    let is_for_gone = |scope: &Scope| matches!(scope, Scope::Staff(staff) if is_gone(staff));
    let points_there = |entry: &Entry| {
        let mut notes = entry.notes.iter();
        notes.any(|note| note.cross_staff.as_ref().is_some_and(is_gone))
    };
    let mut entries: BTreeSet<EntryId> = BTreeSet::new();
    for index in 0..change.document().pieces[piece].measures.len() {
        let measure = &change.document().pieces[piece].measures[index];
        for music in staves.iter().filter_map(|staff| measure.music.get(staff)) {
            entries.extend(all_entries(music).map(|entry| entry.id));
        }
        let is_touched = measure.music.keys().any(is_gone)
            || measure
                .expressions
                .iter()
                .any(|one| is_for_gone(&one.scope))
            || measure.texts.iter().any(|one| is_for_gone(&one.scope))
            || measure.chords.iter().any(|chord| is_gone(&chord.staff))
            || measure
                .music
                .values()
                .flat_map(all_entries)
                .any(points_there);
        if !is_touched {
            continue;
        }
        let (measure, _) = change.measure(piece, index);
        let Measure {
            music,
            expressions,
            texts,
            chords,
            ..
        } = measure;
        music.retain(|staff, _| !is_gone(staff));
        expressions.retain(|one| !is_for_gone(&one.scope));
        texts.retain(|one| !is_for_gone(&one.scope));
        chords.retain(|chord| !is_gone(&chord.staff));
        for layer in music.values_mut().flat_map(|music| &mut music.layers) {
            let second = layer.second.iter_mut().flat_map(|one| &mut one.entries);
            let entries = layer.first.iter_mut().chain(second);
            for note in entries.flat_map(|entry| &mut entry.notes) {
                note.cross_staff.take_if(|staff| is_gone(staff));
            }
        }
    }
    let is_loose = |anchor: &Anchor| match anchor {
        Anchor::Entry(id) => entries.contains(id),
        Anchor::Position(position) => is_gone(&position.staff),
    };
    let is_loose = |line: &Line| is_loose(&line.start) || is_loose(&line.end);
    if change.document().pieces[piece].lines.iter().any(is_loose) {
        change.lines(piece).retain(|line| !is_loose(line));
    }
    let waiting = &change.document().pieces[piece].waiting_lyrics;
    if waiting.iter().any(|words| is_gone(&words.staff)) {
        let waiting = change.waiting_lyrics(piece);
        waiting.retain(|words| !is_gone(&words.staff));
    }
}

fn all_entries(music: &melodia_model::StaffMeasure) -> impl Iterator<Item = &Entry> {
    let layers = music.layers.iter();
    layers.flat_map(|layer| layer.passages().flat_map(|(_, entries)| entries))
}

pub(crate) fn move_to(
    change: &mut Change<'_>,
    instrument: InstrumentId,
    to: usize,
) -> Result<Written, Refusal> {
    let (piece, from) = find(change, instrument)?;
    let count = change.document().pieces[piece].instruments.len();
    if to >= count {
        return Err(Refusal::NotPossible);
    }
    if to == from {
        return Err(Refusal::NothingToDo);
    }
    let index = piece;
    let (piece, _) = change.scoring(index);
    let before: Vec<StaffId> = piece.staves.iter().map(|staff| staff.id).collect();
    let moved = piece.instruments.remove(from);
    let own = moved.staves.clone();
    piece.instruments.insert(to, moved);

    let mut staves = std::mem::take(&mut piece.staves);
    let order = piece.instruments.iter().flat_map(|one| &one.staves);
    for id in order {
        if let Some(index) = staves.iter().position(|staff| staff.id == *id) {
            piece.staves.push(staves.remove(index));
        }
    }
    // Staves that belong to no instrument come last.
    piece.staves.append(&mut staves);

    let after: Vec<StaffId> = piece.staves.iter().map(|staff| staff.id).collect();
    piece.groups.retain_mut(|group| {
        let had_several = group.first != group.last;
        regroup(group, &before, &after, &own);
        !had_several || group.first != group.last || stands_alone(group)
    });
    place_in_score(change, index, &own, false);
    Ok((None, None))
}

/// Puts staves in their place in the list of those that the score shows, if it
/// has one. New staves are shown, others only move.
fn place_in_score(change: &mut Change<'_>, piece: usize, staves: &[StaffId], are_new: bool) {
    let document = change.document();
    let piece = &document.pieces[piece];
    let id = piece.id;
    let order: Vec<StaffId> = piece.staves.iter().map(|staff| staff.id).collect();
    let own = document.score().and_then(|score| score.pieces.get(&id));
    let Some(mut shown) = own.and_then(|own| own.staves.clone()) else {
        return;
    };
    let placed: Vec<StaffId> = order
        .iter()
        .filter(|id| staves.contains(id) && (are_new || shown.contains(id)))
        .copied()
        .collect();
    shown.retain(|id| !placed.contains(id));
    for staff in placed {
        let above = order.iter().take_while(|id| **id != staff);
        let above: Vec<&StaffId> = above.collect();
        let at = shown.iter().rposition(|id| above.contains(&id));
        shown.insert(at.map_or(0, |at| at + 1), staff);
    }
    if let Some(own) = change.layout(0).pieces.get_mut(&id) {
        own.staves = Some(shown);
    }
}

/// Takes staves off the pages of the score and its parts. A part that shows
/// nothing any more goes away.
fn remove_from_layouts(change: &mut Change<'_>, piece: PieceId, staves: &[StaffId]) {
    let mut empty: Vec<LayoutId> = Vec::new();
    for index in 0..change.document().layouts.len() {
        let Some(own) = change.document().layouts[index].pieces.get(&piece) else {
            continue;
        };
        let listed = own.staves.iter().flatten();
        let set = own.systems.values().flat_map(|system| system.staves.keys());
        if !listed.chain(set).any(|id| staves.contains(id)) {
            continue;
        }
        let layout = change.layout(index);
        if let Some(own) = layout.pieces.get_mut(&piece) {
            for system in own.systems.values_mut() {
                system.staves.retain(|id, _| !staves.contains(id));
            }
            if let Some(shown) = &mut own.staves {
                shown.retain(|id| !staves.contains(id));
                if shown.is_empty() {
                    own.staves = None;
                    // The score then shows the staves that are left.
                    own.excluded = index > 0;
                }
            }
        }
        let layout = &change.document().layouts[index];
        let is_out = |piece: &Piece| layout.pieces.get(&piece.id).is_some_and(|own| own.excluded);
        if index > 0 && change.document().pieces.iter().all(is_out) {
            empty.push(layout.id);
        }
    }
    if !empty.is_empty() {
        change
            .layouts()
            .retain(|layout| !empty.contains(&layout.id));
    }
}

/// Whether a group still says something when only one of its staves is left. A
/// bracket alone does not.
fn stands_alone(group: &StaffGroup) -> bool {
    group.name != Text::default()
}

/// Keeps a group together when some staves move. They join a group that they
/// come into the middle of, stay in their own as long as they are next to it,
/// and otherwise leave it.
fn regroup(group: &mut StaffGroup, before: &[StaffId], after: &[StaffId], moved: &[StaffId]) {
    let old = members(before, group);
    let mut others = old.iter().filter(|id| !moved.contains(id));
    let Some(&first) = others.next() else {
        // The whole group moves.
        return;
    };
    let last = *others.next_back().unwrap_or(&first);
    let place = |id: &StaffId| after.iter().position(|other| other == id);
    let was_in = |id: &StaffId| old.contains(id) && moved.contains(id);
    let (Some(mut from), Some(mut to)) = (place(&first), place(&last)) else {
        return;
    };
    while from > 0 && was_in(&after[from - 1]) {
        from -= 1;
    }
    while to + 1 < after.len() && was_in(&after[to + 1]) {
        to += 1;
    }
    (group.first, group.last) = (after[from], after[to]);
}

/// The staves of a group.
fn members(order: &[StaffId], group: &StaffGroup) -> Vec<StaffId> {
    let place = |id| order.iter().position(|staff| *staff == id);
    match (place(group.first), place(group.last)) {
        (Some(first), Some(last)) if first <= last => order[first..=last].to_vec(),
        _ => Vec::new(),
    }
}

pub(crate) fn edit(
    change: &mut Change<'_>,
    instrument: InstrumentId,
    edit: &InstrumentEdit,
) -> Result<Written, Refusal> {
    let (piece, place) = find(change, instrument)?;
    let (piece, _) = change.scoring(piece);
    let own = &mut piece.instruments[place];
    match edit {
        InstrumentEdit::Name(name) => own.name = name.clone(),
        InstrumentEdit::ShortName(name) => own.short_name = name.clone(),
        InstrumentEdit::Transposition(interval) => own.transposition = *interval,
        InstrumentEdit::Sound(sound) => own.sound = *sound,
        InstrumentEdit::Become(new) => {
            own.name = Text::plain(&new.name);
            own.short_name = Text::plain(&new.short_name);
            own.transposition = new.transposition;
            own.sound = new.sound;
            if own.staves.len() == new.clefs.len() {
                let clefs = own.staves.iter().zip(&new.clefs);
                for (id, &clef) in clefs {
                    let mut staves = piece.staves.iter_mut();
                    if let Some(staff) = staves.find(|staff| staff.id == *id) {
                        staff.clef = clef;
                        staff.attributes.lines = new.lines;
                        staff.attributes.transposition = None;
                    }
                }
            }
        }
    }
    Ok((None, None))
}

pub(crate) fn edit_staff(
    change: &mut Change<'_>,
    staff: StaffId,
    edit: &StaffEdit,
) -> Result<Written, Refusal> {
    let mut pieces = change.document().pieces.iter();
    let found = pieces.position(|piece| piece.staff(staff).is_some());
    let (piece, _) = change.scoring(found.ok_or(Refusal::Gone)?);
    let mut staves = piece.staves.iter_mut();
    let own = staves.find(|own| own.id == staff).ok_or(Refusal::Gone)?;
    match edit {
        StaffEdit::Clef(clef) => own.clef = *clef,
        StaffEdit::Attributes(attributes) => {
            if attributes.lines > MOST_LINES || !SIZES.contains(&attributes.size) {
                return Err(Refusal::NotPossible);
            }
            own.attributes = attributes.clone();
        }
    }
    Ok((None, None))
}

fn piece_index(change: &Change<'_>, id: PieceId) -> Result<usize, Refusal> {
    let mut pieces = change.document().pieces.iter();
    pieces.position(|piece| piece.id == id).ok_or(Refusal::Gone)
}

/// The piece that an instrument is in, and its place there.
fn find(change: &Change<'_>, id: InstrumentId) -> Result<(usize, usize), Refusal> {
    let mut pieces = change.document().pieces.iter().enumerate();
    pieces
        .find_map(|(index, piece)| {
            let mut instruments = piece.instruments.iter();
            Some((index, instruments.position(|one| one.id == id)?))
        })
        .ok_or(Refusal::Gone)
}

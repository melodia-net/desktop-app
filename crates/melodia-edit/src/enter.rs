//! Writes entries and takes them out.

use std::collections::BTreeSet;

use melodia_model::{Beam, Document, Entry, EntryId, Fraction, Ids, Note, NoteId, Tuplet};

use crate::change::Change;
use crate::command::{Command, NewEntry, Refusal};
use crate::find::{self, Slot};
use crate::nodes::{Group, Node, Room};
use crate::{Place, clip, instruments, lines, marks, measures, modify, pages, signatures};

/// The entry and the note that a command was about.
pub(crate) type Written = (Option<EntryId>, Option<NoteId>);

impl Command {
    pub(crate) fn apply(&self, change: &mut Change<'_>) -> Result<Written, Refusal> {
        match self {
            Self::Enter { place, entry } => {
                let node = Node::Entry(Box::new(entry.make(change.ids())?));
                put(change, *place, node)
            }
            Self::Insert { place, entry } => {
                let entry = entry.make(change.ids())?;
                insert(change, *place, entry)
            }
            Self::EnterTuplet {
                place,
                tuplet,
                entry,
            } => {
                let entry = entry.make(change.ids())?;
                let node = in_tuplet(entry, *tuplet, change.ids())?;
                put(change, *place, node)
            }
            Self::StartTuplet { entry, tuplet } => start_tuplet(change, *entry, *tuplet),
            Self::Delete(entries) => delete(change, entries),
            Self::DeleteNotes(notes) => delete_notes(change, notes),
            Self::AddNotes { entry, pitches } => modify::add_notes(change, *entry, pitches),
            Self::EditEntries { entries, edit } => modify::entries(change, entries, *edit),
            Self::EditNotes { notes, edit } => modify::notes(change, notes, *edit),
            Self::FillWithRests(places) => fill_with_rests(change, places),
            Self::AddMeasures { piece_of, count } => measures::add(change, *piece_of, *count),
            Self::InsertMeasures { before, count } => measures::insert(change, *before, *count),
            Self::Clear(region) => clip::clear(change, region),
            Self::Paste { clip, at } => clip.paste(change, *at),
            Self::InsertClip { clip, at } => clip.insert(change, *at),
            Self::SetClef {
                staves,
                from,
                extent,
                clef,
            } => signatures::set_clef(change, staves, *from, *extent, *clef),
            Self::SetKey {
                from,
                extent,
                key,
                notes,
            } => signatures::set_key(change, *from, *extent, *key, *notes),
            Self::SetTime {
                from,
                extent,
                time,
                rebar,
            } => signatures::set_time(change, *from, *extent, time, *rebar),
            Self::Articulate {
                entries,
                marks: kinds,
                placement,
            } => marks::articulate(change, entries, kinds, *placement),
            Self::Express { places, expression } => marks::express(change, places, expression),
            Self::Draw(new) => lines::draw(change, new),
            Self::EditMarks { marks: ids, edit } => marks::edit(change, ids, edit),
            Self::DeleteMarks(ids) => marks::delete(change, ids),
            Self::DeleteMeasures(which) => measures::delete(change, which),
            Self::AddInstrument {
                piece,
                at,
                instrument,
                beside,
            } => instruments::add(change, *piece, *at, instrument, *beside),
            Self::RemoveInstruments(which) => instruments::remove(change, which),
            Self::MoveInstrument { instrument, to } => {
                instruments::move_to(change, *instrument, *to)
            }
            Self::EditInstrument { instrument, edit } => {
                instruments::edit(change, *instrument, edit)
            }
            Self::EditStaff { staff, edit } => instruments::edit_staff(change, *staff, edit),
            Self::SetPages(all) => pages::set_pages(change, all),
            Self::Words(edit) => edit.apply(change),
            Self::EditLayout { layout, edit } => pages::edit(change, *layout, edit),
            Self::SetParts(parts) => pages::set_parts(change, parts),
            Self::Mix { instrument, mix } => change.mix(*instrument, *mix).map(|()| (None, None)),
        }
    }
}

impl NewEntry {
    fn make(&self, ids: &mut Ids) -> Result<Entry, Refusal> {
        let id = ids.next();
        let mut notes: Vec<Note> = Vec::with_capacity(self.pitches.len());
        for &pitch in &self.pitches {
            modify::check(pitch)?;
            if notes.iter().all(|note| note.pitch != pitch) {
                let mut note = Note::new(ids.next(), pitch);
                note.tie = self.tie.then(Default::default);
                notes.push(note);
            }
        }
        let mut entry = Entry::chord(id, self.duration, notes);
        entry.grace = self.grace;
        Ok(entry)
    }
}

/// The row of entries that a place is in, and the time since it starts. A new
/// passage of a second voice starts where there is none.
fn slot(change: &mut Change<'_>, place: Place) -> Result<(Slot, Fraction), Refusal> {
    let document = change.document();
    let (piece, measure) = find::measure(document, place.measure)?;
    let content = &document.pieces[piece];
    if content.staff(place.staff).is_none() || place.layer >= melodia_model::LAYERS {
        return Err(Refusal::Gone);
    }
    let slot = Slot {
        piece,
        measure,
        staff: place.staff,
        layer: place.layer,
        passage: None,
    };
    if !place.second {
        return Ok((slot, place.at));
    }
    if let Some(slot) = passage_at(document, slot, place.at) {
        let (start, _) = slot.entries(document);
        return Ok((slot, place.at - start));
    }
    if place.at >= content.measure_length(measure) {
        return Err(Refusal::TooLong);
    }
    Ok((change.add_passage(slot, place.at), Fraction::ZERO))
}

/// The passage of the second voice that has a moment in it, or ends there.
fn passage_at(document: &Document, slot: Slot, at: Fraction) -> Option<Slot> {
    let measure = &document.pieces[slot.piece].measures[slot.measure];
    let passages = &measure.music.get(&slot.staff)?.layers[slot.layer].second;
    let index = passages.iter().rposition(|passage| passage.at <= at)?;
    let length = Group::read(passages[index].entries.clone()).length();
    (at <= passages[index].at + length).then_some(Slot {
        passage: Some(index),
        ..slot
    })
}

fn put(change: &mut Change<'_>, place: Place, node: Node) -> Result<Written, Refusal> {
    let id = put_node(change, place, node)?;
    written(change, id)
}

/// Puts an entry or a tuplet over what is there, and returns its first entry.
pub(crate) fn put_node(
    change: &mut Change<'_>,
    place: Place,
    node: Node,
) -> Result<EntryId, Refusal> {
    if let Node::Entry(entry) = &node
        && entry.grace.is_some()
    {
        return insert_entry(change, place, (**entry).clone());
    }
    let (slot, at) = slot(change, place)?;
    change.entries(slot, |group, room, ids| {
        group.at_moment(at, room, ids, |group, at, room, ids| {
            group.put(node, at, room, ids)
        })
    })
}

fn insert(change: &mut Change<'_>, place: Place, entry: Entry) -> Result<Written, Refusal> {
    let id = insert_entry(change, place, entry)?;
    written(change, id)
}

fn insert_entry(change: &mut Change<'_>, place: Place, entry: Entry) -> Result<EntryId, Refusal> {
    let id = entry.id;
    let (slot, at) = slot(change, place)?;
    change.entries(slot, |group, room, ids| {
        group.at_moment(at, room, ids, |group, at, room, ids| {
            if at > room.length {
                return Err(Refusal::TooLong);
            }
            group.insert(Node::Entry(Box::new(entry)), at, room, ids)
        })
    })?;
    Ok(id)
}

/// An entry with its last note.
pub(crate) fn written(change: &Change<'_>, id: EntryId) -> Result<Written, Refusal> {
    let document = change.document();
    let (slot, index) = find::entry(document, id)?;
    let note = slot.entries(document).1[index].notes.last();
    Ok((Some(id), note.map(|note| note.id)))
}

/// A tuplet that starts with an entry. Rests fill it.
fn in_tuplet(entry: Entry, tuplet: Tuplet, ids: &mut Ids) -> Result<Node, Refusal> {
    let longest = Fraction::from(64);
    let is_usable = tuplet.count > 0
        && tuplet.normal_count > 0
        && tuplet.written_length() <= longest
        && tuplet.real_length() <= longest;
    if !is_usable || entry.grace.is_some() {
        return Err(Refusal::NotPossible);
    }
    let room = Room::of(&tuplet);
    let mut group = Group {
        nodes: vec![Node::Entry(Box::new(entry))],
    };
    if group.length() > room.length {
        return Err(Refusal::TooLong);
    }
    group.fill(room, ids)?;
    Ok(Node::Tuplet(tuplet, group))
}

fn start_tuplet(change: &mut Change<'_>, id: EntryId, tuplet: Tuplet) -> Result<Written, Refusal> {
    let (slot, _) = find::entry(change.document(), id)?;
    change.entries(slot, |group, room, ids| {
        group.at_entry(id, room, ids, |group, index, room, ids| {
            let Node::Entry(entry) = group.nodes.remove(index) else {
                return Err(Refusal::NotPossible);
            };
            let node = in_tuplet(*entry, tuplet, ids)?;
            group.nodes.insert(index, node);
            group.settle(room, ids)
        })
    })?;
    written(change, id)
}

fn delete(change: &mut Change<'_>, entries: &[EntryId]) -> Result<Written, Refusal> {
    for &id in entries {
        // A tuplet that lost its last note took its rests along.
        let Ok((slot, index)) = find::entry(change.document(), id) else {
            continue;
        };
        // What was beamed to it is beamed by the time signature again.
        let after = find::next_entry(change.document(), slot, index);
        let after = after.filter(|(_, next)| next.beam != Beam::Auto);
        let after = after.map(|(slot, next)| (slot, next.id));
        change.entries(slot, |group, _, ids| group.delete(id, ids))?;
        if let Some((_, next)) = after {
            modify::entry(change, next, |entry| entry.beam = Beam::Auto)?;
        }
    }
    Ok((None, None))
}

fn delete_notes(change: &mut Change<'_>, notes: &[NoteId]) -> Result<Written, Refusal> {
    let mut chosen = BTreeSet::new();
    let mut last = None;
    for &id in notes {
        let (_, entry, _) = find::note(change.document(), id)?;
        chosen.insert(entry);
        last = Some(entry);
    }
    let mut empty = Vec::new();
    for entry in chosen {
        let is_empty = modify::entry(change, entry, |entry| {
            entry.notes.retain(|note| !notes.contains(&note.id));
            entry.is_rest()
        })?;
        if is_empty {
            empty.push(entry);
        }
    }
    delete(change, &empty)?;
    let left = last.filter(|entry| !empty.contains(entry));
    left.map_or(Ok((None, None)), |entry| written(change, entry))
}

pub(crate) fn fill_with_rests(
    change: &mut Change<'_>,
    places: &[Place],
) -> Result<Written, Refusal> {
    for place in places {
        let document = change.document();
        let (piece, measure) = find::measure(document, place.measure)?;
        let slot = Slot {
            piece,
            measure,
            staff: place.staff,
            layer: place.layer,
            passage: None,
        };
        // A second voice is only written where it is needed.
        if place.second || place.layer >= melodia_model::LAYERS {
            continue;
        }
        if slot.entries(document).1.is_empty() {
            continue;
        }
        change.entries(slot, |group, room, ids| {
            // Odd remains of an imported tuplet can't be filled. They stay.
            let _ = group.fill(room, ids);
            Ok(())
        })?;
    }
    Ok((None, None))
}

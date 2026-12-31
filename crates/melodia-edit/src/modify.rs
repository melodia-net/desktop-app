//! Changes entries and notes that are already there.

use std::collections::BTreeSet;

use melodia_model::{
    Alteration, ArticulationKind, Entry, EntryId, KeySignature, Note, NoteId, Pitch, Step,
};

use crate::change::Change;
use crate::command::{EntryEdit, NoteEdit, Refusal};
use crate::enter::{Written, written};
use crate::find::Octave;
use crate::nodes::Node;
use crate::{find, place, transpose};

/// Changes what an entry says, but not how long it is.
pub(crate) fn entry<T>(
    change: &mut Change<'_>,
    id: EntryId,
    act: impl FnOnce(&mut Entry) -> T,
) -> Result<T, Refusal> {
    let (slot, index) = change.find_entry(id)?;
    let (measure, _) = change.measure(slot.piece, slot.measure);
    let layer = &mut measure.staff_mut(slot.staff).layers[slot.layer];
    Ok(act(match slot.passage {
        None => &mut layer.first[index],
        Some(passage) => &mut layer.second[passage].entries[index],
    }))
}

pub(crate) fn add_notes(
    change: &mut Change<'_>,
    id: EntryId,
    pitches: &[Pitch],
) -> Result<Written, Refusal> {
    let mut last = None;
    for &pitch in pitches {
        check(pitch)?;
        let note = change.ids().next();
        entry(change, id, |entry| {
            if entry.notes.iter().all(|note| note.pitch != pitch) {
                let mut new = Note::new(note, pitch);
                // A chord is tied as one.
                new.tie = entry.notes.first().and_then(|note| note.tie);
                entry.notes.push(new);
                sort(entry);
                last = Some(note);
            }
        })?;
    }
    Ok((Some(id), last))
}

pub(crate) fn entries(
    change: &mut Change<'_>,
    ids: &[EntryId],
    edit: EntryEdit,
) -> Result<Written, Refusal> {
    for &id in ids {
        let (slot, _) = change.find_entry(id)?;
        change.go_on_from(slot);
        match edit {
            EntryEdit::Duration(duration) => resize(change, id, |entry| entry.duration = duration),
            EntryEdit::Grace(grace) => resize(change, id, |entry| entry.grace = grace),
            EntryEdit::Rest => entry(change, id, make_rest),
            EntryEdit::Stem(stem) => entry(change, id, |entry| entry.stem = stem),
            EntryEdit::Beam(beam) => entry(change, id, |entry| entry.beam = beam),
            EntryEdit::Hidden(hidden) => entry(change, id, |entry| entry.hidden = hidden),
            // A rest has no stem.
            EntryEdit::Tremolo(tremolo) => entry(change, id, |entry| {
                entry.tremolo = tremolo.filter(|_| !entry.is_rest());
            }),
        }?;
    }
    match ids {
        [id] => written(change, *id),
        _ => Ok((None, None)),
    }
}

fn resize(
    change: &mut Change<'_>,
    id: EntryId,
    act: impl FnOnce(&mut Entry),
) -> Result<(), Refusal> {
    let (slot, _) = change.find_entry(id)?;
    change.entries(slot, |group, room, ids| {
        group.at_entry(id, room, ids, |group, index, room, ids| {
            if let Node::Entry(entry) = &mut group.nodes[index] {
                act(entry);
            }
            group.settle(room, ids)
        })
    })
}

fn make_rest(entry: &mut Entry) {
    entry.notes.clear();
    entry.lyrics.clear();
    entry.tremolo = None;
    // Only what also makes sense over a rest.
    entry.articulations.retain(|mark| {
        matches!(
            mark.kind,
            ArticulationKind::Fermata(_) | ArticulationKind::BreathMark | ArticulationKind::Caesura
        )
    });
}

pub(crate) fn notes(
    change: &mut Change<'_>,
    ids: &[NoteId],
    edit: NoteEdit,
) -> Result<Written, Refusal> {
    let mut last = None;
    let mut moved = BTreeSet::new();
    let pieces = change.document().pieces.iter();
    let octaves: Vec<_> = pieces.map(find::octaves).collect();
    for &id in ids {
        let (slot, entry, _) = change.find_note(id)?;
        change.go_on_from(slot);
        last = Some(entry);
        match edit {
            NoteEdit::Tie(tie) => note(change, id, |note| note.tie = tie)?,
            NoteEdit::Accidental(shown) => note(change, id, |note| note.accidental = shown)?,
            // A note that is tied to it may have been moved already.
            _ if moved.contains(&id) => {}
            _ => move_note(change, id, edit, &octaves[slot.piece], &mut moved)?,
        }
    }
    match (ids, last) {
        ([id], entry) => Ok((entry, Some(*id))),
        _ => Ok((None, None)),
    }
}

fn note(change: &mut Change<'_>, id: NoteId, act: impl FnOnce(&mut Note)) -> Result<(), Refusal> {
    let (_, owner, _) = change.find_note(id)?;
    entry(change, owner, |entry| {
        if let Some(note) = entry.notes.iter_mut().find(|note| note.id == id) {
            act(note);
        }
        sort(entry);
    })
}

/// Gives a note another pitch, and those that are tied to it too.
fn move_note(
    change: &mut Change<'_>,
    id: NoteId,
    edit: NoteEdit,
    octaves: &[Octave],
    moved: &mut BTreeSet<NoteId>,
) -> Result<(), Refusal> {
    let document = change.document();
    let (slot, owner, found) = change.find_note(id)?;
    let old = found.pitch;
    let (_, index) = change.find_entry(owner)?;
    let place = find::place_in(document, slot, index);
    let piece = &document.pieces[slot.piece];
    let interval = find::written_under(document, piece, slot.measure, place, octaves);
    let as_written = old.transposed(interval);
    let new = match edit {
        NoteEdit::Pitch(pitch) => pitch,
        NoteEdit::Steps(steps) => {
            let line = as_written.diatonic() + steps;
            place::pitch_in(piece, slot.measure, place, line, interval).ok_or(Refusal::Gone)?
        }
        NoteEdit::Octaves(octaves) => Pitch {
            octave: old.octave.saturating_add(octaves),
            ..old
        },
        NoteEdit::Alteration(alteration) => Pitch {
            alteration,
            ..as_written
        }
        .transposed(interval.inverted()),
        NoteEdit::Semitones(semitones) => {
            let raised = i32::from(old.alteration.in_quarter_tones()) + 2 * i32::from(semitones);
            let raised = i8::try_from(raised).map_err(|_| Refusal::OutOfRange)?;
            Pitch {
                alteration: Alteration::quarter_tones(raised),
                ..old
            }
        }
        NoteEdit::Interval(by) => {
            let key = piece.key_at(place.staff, slot.measure);
            transpose::simple(old.transposed(by), key)
        }
        NoteEdit::Spell(how) => {
            let key = piece.key_at(place.staff, slot.measure).transposed(interval);
            how.of(as_written, key).transposed(interval.inverted())
        }
        NoteEdit::Respell => respell(as_written)
            .ok_or(Refusal::NotPossible)?
            .transposed(interval.inverted()),
        NoteEdit::Tie(_) | NoteEdit::Accidental(_) => return Ok(()),
    };
    check(new)?;
    for id in tied(change, id) {
        moved.insert(id);
        note(change, id, |note| note.pitch = new)?;
    }
    Ok(())
}

/// A note and all those that it is tied to after it.
pub(crate) fn tied(change: &Change<'_>, first: NoteId) -> Vec<NoteId> {
    let document = change.document();
    let mut chain = vec![first];
    let Ok((_, mut owner, mut note)) = change.find_note(first) else {
        return chain;
    };
    while note.tie.is_some_and(|tie| !tie.let_ring) {
        let next = change
            .find_entry(owner)
            .ok()
            .and_then(|(slot, index)| find::next_entry(document, slot, index));
        let Some((_, next)) = next else {
            break;
        };
        let Some(target) = next.notes.iter().find(|next| next.pitch == note.pitch) else {
            break;
        };
        chain.push(target.id);
        (owner, note) = (next.id, target);
    }
    chain
}

pub(crate) fn sort(entry: &mut Entry) {
    let height = |note: &Note| (note.pitch.diatonic(), note.pitch.midi_quarter_tones());
    entry.notes.sort_by_key(height);
}

/// Whether a pitch can be played and written.
pub(crate) fn check(pitch: Pitch) -> Result<(), Refusal> {
    let is_written = pitch.alteration.in_quarter_tones().abs() <= 4;
    let is_heard = (0..=2 * 127).contains(&pitch.midi_quarter_tones());
    (is_written && is_heard)
        .then_some(())
        .ok_or(Refusal::OutOfRange)
}

/// The next spelling of the same sound, first a line up and then down.
fn respell(pitch: Pitch) -> Option<Pitch> {
    let sound = pitch.midi_quarter_tones();
    let spelled = |diatonic: i32| {
        let natural = natural(diatonic)?;
        let alteration = i8::try_from(sound - natural.midi_quarter_tones()).ok()?;
        (alteration.abs() <= 4).then_some(Pitch {
            alteration: Alteration::quarter_tones(alteration),
            ..natural
        })
    };
    let line = pitch.diatonic();
    // Double accidentals only where there is nothing simpler.
    let simple = |pitch: &Pitch| pitch.alteration.in_quarter_tones().abs() <= 2;
    let others = || [line + 1, line - 1].into_iter().filter_map(spelled);
    others().find(simple).or_else(|| others().next())
}

/// The unaltered note on a line or space, counted in steps from C0.
pub(crate) fn natural(diatonic: i32) -> Option<Pitch> {
    let step = usize::try_from(diatonic.rem_euclid(7)).ok()?;
    let octave = i8::try_from(diatonic.div_euclid(7)).ok()?;
    Some(Pitch::new(Step::ALL[step], Alteration::NATURAL, octave))
}

/// The note on a line or space in a key.
pub(crate) fn in_key(diatonic: i32, key: KeySignature) -> Option<Pitch> {
    let natural = natural(diatonic)?;
    Some(Pitch {
        alteration: key.alteration(natural.step),
        ..natural
    })
}

#[cfg(test)]
mod tests {
    use melodia_model::Mode;

    use super::*;

    #[test]
    fn respelling_goes_back_and_forth() {
        let pitch =
            |step, semitones, octave| Pitch::new(step, Alteration::semitones(semitones), octave);
        let pairs = [
            (pitch(Step::C, 1, 4), pitch(Step::D, -1, 4)),
            (pitch(Step::B, 0, 3), pitch(Step::C, -1, 4)),
            (pitch(Step::E, 1, 4), pitch(Step::F, 0, 4)),
        ];
        for (one, other) in pairs {
            assert_eq!(respell(one), Some(other));
            assert_eq!(respell(other), Some(one));
        }
        // D natural only has double accidentals for neighbours.
        assert_eq!(respell(pitch(Step::D, 0, 4)), Some(pitch(Step::E, -2, 4)));
    }

    #[test]
    fn a_key_decides_the_accidental() {
        let key = KeySignature {
            fifths: 2,
            mode: Mode::Major,
        };
        assert_eq!(
            in_key(28, key),
            Some(Pitch::new(Step::C, Alteration::SHARP, 4))
        );
    }
}

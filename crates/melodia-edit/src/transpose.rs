//! Moves the music of a region up and down, with its chord symbols.

use std::collections::BTreeSet;

use melodia_model::{
    Alteration, ChordNote, EntryId, Fraction, Interval, KeySignature, NoteId, Pitch,
};

use crate::change::Change;
use crate::command::{NoteEdit, Refusal};
use crate::enter::Written;
use crate::{Region, modify};

/// How far music moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    /// By lines and spaces, within the key.
    Steps(i32),
    /// By an interval, whatever the key is.
    Interval(Interval),
}

/// How notes are spelled again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spelling {
    /// As is usual in the key.
    Key,
    /// With sharps rather than flats.
    Sharps,
    /// With flats rather than sharps.
    Flats,
}

impl Spelling {
    /// Spells a note anew. One with quarter tones stays as it is.
    pub(crate) fn of(self, pitch: Pitch, key: KeySignature) -> Pitch {
        let sound = pitch.midi_quarter_tones();
        let Some(sound) = u8::try_from(sound / 2).ok().filter(|_| sound % 2 == 0) else {
            return pitch;
        };
        // In these keys, all black keys are sharps, or flats.
        let fifths = match self {
            Self::Key => key.fifths,
            Self::Sharps => 2,
            Self::Flats => -3,
        };
        KeySignature { fifths, ..key }.spell(sound)
    }
}

/// A chord name moved like the notes under it.
fn moved(name: ChordNote, key: KeySignature, by: Shift) -> ChordNote {
    let pitch = Pitch::new(name.step, name.alteration, 4);
    let new = match by {
        Shift::Interval(interval) => simple(pitch.transposed(interval), key),
        Shift::Steps(steps) => {
            let beyond =
                name.alteration.in_quarter_tones() - key.alteration(name.step).in_quarter_tones();
            let line = pitch.diatonic() + steps;
            let new = modify::in_key(line, key).unwrap_or(pitch);
            let alteration = new.alteration.in_quarter_tones() + beyond;
            Pitch {
                alteration: Alteration::quarter_tones(alteration),
                ..new
            }
        }
    };
    ChordNote {
        step: new.step,
        alteration: new.alteration,
    }
}

/// A note without triple sharps or flats.
pub(crate) fn simple(pitch: Pitch, key: KeySignature) -> Pitch {
    if pitch.alteration.in_quarter_tones().abs() <= 4 {
        pitch
    } else {
        Spelling::Key.of(pitch, key)
    }
}

/// Moves the notes of a region. With `keep`, the notes that were there stay and
/// form chords with the new ones.
pub(crate) fn transpose(
    change: &mut Change<'_>,
    region: &Region,
    by: Shift,
    keep: bool,
) -> Result<Written, Refusal> {
    let span = region.find(change.document())?;
    let notes = pitched(change, region);
    let edit = match by {
        Shift::Steps(steps) => NoteEdit::Steps(steps),
        Shift::Interval(interval) => NoteEdit::Interval(interval),
    };
    let mut before: Vec<(EntryId, Pitch)> = Vec::new();
    if keep {
        // A tie can lead out of the region, and takes the next note along.
        let mut all = BTreeSet::new();
        for id in &notes {
            all.extend(modify::tied(change, *id));
        }
        for id in all {
            let (_, owner, note) = change.find_note(id)?;
            before.push((owner, note.pitch));
        }
    }
    modify::notes(change, &notes, edit)?;
    for (entry, pitch) in before {
        modify::add_notes(change, entry, &[pitch])?;
    }
    let measures: Vec<_> = span.measures(change.document()).collect();
    for (index, from, to) in measures {
        let piece = &change.document().pieces[span.piece];
        let is_in = |staff, at: Fraction| span.staves.contains(&staff) && from <= at && at < to;
        let has = |chord: &melodia_model::ChordSymbol| is_in(chord.staff, chord.at);
        if keep || !piece.measures[index].chords.iter().any(has) {
            continue;
        }
        let keys: Vec<_> = span
            .staves
            .iter()
            .map(|staff| (*staff, piece.key_at(*staff, index)))
            .collect();
        for chord in &mut change.measure(span.piece, index).0.chords {
            let key = keys.iter().find(|(staff, _)| *staff == chord.staff);
            let Some((_, key)) = key.filter(|_| is_in(chord.staff, chord.at)) else {
                continue;
            };
            for name in [&mut chord.root, &mut chord.bass].into_iter().flatten() {
                *name = moved(*name, *key, by);
            }
        }
    }
    Ok((None, None))
}

/// The notes of a region that have a pitch. Drums have none.
fn pitched(change: &Change<'_>, region: &Region) -> Vec<NoteId> {
    let mut notes = region.notes(change.document());
    let is_pitched = |id: &NoteId| {
        let found = change.find_note(*id);
        found.is_ok_and(|(_, _, note)| note.drum.is_none())
    };
    notes.retain(is_pitched);
    notes
}

/// Spells the notes of a region again. They sound the same.
pub(crate) fn respell(
    change: &mut Change<'_>,
    region: &Region,
    how: Spelling,
) -> Result<Written, Refusal> {
    let notes = pitched(change, region);
    modify::notes(change, &notes, NoteEdit::Spell(how))
}

//! Adds measures and takes them out.

use std::collections::BTreeSet;

use melodia_model::{Anchor, Barline, Fraction, Measure, MeasureId, TimeSignature, timed};

use crate::change::Change;
use crate::command::{MeasureEdit, Refusal};
use crate::enter::Written;
use crate::find::{self, Slot};
use crate::nodes::Room;
use crate::pages;

/// Far more than any score has, and few enough to fit in memory.
const MOST: usize = 10_000;

fn empty(change: &mut Change<'_>, count: usize) -> Result<Vec<Measure>, Refusal> {
    if count == 0 {
        return Err(Refusal::NothingToDo);
    }
    if count > MOST {
        return Err(Refusal::TooLong);
    }
    let ids = change.ids();
    Ok((0..count).map(|_| Measure::new(ids.next())).collect())
}

pub(crate) fn add(
    change: &mut Change<'_>,
    piece_of: MeasureId,
    count: usize,
) -> Result<Written, Refusal> {
    let (piece, _) = find::measure(change.document(), piece_of)?;
    let mut new = empty(change, count)?;
    let end = change.document().pieces[piece].measures.len();
    if let Some(last) = new.last_mut()
        && change.document().pieces[piece].measures[end - 1].barline == Barline::Final
    {
        last.barline = Barline::Final;
        change.measure(piece, end - 1).0.barline = Barline::Normal;
    }
    change.replace_measures(piece, end..end, new);
    Ok((None, None))
}

pub(crate) fn insert(
    change: &mut Change<'_>,
    before: MeasureId,
    count: usize,
) -> Result<Written, Refusal> {
    let (piece, index) = find::measure(change.document(), before)?;
    let mut new = empty(change, count)?;
    if index == 0
        && let Some(first) = new.first_mut()
    {
        // The piece still starts in its time and its key.
        let (old, _) = change.measure(piece, 0);
        first.time = old.time.take();
        first.key = old.key.take();
        for (&staff, music) in &mut old.music {
            let (time, key) = (music.time.take(), music.key.take());
            if time.is_some() || key.is_some() {
                let start = first.staff_mut(staff);
                (start.time, start.key) = (time, key);
            }
        }
    }
    if let Some(start) = ending_over(change, piece, index)
        && start < index
        && let Some(ending) = &mut change.measure(piece, start).0.ending
    {
        let more = u16::try_from(count).unwrap_or(u16::MAX);
        ending.measures = ending.measures.saturating_add(more);
    }
    if index == 0
        && let Some(first) = new.first()
    {
        pages::hand_on(change, piece, 0, first.id);
    }
    change.replace_measures(piece, index..index, new);
    Ok((None, None))
}

pub(crate) fn delete(change: &mut Change<'_>, measures: &[MeasureId]) -> Result<Written, Refusal> {
    let mut found = BTreeSet::new();
    for &id in measures {
        found.insert(find::measure(change.document(), id)?);
    }
    // From the end, so that the places of the others stay right.
    for (piece, index) in found.into_iter().rev() {
        let content = &change.document().pieces[piece];
        if content.measures.len() == 1 {
            return Err(Refusal::NotPossible);
        }
        keep_signatures(change, piece, index);
        keep_ending(change, piece, index);
        if let Some(next) = change.document().pieces[piece].measures.get(index + 1) {
            let next = next.id;
            pages::hand_on(change, piece, index, next);
        }
        change.replace_measures(piece, index..index + 1, Vec::new());
    }
    Ok((None, None))
}

pub(crate) fn edit(
    change: &mut Change<'_>,
    measures: &[MeasureId],
    edit: MeasureEdit,
) -> Result<Written, Refusal> {
    for &id in measures {
        let (piece, index) = find::measure(change.document(), id)?;
        let (measure, _) = change.measure(piece, index);
        match edit {
            MeasureEdit::Barline(barline) => measure.barline = barline,
            MeasureEdit::Numbered(is_numbered) => measure.unnumbered = !is_numbered,
            MeasureEdit::RepeatStart(starts) => measure.repeat_start = starts,
            // Once is no repeat.
            MeasureEdit::RepeatEnd(times) => measure.repeat_end = times.filter(|times| *times > 1),
        }
    }
    Ok((None, None))
}

pub(crate) fn set_pickup(
    change: &mut Change<'_>,
    id: MeasureId,
    length: Option<Fraction>,
) -> Result<Written, Refusal> {
    let (piece, index) = find::measure(change.document(), id)?;
    let content = &change.document().pieces[piece];
    let measure = &content.measures[index];
    // The length that it has without being one.
    let usual = {
        let mut times = content.measures[..=index].iter().rev();
        let time = times.find_map(|measure| measure.time.as_ref());
        time.map_or(Fraction::WHOLE, TimeSignature::length)
    };
    let Some(length) = length else {
        if measure.length.is_none() && !measure.unnumbered {
            return Err(Refusal::NothingToDo);
        }
        if measure.length.is_some_and(|length| length > usual) {
            return Err(Refusal::TooLong);
        }
        let (measure, _) = change.measure(piece, index);
        (measure.length, measure.unnumbered) = (None, false);
        return resize(change, piece, index, usual);
    };
    if length <= Fraction::ZERO || length >= usual {
        return Err(Refusal::NotPossible);
    }
    if fits(measure, length) {
        let (measure, _) = change.measure(piece, index);
        (measure.length, measure.unnumbered) = (Some(length), true);
        return resize(change, piece, index, length);
    }
    insert(change, id, 1)?;
    let (new, _) = change.measure(piece, index);
    (new.length, new.unnumbered) = (Some(length), true);
    Ok((None, None))
}

/// Whether everything in a measure is before a moment, apart from rests at the
/// end.
fn fits(measure: &Measure, length: Fraction) -> bool {
    let marks = measure.expressions.iter().map(|own| own.at);
    let marks = marks.chain(measure.chords.iter().map(|own| own.at));
    let mut marks = marks.chain(measure.texts.iter().map(|own| own.at));
    let layers = measure.music.values().flat_map(|music| &music.layers);
    let passages = layers.flat_map(|layer| layer.passages());
    let mut entries = passages.flat_map(|(start, entries)| timed(start, entries));
    let mut clefs = measure.music.values().flat_map(|music| &music.clefs);
    marks.all(|at| at < length)
        && clefs.all(|clef| clef.at < length)
        && entries.all(|own| {
            let entry = own.entry;
            let is_plain = entry.is_rest() && entry.articulations.is_empty();
            is_plain || own.at + own.length <= length
        })
}

/// Fills rows with rests up to a new length, or takes rests away.
fn resize(
    change: &mut Change<'_>,
    piece: usize,
    index: usize,
    length: Fraction,
) -> Result<Written, Refusal> {
    let own = |slot: &Slot| slot.piece == piece && slot.measure == index;
    let rows = find::all_slots(change.document()).filter(|(slot, entries)| {
        // A second voice only has what it needs.
        own(slot) && !entries.is_empty()
    });
    let rows: Vec<_> = rows.map(|(slot, _)| slot).collect();
    // From the end, as a passage that ends up empty goes away.
    for slot in rows.into_iter().rev() {
        change.entries(slot, |group, room, ids| {
            let room = Room {
                length: (length - room.start).max(Fraction::ZERO),
                ..room
            };
            group.settle(room, ids)?;
            if slot.passage.is_none() {
                // Odd remains of an imported tuplet can't be filled. They stay.
                let _ = group.fill(room, ids);
            }
            Ok(())
        })?;
    }
    let id = change.document().pieces[piece].measures[index].id;
    let is_beyond = |anchor: &Anchor| matches!(anchor, Anchor::Position(own) if own.measure == id && own.at > length);
    let mut lines = change.document().pieces[piece].lines.iter();
    if lines.any(|line| is_beyond(&line.start) || is_beyond(&line.end)) {
        for line in change.lines(piece) {
            for anchor in [&mut line.start, &mut line.end] {
                if is_beyond(anchor)
                    && let Anchor::Position(own) = anchor
                {
                    own.at = length;
                }
            }
        }
        // Nothing is left of those that were after it.
        change
            .lines(piece)
            .retain(|line| line.start != line.end || matches!(line.end, Anchor::Entry(_)));
    }
    Ok((None, None))
}

/// Music after a measure stays in the same key, time and clef when the measure
/// goes. At the end, its barline moves to the measure before.
fn keep_signatures(change: &mut Change<'_>, piece: usize, index: usize) {
    let old = change.document().pieces[piece].measures[index].clone();
    if index + 1 == change.document().pieces[piece].measures.len() {
        if old.barline == Barline::Final {
            change.measure(piece, index - 1).0.barline = Barline::Final;
        }
        return;
    }
    let has_signature = old.time.is_some()
        || old.key.is_some()
        || old
            .music
            .values()
            .any(|music| music.time.is_some() || music.key.is_some() || !music.clefs.is_empty());
    if !has_signature {
        return;
    }
    let (next, _) = change.measure(piece, index + 1);
    next.time = next.time.take().or(old.time);
    next.key = next.key.take().or(old.key);
    for (staff, music) in old.music {
        let last = music.clefs.last().copied();
        if music.time.is_none() && music.key.is_none() && last.is_none() {
            continue;
        }
        let next = next.staff_mut(staff);
        next.time = next.time.take().or(music.time);
        next.key = next.key.take().or(music.key);
        if let Some(mut clef) = last
            && next
                .clefs
                .first()
                .is_none_or(|first| first.at > Fraction::ZERO)
        {
            clef.at = Fraction::ZERO;
            next.clefs.insert(0, clef);
        }
    }
}

/// The measure where the ending starts that covers a measure.
fn ending_over(change: &Change<'_>, piece: usize, index: usize) -> Option<usize> {
    let measures = &change.document().pieces[piece].measures;
    let covers = |start: &usize| {
        let ending = measures[*start].ending.as_ref();
        ending.is_some_and(|ending| start + usize::from(ending.measures) > index)
    };
    (0..=index).rev().find(covers)
}

/// An ending gets shorter with one of its measures, and goes with the last.
fn keep_ending(change: &mut Change<'_>, piece: usize, index: usize) {
    let Some(start) = ending_over(change, piece, index) else {
        return;
    };
    let Some(mut ending) = change.document().pieces[piece].measures[start]
        .ending
        .clone()
    else {
        return;
    };
    ending.measures -= 1;
    if start < index {
        change.measure(piece, start).0.ending = Some(ending);
    } else if ending.measures > 0 && index + 1 < change.document().pieces[piece].measures.len() {
        let next = change.measure(piece, index + 1).0;
        next.ending = next.ending.take().or(Some(ending));
    }
}

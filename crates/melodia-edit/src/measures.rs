//! Adds measures and takes them out.

use std::collections::BTreeSet;

use melodia_model::{Barline, Fraction, LayoutId, Measure, MeasureId};

use crate::change::Change;
use crate::command::Refusal;
use crate::enter::Written;
use crate::{LayoutEdit, find, pages};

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

pub(crate) fn insert_system(
    change: &mut Change<'_>,
    layout: LayoutId,
    before: MeasureId,
    count: usize,
) -> Result<Written, Refusal> {
    let (piece, index) = find::measure(change.document(), before)?;
    insert(change, before, count)?;
    let first = change.document().pieces[piece].measures[index].id;
    let systems = LayoutEdit::Systems {
        starts: vec![first],
        until: Some(before),
    };
    pages::edit(change, layout, &systems)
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

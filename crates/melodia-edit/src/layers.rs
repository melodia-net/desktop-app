//! Moves and copies music from one layer to another.

use std::collections::BTreeMap;

use melodia_model::{Anchor, EntryId, LAYERS, Layer};

use crate::change::Change;
use crate::command::Refusal;
use crate::enter::Written;
use crate::{Region, clip, find};

/// Puts what is in each layer into the one that `to` names for it, in all
/// measures that a region touches. What was there goes away. Two layers can
/// change places.
pub(crate) fn send(
    change: &mut Change<'_>,
    region: &Region,
    to: [Option<usize>; LAYERS],
    copies: bool,
) -> Result<Written, Refusal> {
    let moves = to.into_iter().enumerate();
    let moves = moves.filter_map(|(from, to)| Some((from, to?)));
    let moves: Vec<_> = moves.filter(|(from, to)| from != to).collect();
    let is_twice = |(index, (_, to)): (usize, &(usize, usize))| {
        moves[..index].iter().any(|(_, other)| other == to)
    };
    if moves.is_empty()
        || moves.iter().any(|(_, to)| *to >= LAYERS)
        || moves.iter().enumerate().any(is_twice)
    {
        return Err(Refusal::NotPossible);
    }
    let measures = region.measures(change.document());
    let mut copied: BTreeMap<EntryId, EntryId> = BTreeMap::new();
    let mut home = None;
    for id in measures {
        let (piece, index) = find::measure(change.document(), id)?;
        home = Some(piece);
        for staff in &region.staves {
            let Some(music) = change.document().pieces[piece].measures[index]
                .music
                .get(staff)
            else {
                continue;
            };
            let old = music.layers.clone();
            let mut new = old.clone();
            for (from, _) in moves.iter().filter(|_| !copies) {
                new[*from] = Layer::default();
            }
            for (from, to) in &moves {
                // An empty layer takes nothing away from the other.
                if !old[*from].is_empty() {
                    new[*to] = old[*from].clone();
                }
            }
            if new == old {
                continue;
            }
            let (measure, ids) = change.measure(piece, index);
            for (_, to) in moves
                .iter()
                .filter(|(from, _)| copies && !old[*from].is_empty())
            {
                let layer = &mut new[*to];
                let second = layer.second.iter_mut().flat_map(|own| &mut own.entries);
                for entry in layer.first.iter_mut().chain(second) {
                    let before = entry.id;
                    clip::renew(entry, ids);
                    copied.insert(before, entry.id);
                }
            }
            measure.staff_mut(*staff).layers = new;
        }
    }
    let Some(piece) = home.filter(|_| !copied.is_empty()) else {
        return Ok((None, None));
    };
    // Slurs come along when both their notes do.
    let lines = change.document().pieces[piece].lines.iter();
    let lines = lines.filter_map(|line| {
        let (Anchor::Entry(start), Anchor::Entry(end)) = (line.start, line.end) else {
            return None;
        };
        let mut line = line.clone();
        line.start = Anchor::Entry(*copied.get(&start)?);
        line.end = Anchor::Entry(*copied.get(&end)?);
        Some(line)
    });
    let mut lines: Vec<_> = lines.collect();
    for line in &mut lines {
        line.id = change.ids().next();
    }
    if !lines.is_empty() {
        change.lines(piece).append(&mut lines);
    }
    Ok((None, None))
}

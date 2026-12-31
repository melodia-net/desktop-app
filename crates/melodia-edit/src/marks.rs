//! Articulations and expressions, and what they share with lines.

use std::collections::BTreeSet;

use melodia_model::{
    Anchor, Articulation, ArticulationKind, Document, EntryId, Expression, ExpressionKind, Line,
    LineKind, MarkId, MeasureId, Piece, Placement, Scope,
};

use crate::change::Change;
use crate::command::Refusal;
use crate::enter::Written;
use crate::{Corner, find, lines, modify};

/// A mark in a score, with what it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark<'a> {
    /// A mark on an entry.
    Articulation(EntryId, &'a Articulation),
    /// A mark in a measure.
    Expression(MeasureId, &'a Expression),
    /// From one place to another.
    Line(&'a Line),
}

/// An expression that is about to be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewExpression {
    /// What it says. A tempo or a rehearsal mark is for the whole score.
    pub kind: ExpressionKind,
    /// The side of the staff.
    pub placement: Placement,
    /// Heard, but not printed.
    pub hidden: bool,
}

impl From<ExpressionKind> for NewExpression {
    fn from(kind: ExpressionKind) -> Self {
        Self {
            kind,
            placement: Placement::default(),
            hidden: false,
        }
    }
}

/// A change to marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkEdit {
    /// Makes articulations something else.
    Articulation(ArticulationKind, Placement),
    /// Makes expressions something else.
    Expression(NewExpression),
    /// Puts them on a side.
    Placement(Placement),
    /// Makes lines something else.
    Line(LineKind),
    /// Moves one or both ends of a line.
    Ends(Option<Anchor>, Option<Anchor>),
    /// Puts articulations on another entry, or expressions at another moment.
    Attach(Anchor),
}

/// Whether an expression is for all staves, and printed once.
fn is_for_all(kind: &ExpressionKind) -> bool {
    matches!(
        kind,
        ExpressionKind::Tempo(_)
            | ExpressionKind::TempoChange(_)
            | ExpressionKind::RehearsalMark(_)
    )
}

/// All articulations and expressions, in the order of the score, with the lines
/// of each piece after them.
pub fn marks(document: &Document) -> impl Iterator<Item = (MarkId, Mark<'_>)> {
    document.pieces.iter().flat_map(|piece| {
        let lines = piece.lines.iter();
        let lines = lines.map(|line| (line.id, Mark::Line(line)));
        in_measures(piece).chain(lines)
    })
}

fn in_measures(piece: &Piece) -> impl Iterator<Item = (MarkId, Mark<'_>)> {
    piece.measures.iter().flat_map(|measure| {
        let expressions = measure.expressions.iter();
        let expressions = expressions.map(|own| (own.id, Mark::Expression(measure.id, own)));
        let layers = measure.music.values().flat_map(|music| &music.layers);
        let entries = layers.flat_map(|layer| layer.passages().flat_map(|(_, entries)| entries));
        let articulations = entries.flat_map(|entry| {
            let own = entry.articulations.iter();
            own.map(|own| (own.id, Mark::Articulation(entry.id, own)))
        });
        expressions.chain(articulations)
    })
}

/// Puts marks on entries. Those that have one already do not get it twice, and
/// rests only get what can stand on a rest.
pub(crate) fn articulate(
    change: &mut Change<'_>,
    entries: &[EntryId],
    kinds: &[ArticulationKind],
    placement: Placement,
) -> Result<Written, Refusal> {
    // It is not possible at all when only rests were chosen.
    let mut fits = false;
    for &id in entries {
        for kind in kinds {
            let mark = change.ids().next();
            fits |= modify::entry(change, id, |entry| {
                if entry.is_rest() && !stands_on_rest(kind) {
                    return false;
                }
                if entry.articulations.iter().all(|own| own.kind != *kind) {
                    entry.articulations.push(Articulation {
                        id: mark,
                        kind: kind.clone(),
                        placement,
                        joins_below: false,
                    });
                }
                true
            })?;
        }
    }
    if !fits {
        return Err(Refusal::NotPossible);
    }
    Ok((None, None))
}

fn stands_on_rest(kind: &ArticulationKind) -> bool {
    matches!(
        kind,
        ArticulationKind::Fermata(_)
            | ArticulationKind::BreathMark
            | ArticulationKind::Caesura
            | ArticulationKind::Symbol(_)
    )
}

/// Writes an expression at each place. One for the whole score is written once
/// for each moment.
pub(crate) fn express(
    change: &mut Change<'_>,
    places: &[Corner],
    new: &NewExpression,
) -> Result<Written, Refusal> {
    for at in places {
        put(change, *at, |id, scope| Expression {
            id,
            scope,
            at: at.at,
            kind: new.kind.clone(),
            placement: new.placement,
            hidden: new.hidden,
        })?;
    }
    Ok((None, None))
}

fn put(
    change: &mut Change<'_>,
    at: Corner,
    make: impl FnOnce(MarkId, Scope) -> Expression,
) -> Result<(), Refusal> {
    let (piece, index) = find::moment(change.document(), at.measure, at.at)?;
    if change.document().pieces[piece].staff(at.staff).is_none() {
        return Err(Refusal::Gone);
    }
    let id = change.ids().next();
    let mut new = make(id, Scope::Staff(at.staff));
    if is_for_all(&new.kind) {
        new.scope = Scope::Piece;
    }
    let is_same = |own: &Expression| {
        (own.scope, own.at, &own.kind, own.hidden) == (new.scope, new.at, &new.kind, new.hidden)
    };
    let own = &change.document().pieces[piece].measures[index].expressions;
    if !own.iter().any(is_same) {
        let all = &mut change.measure(piece, index).0.expressions;
        let place = all.partition_point(|own| own.at <= new.at);
        all.insert(place, new);
    }
    Ok(())
}

/// Where marks are.
struct Found {
    /// The entry of each articulation.
    articulations: Vec<(EntryId, MarkId)>,
    /// The measure of each expression.
    expressions: Vec<(MeasureId, MarkId)>,
    /// The piece of each line.
    lines: Vec<(usize, MarkId)>,
}

fn find_all(change: &Change<'_>, ids: &[MarkId]) -> Result<Found, Refusal> {
    let wanted: BTreeSet<_> = ids.iter().copied().collect();
    let mut found = Found {
        articulations: Vec::new(),
        expressions: Vec::new(),
        lines: Vec::new(),
    };
    for (id, mark) in marks(change.document()) {
        if wanted.contains(&id) {
            match mark {
                Mark::Line(_) => {}
                Mark::Articulation(entry, _) => found.articulations.push((entry, id)),
                Mark::Expression(measure, _) => found.expressions.push((measure, id)),
            }
        }
    }
    for (index, piece) in change.document().pieces.iter().enumerate() {
        let own = piece.lines.iter().filter(|line| wanted.contains(&line.id));
        found.lines.extend(own.map(|line| (index, line.id)));
    }
    let count = found.articulations.len() + found.expressions.len() + found.lines.len();
    if count < wanted.len() {
        return Err(Refusal::Gone);
    }
    Ok(found)
}

fn expressions<'a>(
    change: &'a mut Change<'_>,
    measure: MeasureId,
) -> Result<&'a mut Vec<Expression>, Refusal> {
    let (piece, index) = find::measure(change.document(), measure)?;
    Ok(&mut change.measure(piece, index).0.expressions)
}

/// Takes marks out.
pub(crate) fn delete(change: &mut Change<'_>, ids: &[MarkId]) -> Result<Written, Refusal> {
    let found = find_all(change, ids)?;
    for (entry, id) in found.articulations {
        modify::entry(change, entry, |entry| {
            entry.articulations.retain(|own| own.id != id);
        })?;
    }
    for (measure, id) in found.expressions {
        expressions(change, measure)?.retain(|own| own.id != id);
    }
    lines::edit(change, &found.lines, |_| false)?;
    Ok((None, None))
}

pub(crate) fn edit(
    change: &mut Change<'_>,
    ids: &[MarkId],
    edit: &MarkEdit,
) -> Result<Written, Refusal> {
    let found = find_all(change, ids)?;
    let fits = match edit {
        MarkEdit::Articulation(..) | MarkEdit::Attach(Anchor::Entry(_)) => {
            found.expressions.is_empty() && found.lines.is_empty()
        }
        MarkEdit::Expression(_) | MarkEdit::Attach(Anchor::Position(_)) => {
            found.articulations.is_empty() && found.lines.is_empty()
        }
        MarkEdit::Line(_) | MarkEdit::Ends(..) => {
            found.articulations.is_empty() && found.expressions.is_empty()
        }
        MarkEdit::Placement(_) => true,
    };
    if !fits {
        return Err(Refusal::NotPossible);
    }
    for (entry, id) in found.articulations {
        let mark = modify::entry(change, entry, |entry| {
            let own = entry.articulations.iter_mut().find(|own| own.id == id)?;
            match edit {
                MarkEdit::Articulation(kind, placement) => {
                    own.kind = kind.clone();
                    own.placement = *placement;
                }
                MarkEdit::Placement(placement) => own.placement = *placement,
                _ => {}
            }
            Some(own.clone())
        })?;
        if let (MarkEdit::Attach(Anchor::Entry(other)), Some(mark)) = (edit, mark)
            && *other != entry
        {
            modify::entry(change, entry, |entry| {
                entry.articulations.retain(|own| own.id != id);
            })?;
            let fits = modify::entry(change, *other, |entry| {
                let fits = !entry.is_rest() || stands_on_rest(&mark.kind);
                entry.articulations.push(mark);
                fits
            })?;
            if !fits {
                return Err(Refusal::NotPossible);
            }
        }
    }
    lines::edit(change, &found.lines, |line| {
        match edit {
            MarkEdit::Placement(placement) => line.placement = *placement,
            MarkEdit::Line(kind) => line.kind = kind.clone(),
            MarkEdit::Ends(start, end) => {
                line.start = start.unwrap_or(line.start);
                line.end = end.unwrap_or(line.end);
            }
            _ => {}
        }
        true
    })?;
    for (measure, id) in found.expressions {
        let all = expressions(change, measure)?;
        let Some(place) = all.iter().position(|own| own.id == id) else {
            continue;
        };
        match edit {
            MarkEdit::Placement(placement) => all[place].placement = *placement,
            MarkEdit::Expression(new) => {
                let own = &mut all[place];
                own.kind = new.kind.clone();
                own.placement = new.placement;
                own.hidden = new.hidden;
                // One for the whole score has no staff that it could go to.
                if is_for_all(&new.kind) {
                    own.scope = Scope::Piece;
                } else if own.scope == Scope::Piece {
                    let (piece, _) = find::measure(change.document(), measure)?;
                    let first = change.document().pieces[piece].staves.first();
                    let scope = Scope::Staff(first.ok_or(Refusal::Gone)?.id);
                    let all = expressions(change, measure)?;
                    all[place].scope = scope;
                }
            }
            MarkEdit::Attach(Anchor::Position(to)) => {
                let mark = all.remove(place);
                let at = Corner {
                    staff: to.staff,
                    measure: to.measure,
                    at: to.at,
                };
                put(change, at, |_, scope| Expression {
                    scope: match mark.scope {
                        Scope::Piece => Scope::Piece,
                        Scope::Staff(_) => scope,
                    },
                    at: to.at,
                    ..mark
                })?;
            }
            _ => {}
        }
    }
    Ok((None, None))
}

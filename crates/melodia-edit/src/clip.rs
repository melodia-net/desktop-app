//! Copies music, and writes the copy elsewhere.

use std::collections::{BTreeMap, BTreeSet};

use melodia_model::{
    Anchor, ChordSymbol, Document, Duration, Entry, EntryId, Expression, Fraction, Ids, LAYERS,
    Line, Measure, MeasureText, Piece, Position, Scope, StaffId, TimeSignature,
};

use crate::change::Change;
use crate::command::Refusal;
use crate::enter::{Written, put_node};
use crate::find::{self, Slot};
use crate::nodes::{Group, Node};
use crate::region::{Corner, Region, Span};
use crate::{Place, enter, measures, rests};

/// Copied music. It does not change with the score that it came from.
///
/// Times count from its start, and notes are kept as they sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    rows: Vec<Row>,
    length: Fraction,
    /// The measures, if it is whole measures of all staves.
    stack: Option<Vec<Meter>>,
    lines: Vec<ClipLine>,
}

/// The time of a copied measure.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Meter {
    signature: TimeSignature,
    /// The real length, where it is another.
    length: Option<Fraction>,
}

/// What is on one staff.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Row {
    items: Vec<Item>,
    /// These have times that count from the start of the clip.
    expressions: Vec<Expression>,
    chords: Vec<ChordSymbol>,
    texts: Vec<MeasureText>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    at: Fraction,
    layer: usize,
    second: bool,
    node: Node,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ClipLine {
    line: Line,
    /// The rows and times of ends that hold on to a moment.
    start: Option<(usize, Fraction)>,
    end: Option<(usize, Fraction)>,
}

/// The times of a piece from its start.
pub(crate) struct Timeline {
    pub(crate) starts: Vec<Fraction>,
    pub(crate) lengths: Vec<Fraction>,
}

impl Timeline {
    pub(crate) fn new(piece: &Piece) -> Self {
        Self::of((0..piece.measures.len()).map(|index| piece.measure_length(index)))
    }

    /// With measures that hold too much music as long as that music.
    pub(crate) fn with_all_music(piece: &Piece) -> Self {
        let measures = piece.measures.iter().enumerate();
        Self::of(measures.map(|(index, measure)| {
            let layers = measure.music.values().flat_map(|music| &music.layers);
            let passages = layers.flat_map(|layer| layer.passages());
            let ends = passages.map(|(at, entries)| at + Group::read(entries.to_vec()).length());
            ends.fold(piece.measure_length(index), Ord::max)
        }))
    }

    fn of(lengths: impl Iterator<Item = Fraction>) -> Self {
        let lengths: Vec<_> = lengths.collect();
        let mut at = Fraction::ZERO;
        let starts = lengths.iter().map(|length| {
            let start = at;
            at += *length;
            start
        });
        Self {
            starts: starts.collect(),
            lengths,
        }
    }

    fn end(&self) -> Fraction {
        let last = self.starts.last().zip(self.lengths.last());
        last.map_or(Fraction::ZERO, |(start, length)| *start + *length)
    }

    /// The measure that a moment is in, and the time in it.
    pub(crate) fn find(&self, at: Fraction) -> (usize, Fraction) {
        let index = self.starts.partition_point(|start| *start <= at);
        let index = index.saturating_sub(1);
        (index, at - self.starts[index])
    }

    /// The same for the end of something, which can be the end of a measure.
    pub(crate) fn find_end(&self, at: Fraction) -> (usize, Fraction) {
        let index = self.starts.partition_point(|start| *start < at);
        let index = index.saturating_sub(1);
        (index, at - self.starts[index])
    }
}

impl Clip {
    /// Copies a region. Nothing if it is no longer in the score.
    #[must_use]
    pub fn copy(document: &Document, region: &Region) -> Option<Self> {
        let span = region.find(document).ok()?;
        let times = Timeline::new(&document.pieces[span.piece]);
        Some(Self::of(document, &span, &times))
    }

    pub(crate) fn of(document: &Document, span: &Span, times: &Timeline) -> Self {
        let piece = &document.pieces[span.piece];
        let start = times.starts[span.from.0] + span.from.1;
        let end = times.starts[span.to.0] + span.to.1;
        let is_stack = span.is_whole_measures(document) && span.has_all_staves(document);
        let mut rows = Vec::new();
        for (row, staff) in span.staves.iter().enumerate() {
            let mut own = Row::default();
            for (index, from, to) in span.measures(document) {
                let to = if index < span.to.0 {
                    times.lengths[index]
                } else {
                    to
                };
                let measure = &piece.measures[index];
                // The time in the clip of a time in the measure.
                let offset = times.starts[index] - start;
                let inside = |at: Fraction| from <= at && at < to;
                own.add_music(measure, *staff, offset, inside);
                // Marks for all staves come with the first one.
                let belongs = |scope: Scope| {
                    scope == Scope::Staff(*staff) || (scope == Scope::Piece && is_stack && row == 0)
                };
                own.expressions.extend(
                    measure
                        .expressions
                        .iter()
                        .filter(|mark| belongs(mark.scope) && inside(mark.at))
                        .cloned()
                        .map(|mark| Expression {
                            at: mark.at + offset,
                            ..mark
                        }),
                );
                own.chords.extend(
                    measure
                        .chords
                        .iter()
                        .filter(|mark| mark.staff == *staff && inside(mark.at))
                        .cloned()
                        .map(|mark| ChordSymbol {
                            at: mark.at + offset,
                            ..mark
                        }),
                );
                own.texts.extend(
                    measure
                        .texts
                        .iter()
                        .filter(|mark| belongs(mark.scope) && inside(mark.at))
                        .cloned()
                        .map(|mark| MeasureText {
                            at: mark.at + offset,
                            ..mark
                        }),
                );
            }
            rows.push(own);
        }
        let mut clip = Self {
            lines: Vec::new(),
            stack: is_stack.then(|| {
                let measures = span.from.0..=span.to.0;
                let meter = |index: usize| Meter {
                    signature: signature_at(piece, index),
                    length: piece.measures[index].length,
                };
                measures.map(meter).collect()
            }),
            length: end - start,
            rows,
        };
        clip.add_lines(piece, times, span, start);
        clip
    }

    /// How long it lasts.
    #[must_use]
    pub const fn length(&self) -> Fraction {
        self.length
    }

    /// Keeps the lines that start and end in the clip.
    fn add_lines(&mut self, piece: &Piece, times: &Timeline, span: &Span, start: Fraction) {
        let mut entries = BTreeSet::new();
        for item in self.rows.iter_mut().flat_map(|row| &mut row.items) {
            item.node.each(&mut |entry| {
                entries.insert(entry.id);
            });
        }
        let moment = |anchor: &Anchor| -> Option<Option<(usize, Fraction)>> {
            match anchor {
                Anchor::Entry(id) => entries.contains(id).then_some(None),
                Anchor::Position(position) => {
                    let row = span.staves.iter().position(|own| *own == position.staff)?;
                    let at = times.starts[piece.measure_index(position.measure)?] + position.at;
                    let inside = start <= at && at <= start + self.length;
                    inside.then_some(Some((row, at - start)))
                }
            }
        };
        let lines = piece.lines.iter().filter_map(|line| {
            Some(ClipLine {
                start: moment(&line.start)?,
                end: moment(&line.end)?,
                line: line.clone(),
            })
        });
        self.lines = lines.collect();
    }

    /// The region that it covers when it starts somewhere.
    #[must_use]
    pub fn region_at(&self, document: &Document, at: Corner) -> Option<Region> {
        let (piece, index) = find::measure(document, at.measure).ok()?;
        let piece = &document.pieces[piece];
        let times = Timeline::new(piece);
        let end = (times.starts[index] + at.at + self.length).min(times.end());
        let (last, to) = times.find_end(end);
        Some(Region {
            staves: self.staves(piece, at.staff).ok()?,
            from: (at.measure, at.at),
            to: (piece.measures[last].id, to),
        })
    }

    /// The staves that it goes on, as far as there are any.
    fn staves(&self, piece: &Piece, first: StaffId) -> Result<Vec<StaffId>, Refusal> {
        let row = piece.staves.iter().position(|own| own.id == first);
        let staves = piece.staves[row.ok_or(Refusal::Gone)?..].iter();
        Ok(staves.take(self.rows.len()).map(|own| own.id).collect())
    }

    pub(crate) fn paste(&self, change: &mut Change<'_>, at: Corner) -> Result<Written, Refusal> {
        let (piece, index) = find::moment(change.document(), at.measure, at.at)?;
        let start = Timeline::new(&change.document().pieces[piece]).starts[index] + at.at;
        self.write(change, (piece, at.staff), start, false)?;
        Ok((None, None))
    }

    pub(crate) fn insert(&self, change: &mut Change<'_>, at: Corner) -> Result<Written, Refusal> {
        let document = change.document();
        let (piece, index) = find::moment(document, at.measure, at.at)?;
        if let Some(meters) = &self.stack {
            measures::insert(change, at.measure, meters.len())?;
            set_meters(change, piece, index, meters);
            let measure = change.document().pieces[piece].measures[index].id;
            let staff = change.document().pieces[piece].staves.first();
            let staff = staff.ok_or(Refusal::Gone)?.id;
            return self.paste(
                change,
                Corner {
                    staff,
                    measure,
                    at: Fraction::ZERO,
                },
            );
        }
        // Everything after it moves along, up to the last note.
        let content = &document.pieces[piece];
        let staves = self.staves(content, at.staff)?;
        let times = Timeline::new(content);
        let last = content.measures.len() - 1;
        let following = Span {
            piece,
            staves,
            from: (index, at.at),
            to: (last, times.lengths[last]),
        };
        let start = times.starts[index] + at.at;
        let mut following = Self::of(document, &following, &times);
        following.trim();
        self.write(change, (piece, at.staff), start, false)?;
        if following.length > Fraction::ZERO {
            let start = start + self.length;
            following.write(change, (piece, at.staff), start, true)?;
        }
        Ok((None, None))
    }

    /// Takes the silence off its end.
    pub(crate) fn trim(&mut self) {
        for row in &mut self.rows {
            while row.items.pop_if(|item| item.node.is_plain_rest()).is_some() {}
        }
        let rows = self.rows.iter();
        let ends = rows.flat_map(|row| {
            // Marks and grace notes at the very end need a little time too.
            let moment = Fraction::new(1, 1024);
            let items = row.items.iter();
            let notes = items.map(move |item| item.at + item.node.length().max(moment));
            let expressions = row.expressions.iter().map(move |mark| mark.at + moment);
            let chords = row.chords.iter().map(move |mark| mark.at + moment);
            let texts = row.texts.iter().map(move |mark| mark.at + moment);
            notes.chain(expressions).chain(chords).chain(texts)
        });
        let lines = self.lines.iter();
        let lines = lines.flat_map(|line| [line.start, line.end]);
        let ends = ends.chain(lines.flatten().map(|(_, at)| at));
        self.length = ends.max().unwrap_or(Fraction::ZERO);
    }

    /// Writes it over what is there. Music that only moves stays itself, so that
    /// lines hold on to it.
    pub(crate) fn write(
        &self,
        change: &mut Change<'_>,
        (piece, staff): (usize, StaffId),
        start: Fraction,
        moves: bool,
    ) -> Result<(), Refusal> {
        if self.length <= Fraction::ZERO {
            return Err(Refusal::NothingToDo);
        }
        let staves = self.staves(&change.document().pieces[piece], staff)?;
        let mut times = Timeline::new(&change.document().pieces[piece]);
        let end = start + self.length;
        if end > times.end() {
            let last = times.lengths.len() - 1;
            let length = times.lengths[last];
            if length <= Fraction::ZERO {
                return Err(Refusal::TooLong);
            }
            let missing = (end - times.end()) / length;
            let count = missing.numerator().div_euclid(missing.denominator()) + 1;
            let is_exact = missing.denominator() == 1;
            let count = usize::try_from(count - i64::from(is_exact));
            let count = count.map_err(|_| Refusal::TooLong)?;
            let measure = change.document().pieces[piece].measures[last].id;
            measures::add(change, measure, count)?;
            times = Timeline::new(&change.document().pieces[piece]);
        }
        let span = Span {
            piece,
            staves: staves.clone(),
            from: times.find(start),
            to: times.find_end(end),
        };
        empty(change, &span, self.stack.is_some())?;

        let mut new_ids = BTreeMap::new();
        for (row, staff) in self.rows.iter().zip(&staves) {
            for item in &row.items {
                let mut item = item.clone();
                if !moves {
                    let ids = change.ids();
                    item.node.each(&mut |entry| {
                        let old = entry.id;
                        renew(entry, ids);
                        new_ids.insert(old, entry.id);
                    });
                }
                item.write(change, piece, *staff, &times, start)?;
            }
            row.write_marks(change, piece, *staff, &times, start, moves);
        }
        self.write_lines(change, piece, &staves, &times, start, moves, &new_ids);
        fill_with_rests(change, &span)
    }

    #[expect(clippy::too_many_arguments, reason = "all of it is about one place")]
    fn write_lines(
        &self,
        change: &mut Change<'_>,
        piece: usize,
        staves: &[StaffId],
        times: &Timeline,
        start: Fraction,
        moves: bool,
        new_ids: &BTreeMap<EntryId, EntryId>,
    ) {
        for copied in &self.lines {
            let is_held = |end: &Option<_>| end.is_none();
            if moves && is_held(&copied.start) && is_held(&copied.end) {
                // It is still there, and its notes are too.
                continue;
            }
            let anchor = |old: &Anchor, moment: Option<(usize, Fraction)>| match (old, moment) {
                (_, Some((row, at))) => {
                    let (index, at) = times.find_end(start + at);
                    Some(Anchor::Position(Position {
                        staff: *staves.get(row)?,
                        measure: change.document().pieces[piece].measures[index].id,
                        at,
                    }))
                }
                (Anchor::Entry(id), None) if moves => Some(Anchor::Entry(*id)),
                (Anchor::Entry(id), None) => new_ids.get(id).copied().map(Anchor::Entry),
                (Anchor::Position(_), None) => None,
            };
            let ends =
                anchor(&copied.line.start, copied.start).zip(anchor(&copied.line.end, copied.end));
            let Some((from, to)) = ends else {
                continue;
            };
            let mut line = Line {
                start: from,
                end: to,
                ..copied.line.clone()
            };
            if !moves {
                line.id = change.ids().next();
            }
            let lines = change.lines(piece);
            lines.retain(|own| own.id != line.id);
            lines.push(line);
        }
    }
}

/// The time signature of the whole score at a measure.
pub(crate) fn signature_at(piece: &Piece, index: usize) -> TimeSignature {
    let before = piece.measures[..=index].iter().rev();
    let latest = before.filter_map(|measure| measure.time.clone()).next();
    latest.unwrap_or_default()
}

/// Gives new measures the time that they were copied in. What follows them
/// stays in its own.
fn set_meters(change: &mut Change<'_>, piece: usize, first: usize, meters: &[Meter]) {
    let next = first + meters.len();
    let content = &change.document().pieces[piece];
    let old = content
        .measures
        .get(next)
        .map(|_| signature_at(content, next));
    for (index, meter) in (first..).zip(meters) {
        let is_other = signature_at(&change.document().pieces[piece], index) != meter.signature;
        let (measure, _) = change.measure(piece, index);
        measure.length = meter.length;
        if is_other {
            measure.time = Some(meter.signature.clone());
        }
    }
    if let Some(old) = old
        && signature_at(&change.document().pieces[piece], next) != old
    {
        change.measure(piece, next).0.time = Some(old);
    }
}

/// Fills up the measures of a span that have some music in a layer.
fn fill_with_rests(change: &mut Change<'_>, span: &Span) -> Result<(), Refusal> {
    let mut places = Vec::new();
    for (index, ..) in span.measures(change.document()) {
        let measure = change.document().pieces[span.piece].measures[index].id;
        for staff in &span.staves {
            places.extend((0..LAYERS).map(|layer| Place {
                layer,
                ..Place::new(*staff, measure, Fraction::ZERO)
            }));
        }
    }
    enter::fill_with_rests(change, &places)?;
    Ok(())
}

pub(crate) fn renew(entry: &mut Entry, ids: &mut Ids) {
    entry.id = ids.next();
    for note in &mut entry.notes {
        note.id = ids.next();
    }
    for mark in &mut entry.articulations {
        mark.id = ids.next();
    }
}

impl Row {
    fn add_music(
        &mut self,
        measure: &Measure,
        staff: StaffId,
        offset: Fraction,
        inside: impl Fn(Fraction) -> bool,
    ) {
        let Some(music) = measure.music.get(&staff) else {
            return;
        };
        for (layer, content) in music.layers.iter().enumerate() {
            let second = content.second.iter();
            let second = second.map(|passage| (true, passage.at, &passage.entries));
            for (second, start, entries) in
                std::iter::once((false, Fraction::ZERO, &content.first)).chain(second)
            {
                let group = Group::read(entries.clone());
                let inside = group.starts().filter(|(at, _)| inside(start + *at));
                self.items.extend(inside.map(|(at, node)| Item {
                    at: offset + start + at,
                    layer,
                    second,
                    node: node.clone(),
                }));
            }
        }
    }

    fn write_marks(
        &self,
        change: &mut Change<'_>,
        piece: usize,
        staff: StaffId,
        times: &Timeline,
        start: Fraction,
        moves: bool,
    ) {
        let scope = |old: Scope| match old {
            Scope::Staff(_) => Scope::Staff(staff),
            Scope::Piece => Scope::Piece,
        };
        for mark in &self.expressions {
            let (index, at) = times.find(start + mark.at);
            let (measure, ids) = change.measure(piece, index);
            measure.expressions.push(Expression {
                id: if moves { mark.id } else { ids.next() },
                scope: scope(mark.scope),
                at,
                ..mark.clone()
            });
        }
        for mark in &self.chords {
            let (index, at) = times.find(start + mark.at);
            let (measure, ids) = change.measure(piece, index);
            measure.chords.push(ChordSymbol {
                id: if moves { mark.id } else { ids.next() },
                staff,
                at,
                ..mark.clone()
            });
        }
        for mark in &self.texts {
            let (index, at) = times.find(start + mark.at);
            let (measure, ids) = change.measure(piece, index);
            measure.texts.push(MeasureText {
                id: if moves { mark.id } else { ids.next() },
                scope: scope(mark.scope),
                at,
                ..mark.clone()
            });
        }
    }
}

impl Item {
    /// Writes it at its time. A note that is longer than its measure goes on in
    /// the next, with a tie.
    fn write(
        self,
        change: &mut Change<'_>,
        piece: usize,
        staff: StaffId,
        times: &Timeline,
        start: Fraction,
    ) -> Result<(), Refusal> {
        let (index, at) = times.find(start + self.at);
        let place = |index: usize, at| Place {
            staff,
            measure: change.document().pieces[piece].measures[index].id,
            at,
            layer: self.layer,
            second: self.second,
        };
        let end = at + self.node.length();
        if end <= times.lengths[index] {
            put_node(change, place(index, at), self.node)?;
            return Ok(());
        }
        let is_rest = self.node.is_plain_rest();
        let Node::Entry(entry) = self.node else {
            // Nobody can write a tuplet over a barline.
            return Err(Refusal::NotPossible);
        };
        let mut parts = Vec::new();
        let (mut index, mut at, mut left) = (index, at, entry.duration.length());
        while left > Fraction::ZERO {
            let Some(length) = times.lengths.get(index) else {
                // A rest may be longer than the piece.
                break;
            };
            let to = (at + left).min(*length);
            let beats = change.document().pieces[piece]
                .time_at(staff, index)
                .beats();
            let durations = if is_rest {
                rests::fill(at, to, &beats)
            } else {
                rests::fill_note(at, to, &beats)
            };
            let durations = durations.ok_or(Refusal::NotPossible)?;
            left -= to - at;
            for duration in durations {
                parts.push((place(index, at), duration));
                at += duration.length();
            }
            (index, at) = (index + 1, Fraction::ZERO);
        }
        let last = parts.len().saturating_sub(1);
        for (number, (place, duration)) in parts.into_iter().enumerate() {
            let part = part(&entry, duration, number == 0, number == last, change.ids());
            if is_rest || number == 0 || !part.is_rest() {
                put_node(change, place, Node::Entry(Box::new(part)))?;
            }
        }
        Ok(())
    }
}

/// One of the tied notes that take the place of a longer one.
fn part(entry: &Entry, duration: Duration, first: bool, last: bool, ids: &mut Ids) -> Entry {
    let mut part = entry.clone();
    part.duration = duration;
    if !first {
        part.articulations.clear();
        part.lyrics.clear();
        renew(&mut part, ids);
        for note in &mut part.notes {
            note.tie_from_nowhere = false;
        }
    }
    if !last {
        for note in &mut part.notes {
            note.tie = Some(Default::default());
        }
    }
    part
}

pub(crate) fn clear(change: &mut Change<'_>, region: &Region) -> Result<Written, Refusal> {
    let span = region.find(change.document())?;
    let is_stack =
        span.is_whole_measures(change.document()) && span.has_all_staves(change.document());
    empty(change, &span, is_stack)?;
    fill_with_rests(change, &span)?;
    Ok((None, None))
}

/// Takes the music and the marks out of a span. Rests keep the time of a measure
/// that is only partly covered.
pub(crate) fn empty(change: &mut Change<'_>, span: &Span, is_stack: bool) -> Result<(), Refusal> {
    let measures: Vec<_> = span.measures(change.document()).collect();
    let mut covered = BTreeMap::new();
    for (index, from, to) in measures {
        if from >= to {
            continue;
        }
        let measure = &change.document().pieces[span.piece].measures[index];
        covered.insert(measure.id, (from, to));
        let length = change.document().pieces[span.piece].measure_length(index);
        let is_whole = from == Fraction::ZERO && to >= length;
        for staff in &span.staves {
            for layer in 0..LAYERS {
                let slot = Slot {
                    piece: span.piece,
                    measure: index,
                    staff: *staff,
                    layer,
                    passage: None,
                };
                empty_layer(change, slot, (from, to), is_whole)?;
            }
        }
        let inside = |at: Fraction| from <= at && at < to;
        let is_own = |scope: Scope| match scope {
            Scope::Staff(staff) => span.staves.contains(&staff),
            Scope::Piece => is_stack,
        };
        let (measure, _) = change.measure(span.piece, index);
        measure
            .expressions
            .retain(|mark| !(is_own(mark.scope) && inside(mark.at)));
        measure
            .texts
            .retain(|mark| !(is_own(mark.scope) && inside(mark.at)));
        measure
            .chords
            .retain(|mark| !(span.staves.contains(&mark.staff) && inside(mark.at)));
    }
    let is_covered = |anchor: &Anchor| {
        let Anchor::Position(position) = anchor else {
            return false;
        };
        let part = covered.get(&position.measure);
        span.staves.contains(&position.staff)
            && part.is_some_and(|(from, to)| *from <= position.at && position.at <= *to)
    };
    let goes = |line: &Line| is_covered(&line.start) && is_covered(&line.end);
    if change.document().pieces[span.piece].lines.iter().any(goes) {
        change.lines(span.piece).retain(|line| !goes(line));
    }
    Ok(())
}

fn empty_layer(
    change: &mut Change<'_>,
    slot: Slot,
    (from, to): (Fraction, Fraction),
    is_whole: bool,
) -> Result<(), Refusal> {
    let measure = &change.document().pieces[slot.piece].measures[slot.measure];
    let Some(music) = measure.music.get(&slot.staff) else {
        return Ok(());
    };
    if music.layers[slot.layer].is_empty() {
        return Ok(());
    }
    if is_whole {
        let (measure, _) = change.measure(slot.piece, slot.measure);
        measure.staff_mut(slot.staff).layers[slot.layer] = Default::default();
        return Ok(());
    }
    let passages = music.layers[slot.layer].second.len();
    // From the last, because empty ones go away.
    let passages = (0..passages).rev().map(Some).chain([None]);
    for passage in passages {
        let slot = Slot { passage, ..slot };
        let (start, entries) = slot.entries(change.document());
        if entries.is_empty() {
            continue;
        }
        change.entries(slot, |group, room, ids| {
            let inside = |at: Fraction| from <= start + at && start + at < to;
            let mut first = None;
            let mut last = 0;
            let mut ends = Fraction::ZERO;
            for (index, (at, node)) in group.starts().enumerate() {
                if inside(at) {
                    first.get_or_insert((index, at));
                    last = index + 1;
                    ends = at + node.length();
                }
            }
            let Some((first, begins)) = first else {
                return Ok(());
            };
            let rests = room.rests(begins, ends, ids)?;
            group.nodes.splice(first..last, rests);
            if group.is_rest() {
                group.nodes.clear();
            }
            Ok(())
        })?;
    }
    Ok(())
}

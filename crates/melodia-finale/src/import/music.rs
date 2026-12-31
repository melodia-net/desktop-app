use std::collections::HashMap;

use melodia_model::{
    AccidentalDisplay, Alteration, Articulation, ArticulationKind, Beam, Clef, ClefChange, Element,
    Entry, Fraction, Grace, Handle, KeyChange, LyricConnection, LyricLine, Note, NoteHead,
    NoteValue, Passage, Piece, Pitch, Placement, StaffId, StemDirection, Step, Syllable, Text, Tie,
    TimeSignature, Tremolo, Tuplet, TupletBracket, TupletNumber, timed,
};

use super::symbols::{Mark, duration, mark, note_head, squeezed};
use super::{EDU_PER_WHOLE, ImportedClef, Importer, offset, small, staves};
use crate::Loss;
use crate::exchange::{self, Cell};

impl Importer<'_> {
    pub(super) fn music(&mut self, piece: &mut Piece) {
        let score = self.score;
        for entry in score
            .cells
            .iter()
            .flat_map(|cell| &cell.layers)
            .flat_map(|layer| &layer.entries)
        {
            let id = self.ids.next();
            self.entries.insert(entry.id, id);
        }
        let cells: HashMap<(i64, i64), &Cell> = score
            .cells
            .iter()
            .map(|cell| ((cell.staff, cell.measure), cell))
            .collect();
        let owners = staves::owners(piece);
        let starts = piece.measure_starts();
        for (order, source) in score.staves.iter().enumerate() {
            let mut state = StaffState {
                source,
                id: piece.staves[order].id,
                clef: piece.staves[order].clef,
                key: None,
                time: None,
            };
            // What the whole score has, for staves with a key of their own.
            let (mut key, mut time) = (KeyChange::default(), TimeSignature::default());
            for (index, measure) in score.measures.iter().enumerate() {
                key = piece.measures[index].key.unwrap_or(key);
                if let Some(changed) = &piece.measures[index].time {
                    time = changed.clone();
                }
                let cell = cells.get(&(source.id, measure.id)).copied();
                self.own_signatures(piece, index, &mut state, cell, (key, &time));
                if let Some(cell) = cell {
                    self.clef_changes(piece, index, &mut state, cell);
                    let length = starts[index + 1] - starts[index];
                    self.layers(piece, (index, length), &state, cell, &owners);
                }
            }
        }
    }

    /// A staff can have a key or time signature of its own. Finale says so in
    /// each measure, and Melodia where it changes.
    fn own_signatures(
        &mut self,
        piece: &mut Piece,
        index: usize,
        state: &mut StaffState,
        cell: Option<&Cell>,
        (key, time): (KeyChange, &TimeSignature),
    ) {
        let own_key = cell
            .and_then(|cell| cell.key.as_ref())
            .map(|own| KeyChange {
                key: self.key(own),
                hidden: own.none,
            });
        let own_time = cell
            .and_then(|cell| cell.time.as_ref())
            .map(|own| self.time(own).time);
        if own_key.is_some() || state.key.is_some() {
            let now = own_key.unwrap_or(key);
            if state.key != Some(now) {
                piece.measures[index].staff_mut(state.id).key = Some(now);
                state.key = Some(now);
            }
        }
        if own_time.is_some() || state.time.is_some() {
            let now = own_time.unwrap_or_else(|| time.clone());
            if state.time.as_ref() != Some(&now) {
                piece.measures[index].staff_mut(state.id).time = Some(now.clone());
                state.time = Some(now);
            }
        }
    }

    fn clef_changes(
        &mut self,
        piece: &mut Piece,
        index: usize,
        state: &mut StaffState,
        cell: &Cell,
    ) {
        for change in &cell.clefs {
            let ImportedClef { clef, blank } = self.clef(change.clef);
            let Some((_, at)) = self.moment(cell.measure, change.at) else {
                continue;
            };
            let hidden = blank || change.show == Some(false);
            if index == 0 && at == Fraction::ZERO {
                if let Some(staff) = piece.staves.iter_mut().find(|staff| staff.id == state.id) {
                    staff.clef = clef;
                }
            } else if state.clef != clef || change.show == Some(true) {
                let music = piece.measures[index].staff_mut(state.id);
                music.clefs.push(ClefChange { at, clef, hidden });
            }
            state.clef = clef;
        }
    }

    fn layers(
        &mut self,
        piece: &mut Piece,
        (index, length): (usize, Fraction),
        state: &StaffState,
        cell: &Cell,
        owners: &HashMap<StaffId, melodia_model::InstrumentId>,
    ) {
        for source in &cell.layers {
            let [only] = source.entries.as_slice() else {
                self.layer(piece, index, state, source, owners);
                continue;
            };
            if !only.whole_measure || only.voice2 {
                self.layer(piece, index, state, source, owners);
            } else if only.hidden || cell.layers.len() > 1 {
                // An empty measure gets a whole rest by itself, so only write
                // out a rest that is different.
                let rests = self.rests(length, only.hidden);
                if let Some(layer) = layer(piece, index, state.id, source.layer) {
                    layer.first = rests;
                }
            }
        }
    }

    /// Rests that fill a stretch of time.
    fn rests(&mut self, length: Fraction, hidden: bool) -> Vec<Entry> {
        let mut rests = Vec::new();
        let mut left = length;
        while left > Fraction::ZERO {
            let duration = melodia_model::Duration::from_length(left).or_else(|| {
                let values = NoteValue::ALL.into_iter().rev();
                let mut fitting = values.filter(|value| value.length() <= left);
                fitting.next().map(Into::into)
            });
            let Some(duration) = duration else {
                self.lose(Loss::Timing);
                break;
            };
            left -= duration.length();
            let mut rest = Entry::rest(self.ids.next(), duration);
            rest.hidden = hidden;
            rests.push(rest);
        }
        // Rests that follow each other go from short to long, like a pickup.
        rests.reverse();
        rests
    }

    fn layer(
        &mut self,
        piece: &mut Piece,
        index: usize,
        state: &StaffState,
        source: &exchange::Layer,
        owners: &HashMap<StaffId, melodia_model::InstrumentId>,
    ) {
        let skipped = self.measures[index].skipped;
        let tuplets = if arithmetic_fits(source) {
            self.tuplets(source)
        } else {
            self.lose(Loss::Tuplet);
            HashMap::new()
        };
        let mut first: Vec<Entry> = Vec::new();
        let mut second: Vec<Passage> = Vec::new();
        // When Finale has each entry, to check the result.
        let mut expected: Vec<Fraction> = Vec::new();
        let mut second_end = None;
        for (order, entry) in source.entries.iter().enumerate() {
            let at = entry.at.0 - skipped;
            let mut made = self.entry(entry, state, owners);
            if let Some(tuplets) = tuplets.get(&order) {
                made.tuplets.clone_from(&tuplets.written);
                if let Some(written) = tuplets.tremolo {
                    let beams = made.duration.value.flags();
                    made.duration = written;
                    made.tremolo = Some(Tremolo::WithNext(beams));
                }
            }
            if let Some(written) = tremolo_end(&tuplets, order) {
                made.duration = written;
            } else if made.tremolo.is_none() && made.grace.is_none() {
                self.squeeze(entry, &mut made);
            }
            if entry.voice2 {
                let follows = order > 0 && source.entries[order - 1].voice2;
                match second.last_mut() {
                    Some(passage) if follows || second_end == Some(at) => {
                        passage.entries.push(made);
                    }
                    _ => second.push(Passage {
                        at: at.max(Fraction::ZERO),
                        entries: vec![made],
                    }),
                }
                second_end = Some(at + entry.lasts.0);
            } else {
                if first.is_empty() && at > Fraction::ZERO {
                    first = self.rests(at, true);
                    expected.extend(timed(Fraction::ZERO, &first).iter().map(|rest| rest.at));
                }
                first.push(made);
                expected.push(at);
            }
        }
        let times = timed(Fraction::ZERO, &first);
        if times.iter().zip(&expected).any(|(time, at)| time.at != *at) {
            self.lose(Loss::Timing);
        }
        if let Some(layer) = layer(piece, index, state.id, source.layer) {
            layer.first = first;
            layer.second = second;
        }
    }

    /// Makes an entry with an odd duration last as long as in Finale.
    fn squeeze(&mut self, source: &exchange::Entry, entry: &mut Entry) {
        if duration(source.edu).1 {
            return;
        }
        if let Some((written, tuplet)) = squeezed(source.edu) {
            entry.duration = written;
            entry.tuplets.push(tuplet);
        }
        // Its exact shape matters only where it can be seen.
        if !source.hidden {
            self.lose(Loss::Duration);
        }
    }

    fn entry(
        &mut self,
        source: &exchange::Entry,
        state: &StaffState,
        owners: &HashMap<StaffId, melodia_model::InstrumentId>,
    ) -> Entry {
        let id = self.entries[&source.id];
        let (duration, _) = duration(source.edu);
        let notes = source.notes.iter();
        let notes = notes
            .map(|note| self.note(note, state, owners))
            .collect::<Vec<_>>();
        let mut entry = if source.rest {
            Entry::rest(id, duration)
        } else {
            Entry::chord(id, duration, notes)
        };
        entry.grace = source.grace.map(|_| Grace {
            slashed: source.slash,
        });
        let stem = source.stem.as_ref().or(state.source.stems.as_ref());
        entry.stem = match stem.map(String::as_str) {
            Some("up") => StemDirection::Up,
            Some("down") => StemDirection::Down,
            _ => StemDirection::Auto,
        };
        if duration.value.flags() > 0 {
            entry.beam = match source.beam_break {
                _ if !source.beam_left => Beam::Break,
                Some(first) if first > 1 => Beam::Partial(small(first - 1)),
                _ => Beam::Join,
            };
        }
        // From the top line to the middle line.
        entry.rest_position = source.rest_position.map(|place| small(place + 4));
        entry.size = source
            .percent
            .map_or(100, |size| small::<u16>(size).clamp(1, 1000));
        entry.hidden = source.hidden;
        if source.dx != 0 {
            self.adjust(Element::Entry(id), Handle::Whole, [source.dx, 0]);
        }
        for used in &source.articulations {
            self.articulation(used, &mut entry);
        }
        for lyric in &source.lyrics {
            let syllable = syllable(lyric);
            if let Some(moved) = lyric.offset {
                self.adjust(Element::Lyric(id, syllable.line), Handle::Whole, moved);
            }
            entry.lyrics.push(syllable);
        }
        entry
    }

    fn note(
        &mut self,
        source: &exchange::Note,
        state: &StaffState,
        owners: &HashMap<StaffId, melodia_model::InstrumentId>,
    ) -> Note {
        let mut note = Note::new(self.ids.next(), pitch(source.pitch));
        note.tie = source.tie.then(|| Tie {
            placement: placement(source.tie_side.as_deref()),
            let_ring: source.tie_to_nothing,
        });
        note.tie_from_nowhere = source.tie_from_nothing;
        note.accidental = match source.accidental {
            Some(false) => AccidentalDisplay::Hidden,
            _ if source.parentheses => AccidentalDisplay::Parenthesised,
            Some(true) => AccidentalDisplay::Shown,
            // Finale takes a note at the end of a tie as known, whatever came before.
            None if source.tie_from_nothing => AccidentalDisplay::Hidden,
            None => AccidentalDisplay::Auto,
        };
        if let Some(head) = &source.head {
            note.head = note_head(head).unwrap_or_else(|| {
                self.lose(Loss::NoteHead);
                NoteHead::Normal
            });
        }
        if let Some(number) = source.staff {
            let other = self.staff(number);
            let owner = |staff: StaffId| owners.get(&staff);
            note.cross_staff = other.filter(|&other| owner(other) == owner(state.id));
            if note.cross_staff.is_none() {
                self.lose(Loss::CrossStaff);
            }
        }
        if (source.dx, source.dy) != (0, 0) {
            let moved = [source.dx, source.dy];
            self.adjust(Element::Note(note.id), Handle::Whole, moved);
        }
        note
    }

    fn articulation(&mut self, used: &exchange::ArticulationUse, entry: &mut Entry) {
        if used.hidden {
            return;
        }
        let definitions = &self.score.articulations;
        let found = definitions
            .iter()
            .find(|definition| definition.id == used.def)
            .and_then(|definition| match used.alternate {
                true => definition.alternate.as_ref(),
                false => definition.main.as_ref(),
            })
            .and_then(mark);
        match found {
            Some(Mark::Tremolo(strokes)) => entry.tremolo = Some(Tremolo::Repeated(strokes)),
            Some(Mark::Articulations(kinds)) => {
                for kind in kinds {
                    let id = self.ids.next();
                    let mut placement = match used.above {
                        Some(true) => Placement::Above,
                        Some(false) => Placement::Below,
                        None => Placement::Auto,
                    };
                    // Finale's own place for these is on the note, so everyone
                    // moves them to where they belong.
                    let is_beside = matches!(
                        kind,
                        ArticulationKind::Arpeggio(_)
                            | ArticulationKind::BreathMark
                            | ArticulationKind::Caesura
                    );
                    if let Some(moved) = used.offset.filter(|_| !is_beside) {
                        let usual = self.usual.marks.get(&used.def);
                        let moved = beyond(moved, usual.copied().unwrap_or_default());
                        let element = Element::Mark(id);
                        placement = self.adjust_or_turn(element, moved, placement);
                    }
                    entry.articulations.push(Articulation {
                        id,
                        kind,
                        placement,
                        joins_below: false,
                    });
                }
            }
            None => self.lose(Loss::Articulation),
        }
    }

    pub(super) fn adjust(&mut self, element: Element, handle: Handle, moved: exchange::Offset) {
        self.adjustments.set(element, handle, offset(moved));
    }

    /// Moves something in one linked part. There, no distance means that a move
    /// in the score does not count.
    pub(super) fn adjust_in_part(
        &mut self,
        part: i64,
        element: Element,
        handle: Handle,
        moved: exchange::Offset,
    ) {
        let moves = self.in_parts.entry(part).or_default();
        moves.set(element, handle, offset(moved));
    }

    /// Moves something at a note. When it was moved so far that it is on the
    /// other side, that side is what counts.
    fn adjust_or_turn(
        &mut self,
        element: Element,
        [x, y]: exchange::Offset,
        placement: Placement,
    ) -> Placement {
        // A space and a half.
        const FAR: i64 = 36;
        if y.abs() > FAR {
            return if y > 0 {
                Placement::Above
            } else {
                Placement::Below
            };
        }
        if [x, y] != [0, 0] {
            self.adjust(element, Handle::Whole, [x, y]);
        }
        placement
    }

    /// The tuplets of a layer, by the entry they start on.
    fn tuplets(&mut self, layer: &exchange::Layer) -> HashMap<usize, Tuplets> {
        let mut result: HashMap<usize, Tuplets> = HashMap::new();
        let mut sources: Vec<_> = layer.tuplets.iter().collect();
        // From the outside in.
        sources.sort_by_key(|tuplet| (tuplet.first, std::cmp::Reverse(tuplet.last)));
        for source in sources {
            // Grace notes before it take no part.
            let first = (source.first..=source.last)
                .take(layer.entries.len())
                .find(|&order| {
                    let entry = layer.entries.get(order);
                    entry.is_some_and(|entry| entry.grace.is_none())
                });
            let (Some(first), Some(mut tuplet)) = (first, tuplet(source)) else {
                self.lose(Loss::Tuplet);
                continue;
            };
            let here = result.entry(first).or_default();
            if source.tremolo && source.last == source.first + 1 {
                // Finale writes two quick notes and squeezes them into the time.
                // Musicians write each with the value of the whole tremolo.
                let whole = source.in_place_of.saturating_mul(source.in_place_of_edu);
                if let (written, true) = duration(whole) {
                    here.tremolo = Some(written);
                    here.end = Some(source.last);
                    here.written.push(Tuplet {
                        number: TupletNumber::Hidden,
                        bracket: TupletBracket::Hidden,
                        ..Tuplet::new(2, 1, written)
                    });
                    continue;
                }
            }
            if let Some(moved) = source.offset {
                let order = small(i64::try_from(here.written.len()).unwrap_or(0));
                let entry = self.entries[&layer.entries[first].id];
                let moved = beyond(moved, self.usual.tuplet);
                let element = Element::Tuplet(entry, order);
                tuplet.placement = self.adjust_or_turn(element, moved, tuplet.placement);
            }
            here.written.push(tuplet);
        }
        result
    }
}

/// The offsets that nobody chose. A file keeps the distance that all tuplets
/// have, or all marks of a kind, with each of them.
#[derive(Default)]
pub(super) struct Usual {
    tuplet: exchange::Offset,
    /// By the number of the kind.
    marks: HashMap<i64, exchange::Offset>,
}

impl Usual {
    pub(super) fn new(score: &exchange::Score) -> Self {
        let layers = || score.cells.iter().flat_map(|cell| &cell.layers);
        let tuplets = layers().flat_map(|layer| &layer.tuplets);
        let mut kinds: HashMap<i64, Vec<exchange::Offset>> = HashMap::new();
        let entries = layers().flat_map(|layer| &layer.entries);
        for used in entries.flat_map(|entry| &entry.articulations) {
            let offsets = kinds.entry(used.def).or_default();
            offsets.push(used.offset.unwrap_or_default());
        }
        let marks = kinds.into_iter();
        Self {
            // Finale's own distance.
            tuplet: most_common(tuplets.filter_map(|tuplet| tuplet.offset)).unwrap_or([0, 18]),
            marks: marks
                .filter_map(|(kind, offsets)| Some((kind, most_common(offsets.into_iter())?)))
                .collect(),
        }
    }
}

/// The offset that at least three and more than half of them have.
fn most_common(offsets: impl Iterator<Item = exchange::Offset>) -> Option<exchange::Offset> {
    let mut counts: HashMap<exchange::Offset, usize> = HashMap::new();
    let mut all = 0;
    for offset in offsets {
        *counts.entry(offset).or_default() += 1;
        all += 1;
    }
    let (offset, count) = counts.into_iter().max_by_key(|&(_, count)| count)?;
    (count >= 3 && count * 2 > all).then_some(offset)
}

const fn beyond([x, y]: exchange::Offset, usual: exchange::Offset) -> exchange::Offset {
    [x - usual[0], y - usual[1]]
}

/// What a staff has at the measure that is being read.
struct StaffState<'a> {
    source: &'a exchange::Staff,
    id: StaffId,
    clef: Clef,
    /// Its own key and time signature, once it has one.
    key: Option<KeyChange>,
    time: Option<TimeSignature>,
}

/// The tuplets that start on one entry.
#[derive(Default)]
struct Tuplets {
    written: Vec<Tuplet>,
    /// The value that both notes of a tremolo are written with.
    tremolo: Option<melodia_model::Duration>,
    /// The second note of the tremolo.
    end: Option<usize>,
}

fn tremolo_end(tuplets: &HashMap<usize, Tuplets>, order: usize) -> Option<melodia_model::Duration> {
    let started = tuplets.get(&order.checked_sub(1)?)?;
    (started.end == Some(order)).then_some(started.tremolo)?
}

fn tuplet(source: &exchange::Tuplet) -> Option<Tuplet> {
    const MOST: i64 = 1000;
    if !(1..=MOST).contains(&source.number) || !(0..=MOST).contains(&source.in_place_of) {
        return None;
    }
    let (unit, exact) = duration(source.number_edu);
    let (normal_unit, normal_exact) = duration(source.in_place_of_edu);
    if !exact || !normal_exact {
        return None;
    }
    Some(Tuplet {
        count: small(source.number),
        unit,
        normal_count: small(source.in_place_of),
        normal_unit,
        number: match source.shows.as_str() {
            "nothing" => TupletNumber::Hidden,
            _ if source.hidden => TupletNumber::Hidden,
            "number" => TupletNumber::Count,
            _ => TupletNumber::Ratio,
        },
        bracket: match (source.bracket.as_str(), source.bracket_when.as_str()) {
            _ if source.hidden => TupletBracket::Hidden,
            ("none", _) => TupletBracket::Hidden,
            (_, "always") => TupletBracket::Shown,
            _ => TupletBracket::Auto,
        },
        placement: placement(Some(source.side.as_str())),
    })
}

/// Whether the times inside these tuplets stay within what fractions can hold.
/// Only a damaged file has tuplets that do not.
fn arithmetic_fits(layer: &exchange::Layer) -> bool {
    const LIMIT: i64 = 1 << 56;
    // One number that every ratio's denominator divides. Nested tuplets multiply.
    let mut common = 1_i64;
    for ratio in layer.tuplets.iter().filter_map(tuplet) {
        let denominator = ratio.ratio().denominator();
        let shared = Fraction::new(common, denominator).denominator();
        match common.checked_mul(shared) {
            Some(product) if product < LIMIT => common = product,
            _ => return false,
        }
    }
    let depth = (0..layer.entries.len())
        .map(|order| {
            let around = |tuplet: &&exchange::Tuplet| (tuplet.first..=tuplet.last).contains(&order);
            layer.tuplets.iter().filter(around).count()
        })
        .max()
        .unwrap_or(0);
    // Odd durations bring one more ratio, with a power of two below it.
    let odd = layer.entries.iter().any(|entry| !duration(entry.edu).1);
    let mut product = 4 * EDU_PER_WHOLE * if odd { 1 << 17 } else { 1 };
    for _ in 0..depth {
        match product.checked_mul(common) {
            Some(larger) if larger < LIMIT => product = larger,
            _ => return false,
        }
    }
    true
}

fn layer(
    piece: &mut Piece,
    index: usize,
    staff: StaffId,
    number: usize,
) -> Option<&mut melodia_model::Layer> {
    let layers = &mut piece.measures[index].staff_mut(staff).layers;
    layers.get_mut(number.checked_sub(1)?)
}

pub(super) fn placement(side: Option<&str>) -> Placement {
    match side {
        Some("above") => Placement::Above,
        Some("below") => Placement::Below,
        _ => Placement::Auto,
    }
}

fn pitch([step, octave, alteration]: [i64; 3]) -> Pitch {
    Pitch::new(
        self::step(step),
        Alteration::semitones(small(alteration.clamp(-12, 12))),
        small(octave),
    )
}

pub(super) fn step(from_c: i64) -> Step {
    let index = usize::try_from(from_c.rem_euclid(7)).unwrap_or(0);
    Step::ALL[index]
}

fn syllable(source: &exchange::Lyric) -> Syllable {
    let number = small(source.number);
    let line = match source.kind.as_str() {
        "chorus" => LyricLine::Chorus(number),
        "section" => LyricLine::Section(number),
        _ => LyricLine::Verse(number),
    };
    let shown = source.shown_number.trim();
    let numbered = shown == format!("{number}.");
    let text = if shown.is_empty() || numbered {
        source.text.clone()
    } else {
        // Some other number before the first word.
        format!("{shown} {}", source.text)
    };
    let connection = if source.hyphen_after {
        LyricConnection::Hyphen
    } else if source.extends_to.is_some() {
        LyricConnection::Extender
    } else {
        LyricConnection::End
    };
    Syllable {
        numbered,
        ..Syllable::new(line, Text::plain(text), connection)
    }
}

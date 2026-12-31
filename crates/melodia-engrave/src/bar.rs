//! Prepares one measure: which notes, accidentals, stems and beams it has.

use std::collections::HashMap;

use melodia_model::{
    Anchor, Beam, Clef, ClefChange, Document, Engraving, Entry, EntryId, Fraction, KeySignature,
    Layout, Length, Line, LineKind, MeasureId, NoteId, NoteValue, Piece, Pitch, StaffId,
    TimeSignature, TimedEntry, timed,
};

use crate::chord::{self, Chord, Head};
use crate::ink::{Rect, sp, symbol_box, y_of};
use crate::lyrics::{self, Song};

/// What does not change while a piece is laid out.
pub(crate) struct Context<'a> {
    pub(crate) document: &'a Document,
    pub(crate) piece: &'a Piece,
    pub(crate) layout: &'a Layout,
    /// The staves that this layout shows, from the top.
    pub(crate) staves: Vec<StaffId>,
    /// What each tied note leads to.
    pub(crate) ties: HashMap<NoteId, NoteId>,
    /// The earlier notes that notes are tied to.
    pub(crate) tied: HashMap<NoteId, NoteId>,
    /// The staff and the time of every entry.
    pub(crate) entries: HashMap<EntryId, (StaffId, Fraction)>,
    /// When each measure starts.
    pub(crate) starts: Vec<Fraction>,
    measures: HashMap<MeasureId, usize>,
    /// The lines whose two ends are in the piece.
    pub(crate) lines: Vec<PlacedLine<'a>>,
    pub(crate) song: Song,
    octaves: Vec<OctaveLine>,
}

/// A line and when it starts and ends, from the start of the piece.
pub(crate) struct PlacedLine<'a> {
    pub(crate) line: &'a Line,
    pub(crate) staff: StaffId,
    pub(crate) start: Fraction,
    pub(crate) end_staff: StaffId,
    pub(crate) end: Fraction,
}

/// A stretch of a staff that is written in another octave.
struct OctaveLine {
    staff: StaffId,
    from: Fraction,
    /// Not part of it, unless `last` is set.
    to: Fraction,
    last: bool,
    octaves: i32,
}

impl<'a> Context<'a> {
    pub(crate) fn new(document: &'a Document, piece: &'a Piece, layout: &'a Layout) -> Self {
        let chosen = layout.pieces.get(&piece.id);
        let staves = chosen
            .and_then(|chosen| chosen.staves.clone())
            .unwrap_or_else(|| piece.staves.iter().map(|staff| staff.id).collect());
        let starts = piece.measure_starts();
        let song = lyrics::follow(piece, &starts);
        let mut context = Self {
            document,
            piece,
            layout,
            staves,
            ties: HashMap::new(),
            tied: HashMap::new(),
            entries: HashMap::new(),
            starts,
            measures: (0..)
                .zip(&piece.measures)
                .map(|(i, own)| (own.id, i))
                .collect(),
            lines: Vec::new(),
            song,
            octaves: Vec::new(),
        };
        context.index();
        context
    }

    /// Like the one of the piece, but quick.
    pub(crate) fn measure_index(&self, id: MeasureId) -> Option<usize> {
        self.measures.get(&id).copied()
    }

    pub(crate) fn engraving(&self) -> &'a Engraving {
        &self.document.styles.engraving
    }

    /// Finds what every tie leads to, and where lines are.
    fn index(&mut self) {
        type Place = (StaffId, Pitch, Fraction);
        let mut notes: HashMap<Place, NoteId> = HashMap::new();
        let mut waiting: Vec<(NoteId, Place)> = Vec::new();
        let mut entries: HashMap<EntryId, (StaffId, Fraction)> = HashMap::new();
        for (measure, &start) in self.piece.measures.iter().zip(&self.starts) {
            for (&staff, music) in &measure.music {
                for (at, passage) in music.layers.iter().flat_map(|layer| layer.passages()) {
                    for TimedEntry { entry, at, length } in timed(at, passage) {
                        let from = start + at;
                        entries.insert(entry.id, (staff, from));
                        for note in &entry.notes {
                            let on = note.cross_staff.unwrap_or(staff);
                            if entry.grace.is_none() {
                                notes.insert((on, note.pitch, from), note.id);
                            }
                            if note.tie.is_some_and(|tie| !tie.let_ring) {
                                waiting.push((note.id, (on, note.pitch, from + length)));
                            }
                        }
                    }
                }
            }
        }
        for (note, place) in waiting {
            if let Some(&target) = notes.get(&place) {
                self.ties.insert(note, target);
                self.tied.insert(target, note);
            }
        }
        let piece = self.piece;
        for line in &piece.lines {
            let place = |anchor| match anchor {
                Anchor::Entry(entry) => entries.get(&entry).copied(),
                Anchor::Position(position) => {
                    let index = self.measure_index(position.measure)?;
                    Some((position.staff, self.starts[index] + position.at))
                }
            };
            let Some((staff, from)) = place(line.start) else {
                continue;
            };
            let Some((end_staff, to)) = place(line.end) else {
                continue;
            };
            self.lines.push(PlacedLine {
                line,
                staff,
                start: from,
                end_staff,
                end: to,
            });
            if let LineKind::Octave(octaves) = line.kind {
                self.octaves.push(OctaveLine {
                    staff,
                    from,
                    to,
                    last: matches!(line.end, Anchor::Entry(_)),
                    octaves: i32::from(octaves),
                });
            }
        }
        self.entries = entries;
    }

    fn octaves_at(&self, staff: StaffId, at: Fraction) -> i32 {
        let covers = |line: &&OctaveLine| {
            line.staff == staff && line.from <= at && (at < line.to || (line.last && at == line.to))
        };
        let lines = self.octaves.iter().filter(covers);
        lines.map(|line| line.octaves).sum()
    }
}

/// One measure, ready to be spaced.
pub(crate) struct Bar<'a> {
    pub(crate) index: usize,
    pub(crate) staves: Vec<BarStaff<'a>>,
    /// A time signature to show before the notes.
    pub(crate) time: Option<&'a TimeSignature>,
    /// Whether any staff shows a new key.
    pub(crate) new_key: bool,
}

/// One staff in one measure.
pub(crate) struct BarStaff<'a> {
    pub(crate) id: StaffId,
    /// From sounding to written notes.
    pub(crate) transposition: melodia_model::Interval,
    pub(crate) chords: Vec<Chord<'a>>,
    /// Groups of beamed chords, as places in `chords`.
    pub(crate) beams: Vec<Vec<usize>>,
    /// The clef before the first note.
    pub(crate) clef: Clef,
    /// Clefs that change within the measure or right before it.
    pub(crate) clefs: Vec<ClefChange>,
    pub(crate) key: KeySignature,
    /// The key before, when a new one starts here.
    pub(crate) old_key: Option<KeySignature>,
    /// The measure is empty and shows a rest in its middle.
    pub(crate) whole_rest: bool,
}

/// What a staff is in at the end of a measure.
#[derive(Clone, Copy)]
pub(crate) struct StaffState {
    pub(crate) clef: Clef,
    pub(crate) key: Option<KeySignature>,
}

impl<'a> Bar<'a> {
    pub(crate) fn prepare(context: &Context<'a>, index: usize, states: &mut [StaffState]) -> Self {
        let measure = &context.piece.measures[index];
        let staves: Vec<BarStaff<'a>> = context
            .staves
            .iter()
            .zip(states)
            .map(|(&staff, state)| BarStaff::prepare(context, index, staff, state))
            .collect();
        Self {
            index,
            new_key: staves.iter().any(|staff| staff.old_key.is_some()),
            staves,
            time: measure.time.as_ref(),
        }
    }
}

impl<'a> BarStaff<'a> {
    fn prepare(context: &Context<'a>, index: usize, id: StaffId, state: &mut StaffState) -> Self {
        let measure = &context.piece.measures[index];
        let music = measure.music.get(&id);
        let engraving = context.engraving();
        let styles = &context.document.styles;

        let transposition = if context.layout.concert_pitch {
            melodia_model::Interval::UNISON
        } else {
            context
                .piece
                .transposition_at(styles, id, index, Fraction::ZERO)
        };
        let key = context.piece.key_at(id, index).transposed(transposition);
        let old_key = state.key.replace(key).filter(|&old| old != key);

        let clefs = music.map(|music| music.clefs.clone()).unwrap_or_default();
        let before = state.clef;
        let clef_at = |at: Fraction| {
            let current = clefs.iter().rev().find(|change| change.at <= at);
            current.map_or(before, |change| change.clef)
        };
        let clef = clef_at(Fraction::ZERO);
        state.clef = clefs.last().map_or(before, |change| change.clef);

        let length = context.piece.measure_length(index);
        let mut staff = Self {
            id,
            chords: Vec::new(),
            beams: Vec::new(),
            transposition,
            clef,
            clefs: Vec::new(),
            key,
            old_key,
            whole_rest: false,
        };
        let start = context.starts[index];
        let mut voices: Vec<std::ops::Range<usize>> = Vec::new();
        for (layer, music) in music
            .into_iter()
            .flat_map(|music| music.layers.iter().enumerate())
        {
            for (number, (at, entries)) in music.passages().enumerate() {
                let is_second = number > 0 || music.first.is_empty();
                let voice = layer * 2 + usize::from(is_second);
                let first = staff.chords.len();
                staff.add_voice(entries, at, voice, engraving, |note: &Pitch, at| {
                    let written = note.transposed(transposition);
                    let octaves = context.octaves_at(id, start + at);
                    let diatonic = written.diatonic() - octaves * 7;
                    (diatonic - clef_at(at).bottom_line() - 4, written)
                });
                voices.push(first..staff.chords.len());
            }
        }
        let is_whole = |chord: &Chord<'_>| {
            chord.heads.is_empty() && chord.length == length && !chord.is_hidden
        };
        if staff.chords.is_empty() || (staff.chords.len() == 1 && is_whole(&staff.chords[0])) {
            staff.chords.clear();
            staff.whole_rest = true;
        }
        staff.clefs = clefs;
        if staff.whole_rest {
            return staff;
        }

        staff.find_sides();
        let grouping = Grouping::new(context, id, index);
        for voice in voices {
            staff.find_beams(voice, &grouping);
        }
        staff.turn_stems(engraving);
        staff.merge_rests();
        staff.separate_voices();
        staff.find_accidentals(context, transposition, index);
        staff.finish_columns(engraving);
        staff
    }

    /// Turns the entries of one voice into chords with the places of their
    /// notes. Grace notes go with the chord they lead to.
    fn add_voice(
        &mut self,
        entries: &'a [Entry],
        at: Fraction,
        voice: usize,
        engraving: &Engraving,
        place: impl Fn(&Pitch, Fraction) -> (i32, Pitch),
    ) {
        let mut graces: Vec<Chord<'a>> = Vec::new();
        for TimedEntry { entry, at, length } in timed(at, entries) {
            let mut chord = Chord::new(entry, voice, at, length);
            for note in &entry.notes {
                let (position, _) = place(&note.pitch, at);
                chord.heads.push(Head {
                    note,
                    position,
                    symbol: chord::head_symbol(entry.duration.value, note.head),
                    x: Length::ZERO,
                    accidental: None,
                });
            }
            chord.heads.sort_by_key(|head| head.position);
            if entry.grace.is_some() {
                let size = u32::from(entry.size) * u32::from(engraving.grace_size) / 100;
                chord.size = u16::try_from(size).unwrap_or(engraving.grace_size);
                graces.push(chord);
                continue;
            }
            chord.graces = std::mem::take(&mut graces);
            self.chords.push(chord);
        }
    }

    /// Voices that sound together keep to their own side.
    fn find_sides(&mut self) {
        let spans: Vec<(usize, Fraction, Fraction)> = self
            .chords
            .iter()
            .filter(|chord| !chord.is_hidden)
            .map(|chord| (chord.layer, chord.at, chord.at + chord.length))
            .collect();
        for chord in &mut self.chords {
            let end = chord.at + chord.length;
            let shared = spans
                .iter()
                .any(|&(voice, from, to)| voice != chord.layer && from < end && to > chord.at);
            if shared {
                let (layer, second) = (chord.layer / 2, chord.layer % 2);
                chord.side = Some((layer + second).is_multiple_of(2));
            }
        }
    }

    fn find_beams(&mut self, voice: std::ops::Range<usize>, grouping: &Grouping) {
        let mut group: Vec<usize> = Vec::new();
        let mut interrupted = false;
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for index in voice {
            let chord = &self.chords[index];
            let short = chord.entry.duration.value.flags() > 0;
            if chord.heads.is_empty() {
                interrupted = true;
                if !short {
                    groups.push(std::mem::take(&mut group));
                }
                continue;
            }
            if !short || chord.is_hidden {
                groups.push(std::mem::take(&mut group));
                interrupted = false;
                continue;
            }
            let joins = match chord.entry.beam {
                Beam::Break => false,
                Beam::Join | Beam::Partial(_) => true,
                Beam::Auto => {
                    let last = group.last().map(|&last| &self.chords[last]);
                    !interrupted
                        && last.is_some_and(|last| {
                            let together = grouping.together(&self.chords, last, chord);
                            last.at + last.length == chord.at && together
                        })
                }
            };
            if !joins {
                groups.push(std::mem::take(&mut group));
            }
            group.push(index);
            interrupted = false;
        }
        groups.push(group);
        self.beams
            .extend(groups.into_iter().filter(|group| group.len() > 1));
        for index in self.beams.iter().flatten() {
            self.chords[*index].beamed = true;
        }
    }

    fn turn_stems(&mut self, engraving: &Engraving) {
        for group in &self.beams {
            let chords = || group.iter().map(|&index| &self.chords[index]);
            let side = chords().find_map(|chord| chord.side);
            let highest = chords().map(Chord::highest).max().unwrap_or(0);
            let lowest = chords().map(Chord::lowest).min().unwrap_or(0);
            let up = side.unwrap_or(match highest + lowest {
                // When both ends are as far, most of the notes decide.
                0 => {
                    let ups = chords().filter(|chord| chord.wants_up()).count();
                    ups * 2 > group.len()
                }
                sum => sum < 0,
            });
            for &index in group {
                self.chords[index].turn(up, engraving);
            }
        }
        for chord in &mut self.chords {
            for grace in &mut chord.graces {
                grace.turn(true, engraving);
            }
            if !chord.beamed {
                chord.turn(chord.side.unwrap_or_else(|| chord.wants_up()), engraving);
            }
        }
    }

    /// Voices that rest together share one rest in the middle.
    fn merge_rests(&mut self) {
        let is_rest = |chord: &Chord<'_>| {
            chord.heads.is_empty() && !chord.is_hidden && chord.entry.rest_position.is_none()
        };
        for index in 0..self.chords.len() {
            let own = &self.chords[index];
            if !is_rest(own) || own.side.is_none() {
                continue;
            }
            let sounding: Vec<usize> = (0..self.chords.len())
                .filter(|&other| {
                    let other = &self.chords[other];
                    !other.is_hidden
                        && other.layer != own.layer
                        && other.at < own.at + own.length
                        && other.at + other.length > own.at
                })
                .collect();
            let is_same = |&other: &usize| {
                let other = &self.chords[other];
                is_rest(other)
                    && other.at == own.at
                    && other.entry.duration == own.entry.duration
                    && other.size == own.size
            };
            if !sounding.is_empty() && sounding.iter().all(is_same) {
                for other in sounding {
                    self.chords[other].is_hidden = true;
                }
                self.chords[index].side = None;
            }
        }
    }

    /// Moves chords and rests out of the way of the other voice.
    fn separate_voices(&mut self) {
        for index in 0..self.chords.len() {
            let chord = &self.chords[index];
            if chord.heads.is_empty() {
                self.chords[index].rest = Some(self.rest_position(index));
                continue;
            }
            // Only the lower voice moves.
            if chord.side != Some(false) {
                continue;
            }
            let same_time = |other: &&Chord<'_>| {
                other.at == chord.at && !other.heads.is_empty() && other.side == Some(true)
            };
            let moves = self.chords.iter().filter(same_time).filter_map(|upper| {
                let distance = upper.lowest() - chord.highest();
                let shares = distance == 0
                    && upper.heads.first().map(|head| head.symbol)
                        == chord.heads.last().map(|head| head.symbol)
                    && upper.entry.duration.dots == chord.entry.duration.dots
                    && upper.size == chord.size;
                match distance {
                    2.. => None,
                    0 if shares => None,
                    0 | 1 => Some(upper.head_width()),
                    _ => Some(upper.head_width() + sp(20)),
                }
            });
            if let Some(distance) = moves.max() {
                self.chords[index].x = distance;
            }
        }
    }

    fn rest_position(&self, index: usize) -> i32 {
        let chord = &self.chords[index];
        if let Some(position) = chord.entry.rest_position {
            return i32::from(position);
        }
        let value = chord.entry.duration.value;
        let usual = chord::rest_position(value);
        let Some(up) = chord.side else {
            return usual;
        };
        let end = chord.at + chord.length;
        let others = self.chords.iter().filter(|other| {
            other.layer != chord.layer
                && !other.heads.is_empty()
                && other.at < end
                && other.at + other.length > chord.at
        });
        let own = symbol_box(chord.rest_symbol(), chord.size);
        let (step, limit) = if up {
            (2, others.map(Chord::highest).max())
        } else {
            (-2, others.map(Chord::lowest).min())
        };
        let mut position = if value == NoteValue::Whole {
            usual + step
        } else {
            step * 2
        };
        while let Some(limit) = limit {
            let clear = if up {
                y_of(position) + own.bottom <= y_of(limit + 1)
            } else {
                y_of(position) + own.top >= y_of(limit - 1)
            };
            if clear {
                break;
            }
            position += step;
        }
        position
    }

    fn find_accidentals(
        &mut self,
        context: &Context<'a>,
        transposition: melodia_model::Interval,
        index: usize,
    ) {
        let start = context.starts[index];
        let shows_keys = context
            .piece
            .attributes_at(&context.document.styles, self.id, index, Fraction::ZERO)
            .key_signatures;
        let key = self.key;
        let mut in_force: HashMap<i32, melodia_model::Alteration> = HashMap::new();
        let mut order: Vec<usize> = (0..self.chords.len()).collect();
        order.sort_by_key(|&index| (self.chords[index].at, self.chords[index].layer));
        for index in order {
            let chord = &mut self.chords[index];
            let octaves = context.octaves_at(self.id, start + chord.at);
            let graces = chord.graces.iter_mut().flat_map(|grace| &mut grace.heads);
            for head in graces.chain(&mut chord.heads) {
                let written = head.note.pitch.transposed(transposition);
                let place = written.diatonic() - octaves * 7;
                let usual = if shows_keys {
                    key.alteration(written.step)
                } else {
                    melodia_model::Alteration::NATURAL
                };
                let current = in_force.get(&place).copied().unwrap_or(usual);
                let tied = context.tied.contains_key(&head.note.id);
                head.accidental =
                    chord::needed_accidental(head.note, written.alteration, current, tied);
                if !tied {
                    in_force.insert(place, written.alteration);
                }
            }
        }
    }

    /// Places accidentals, dots and grace notes, which depend on everything
    /// that is on the same beat.
    fn finish_columns(&mut self, engraving: &Engraving) {
        let mut beats: Vec<Fraction> = self.chords.iter().map(|chord| chord.at).collect();
        beats.sort();
        beats.dedup();
        for at in beats {
            let mut column: Vec<&mut Chord<'a>> = self
                .chords
                .iter_mut()
                .filter(|chord| chord.at == at && !chord.is_hidden)
                .collect();
            chord::stack_accidentals(&mut column, engraving);
            let moved = column.iter().any(|chord| chord.x > Length::ZERO);
            let right = column
                .iter()
                .map(|chord| {
                    let heads = chord.heads.iter().map(|head| head.x).max();
                    chord.x + heads.unwrap_or_default() + chord.head_width()
                })
                .max();
            let clear = right.filter(|_| moved).unwrap_or(sp(-10_000));
            let mut left = Length::ZERO;
            for chord in &mut column {
                chord.add_dots(clear, engraving);
                for head in &chord.heads {
                    left = left.min(chord.x + head.x);
                    if let Some(accidental) = head.accidental {
                        left = left.min(accidental.x);
                    }
                }
            }
            for chord in &mut column {
                left = place_graces(chord, left, engraving);
            }
        }
    }
}

/// Places grace notes from right to left, ending before `left`. Returns the
/// left edge of the first.
fn place_graces(chord: &mut Chord<'_>, mut left: Length, engraving: &Engraving) -> Length {
    if chord.graces.is_empty() {
        return left;
    }
    let is_group = chord.graces.len() > 1
        && chord
            .graces
            .iter()
            .all(|grace| grace.entry.duration.value.flags() > 0 && !grace.heads.is_empty());
    if is_group {
        chord.grace_beams.push(0..chord.graces.len());
    }
    left -= sp(45);
    for grace in chord.graces.iter_mut().rev() {
        grace.beamed = is_group;
        grace.turn(true, engraving);
        chord::stack_accidentals(&mut [&mut *grace], engraving);
        grace.add_dots(sp(-10_000), engraving);
        let own: Option<Rect> = grace.boxes(engraving).into_iter().reduce(Rect::union);
        let Some(own) = own else {
            continue;
        };
        let x = left - own.right;
        grace.x += x;
        for head in &mut grace.heads {
            if let Some(accidental) = &mut head.accidental {
                accidental.x += x;
            }
        }
        for dot in &mut grace.dots {
            dot.x += x;
        }
        left = x + own.left - sp(20);
    }
    left + sp(20)
}

/// Which notes the time signature beams together.
struct Grouping {
    /// The end of each beat.
    beats: Vec<Fraction>,
    /// Longer stretches that plain eighth notes may fill.
    wide: Option<Fraction>,
    /// How much of the first measure is missing at its start.
    missing: Fraction,
}

impl Grouping {
    fn new(context: &Context<'_>, staff: StaffId, index: usize) -> Self {
        let time = context.piece.time_at(staff, index);
        let mut end = Fraction::ZERO;
        let beats: Vec<Fraction> = time
            .beats()
            .into_iter()
            .map(|beat| {
                end += beat;
                end
            })
            .collect();
        let quarters = beats.len();
        let is_simple = time.parts.len() == 1 && time.parts[0].unit == NoteValue::Quarter;
        let wide = match quarters {
            4 => Some(Fraction::new(1, 2)),
            2 | 3 => Some(end),
            _ => None,
        };
        let length = context.piece.measure_length(index);
        let is_pickup = index == 0 || context.piece.measures[index].unnumbered;
        Self {
            beats,
            wide: wide.filter(|_| is_simple),
            missing: if is_pickup && length < end {
                end - length
            } else {
                Fraction::ZERO
            },
        }
    }

    fn beat(&self, at: Fraction) -> usize {
        let at = at + self.missing;
        self.beats.partition_point(|&end| end <= at)
    }

    fn together(&self, all: &[Chord<'_>], a: &Chord<'_>, b: &Chord<'_>) -> bool {
        if self.beat(a.at) == self.beat(b.at) {
            return true;
        }
        let Some(wide) = self.wide else {
            return false;
        };
        let stretch = |at: Fraction| ((at + self.missing) / wide).floor();
        if stretch(a.at) != stretch(b.at) {
            return false;
        }
        // Only when nothing shorter is in the stretch.
        let eighth = NoteValue::Eighth.length();
        all.iter()
            .filter(|chord| chord.layer == a.layer && stretch(chord.at) == stretch(a.at))
            .all(|chord| chord.length >= eighth && chord.entry.duration.dots == 0)
    }
}

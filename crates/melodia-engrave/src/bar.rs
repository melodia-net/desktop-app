//! Prepares one measure: which notes, accidentals, stems and beams it has.

use std::cmp::Ordering;
use std::collections::HashMap;

use melodia_model::{
    Anchor, Beam, Clef, ClefChange, Document, Engraving, Entry, EntryId, Fraction, KeySignature,
    Layout, Length, Line, LineKind, MeasureId, Note, NoteId, NoteValue, Piece, Pitch, StaffId,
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
    /// The staff that shows an entry, when that is not its own.
    pub(crate) shown: HashMap<EntryId, StaffId>,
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
            shown: HashMap::new(),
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

    /// The first other staff that has notes of an entry, when its own has none.
    fn shown_on(&self, entry: &Entry) -> Option<StaffId> {
        let other = |note: &Note| self.staff_index(note.cross_staff?);
        let staves: Option<Vec<usize>> = entry.notes.iter().map(other).collect();
        let first = staves?.into_iter().min()?;
        self.staves.get(first).copied()
    }

    /// The place of a staff, if this layout shows it.
    pub(crate) fn staff_index(&self, id: StaffId) -> Option<usize> {
        self.staves.iter().position(|&staff| staff == id)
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
                        if let Some(other) = self.shown_on(entry) {
                            self.shown.insert(entry.id, other);
                        }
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
    /// Beams and chords that reach from one staff to another.
    pub(crate) crossings: Vec<Crossing>,
}

/// A beam, or the stem of a chord, that notes on several staves share.
pub(crate) struct Crossing {
    /// The notes or chords in time order, each with its staves from the top and
    /// the places among their chords.
    pub(crate) chords: Vec<Vec<Member>>,
    pub(crate) is_beam: bool,
}

/// A chord in a measure, or the part of it that is on one staff.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Member {
    /// The place of the staff among all staves.
    pub(crate) staff: usize,
    /// The place in the `chords` of the staff.
    pub(crate) chord: usize,
}

/// Notes and rests that follow each other.
struct Voice {
    home: usize,
    chords: Vec<Vec<Member>>,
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
            .map(|(&staff, state)| BarStaff::new(context, index, staff, state))
            .collect();
        let mut bar = Self {
            index,
            new_key: staves.iter().any(|staff| staff.old_key.is_some()),
            staves,
            time: measure.time.as_ref(),
            crossings: Vec::new(),
        };
        let voices = bar.add_voices(context);
        for staff in &mut bar.staves {
            staff.find_sides();
        }
        for voice in &voices {
            bar.find_beams(context, voice);
        }
        let engraving = context.engraving();
        for staff in &mut bar.staves {
            staff.turn_stems(engraving);
        }
        let crossings = std::mem::take(&mut bar.crossings);
        for crossing in &crossings {
            bar.turn_crossing(crossing, engraving);
        }
        bar.crossings = crossings;
        for staff in &mut bar.staves {
            staff.merge_rests();
            staff.separate_voices();
            staff.find_accidentals(context, index);
            staff.finish_columns(engraving);
        }
        bar
    }

    pub(crate) fn chord(&self, member: Member) -> &Chord<'a> {
        &self.staves[member.staff].chords[member.chord]
    }

    /// Turns the entries of all staves into chords, each on the staff that
    /// shows it.
    fn add_voices(&mut self, context: &Context<'a>) -> Vec<Voice> {
        let measure = &context.piece.measures[self.index];
        let length = context.piece.measure_length(self.index);
        // A pickup says how long its rest is.
        let is_short = measure.length.is_some();
        let mut voices = Vec::new();
        for home in 0..self.staves.len() {
            let music = measure.music.get(&self.staves[home].id);
            let first = voices.len();
            for (layer, music) in music
                .into_iter()
                .flat_map(|music| music.layers.iter().enumerate())
            {
                for (number, (at, entries)) in music.passages().enumerate() {
                    let is_second = number > 0 || music.first.is_empty();
                    let number = layer * 2 + usize::from(is_second);
                    let chords = self.add_voice(context, home, entries, at, number);
                    voices.push(Voice { home, chords });
                }
            }
            // An empty measure shows a rest in its middle.
            let mut own = voices[first..].iter().flat_map(|voice| &voice.chords);
            let is_empty = match (own.next(), own.next()) {
                (None, _) => true,
                (Some(only), None) => only.iter().all(|&member| {
                    let chord = self.chord(member);
                    let whole = chord.entry.duration.value == NoteValue::Whole;
                    chord.heads.is_empty()
                        && chord.length == length
                        && (whole || !is_short)
                        && !chord.is_hidden
                }),
                _ => false,
            };
            self.staves[home].whole_rest = is_empty;
        }
        for (home, staff) in self.staves.iter_mut().enumerate() {
            if staff.whole_rest && staff.chords.iter().all(|chord| chord.heads.is_empty()) {
                staff.chords.clear();
                voices.retain(|voice| voice.home != home);
            } else {
                // Notes from another staff take the place of the rest.
                staff.whole_rest = false;
            }
        }
        voices
    }

    /// Turns the entries of one voice into chords. Grace notes go with the
    /// chord they lead to.
    fn add_voice(
        &mut self,
        context: &Context<'a>,
        home: usize,
        entries: &'a [Entry],
        at: Fraction,
        voice: usize,
    ) -> Vec<Vec<Member>> {
        let engraving = context.engraving();
        let mut graces: Vec<TimedEntry<'a>> = Vec::new();
        let mut chords = Vec::new();
        for timed_entry in timed(at, entries) {
            let TimedEntry { entry, at, length } = timed_entry;
            if entry.grace.is_some() {
                graces.push(timed_entry);
                continue;
            }
            let shown_on = |note: &Note| {
                let other = note.cross_staff.and_then(|id| context.staff_index(id));
                other.unwrap_or(home)
            };
            let mut staves: Vec<usize> = entry.notes.iter().map(shown_on).collect();
            staves.sort_unstable();
            staves.dedup();
            if staves.is_empty() {
                staves.push(home);
            }
            // Articulations, words and the like go with the notes at home.
            let main = if staves.contains(&home) {
                home
            } else {
                staves[0]
            };
            let mut members = Vec::new();
            for staff in staves {
                // Guests are a voice of their own, and have their stems on the
                // side of the staff that they come from.
                let voice = match staff.cmp(&home) {
                    Ordering::Equal => voice,
                    Ordering::Less => GUESTS + voice * 4 + 2,
                    Ordering::Greater => GUESTS + voice * 4,
                };
                let target = &mut self.staves[staff];
                let mut chord = Chord::new(entry, voice, at, length);
                chord.is_extra = staff != main;
                let notes = entry.notes.iter().filter(|note| shown_on(note) == staff);
                target.add_heads(context, self.index, &mut chord, notes);
                if staff == main {
                    chord.graces = std::mem::take(&mut graces)
                        .into_iter()
                        .map(|TimedEntry { entry, at, length }| {
                            let mut grace = Chord::new(entry, voice, at, length);
                            target.add_heads(context, self.index, &mut grace, entry.notes.iter());
                            let size =
                                u32::from(entry.size) * u32::from(engraving.grace_size) / 100;
                            grace.size = u16::try_from(size).unwrap_or(engraving.grace_size);
                            grace
                        })
                        .collect();
                }
                members.push(Member {
                    staff,
                    chord: target.chords.len(),
                });
                target.chords.push(chord);
            }
            chords.push(members);
        }
        chords
    }

    fn find_beams(&mut self, context: &Context<'a>, voice: &Voice) {
        let grouping = Grouping::new(context, self.staves[voice.home].id, self.index);
        let all: Vec<&Chord<'a>> = voice
            .chords
            .iter()
            .map(|members| self.chord(members[0]))
            .collect();
        let mut group: Vec<usize> = Vec::new();
        let mut interrupted = false;
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (index, chord) in all.iter().enumerate() {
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
                    let last = group.last().map(|&last| all[last]);
                    !interrupted
                        && last.is_some_and(|last| {
                            let together = grouping.together(&all, last, chord);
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
        groups.retain(|group| group.len() > 1);

        let mut beamed = vec![false; voice.chords.len()];
        for group in groups {
            for &index in &group {
                beamed[index] = true;
            }
            let chords: Vec<Vec<Member>> = group
                .iter()
                .map(|&index| voice.chords[index].clone())
                .collect();
            for &Member { staff, chord } in chords.iter().flatten() {
                self.staves[staff].chords[chord].beamed = true;
            }
            let staff = chords[0][0].staff;
            if chords.iter().flatten().all(|member| member.staff == staff) {
                let places = chords.iter().flatten().map(|member| member.chord);
                self.staves[staff].beams.push(places.collect());
            } else {
                self.crossings.push(Crossing {
                    chords,
                    is_beam: true,
                });
            }
        }
        for (members, beamed) in voice.chords.iter().zip(beamed) {
            if members.len() > 1 && !beamed {
                self.crossings.push(Crossing {
                    chords: vec![members.clone()],
                    is_beam: false,
                });
            }
        }
    }

    /// Gives the chords of a crossing their stem directions.
    fn turn_crossing(&mut self, crossing: &Crossing, engraving: &Engraving) {
        let members = || crossing.chords.iter().flatten();
        let top = members().map(|member| member.staff).min().unwrap_or(0);
        let bottom = members().map(|member| member.staff).max().unwrap_or(0);
        let is_split = crossing.chords.iter().any(|chord| chord.len() > 1);
        let on = |staff| {
            let own = members().filter(move |member| member.staff == staff);
            own.map(|&member| self.chord(member))
        };
        // Another voice above the upper notes, or below the lower ones, keeps
        // all stems on that side.
        let keeps = |staff, up| on(staff).any(|chord| chord.side == Some(up));
        let common = match (keeps(top, true), keeps(bottom, false)) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            // A chord on two staves cannot have a beam between them.
            _ if is_split => {
                let highest = on(top).map(Chord::highest).max().unwrap_or(0);
                let lowest = on(bottom).map(Chord::lowest).min().unwrap_or(0);
                Some(highest + lowest <= 0)
            }
            _ => None,
        };
        for members in &crossing.chords {
            for (index, &Member { staff, chord }) in members.iter().enumerate() {
                let own = &mut self.staves[staff].chords[chord];
                // The beam goes between the staves.
                own.turn(common.unwrap_or(staff > top), engraving);
                let is_tip = if own.is_up() {
                    index == 0
                } else {
                    index + 1 == members.len()
                };
                own.stem_waits = crossing.is_beam || !is_tip;
            }
        }
    }
}

/// Voices from another staff have numbers from here.
const GUESTS: usize = 1000;

impl<'a> BarStaff<'a> {
    fn new(context: &Context<'a>, index: usize, id: StaffId, state: &mut StaffState) -> Self {
        let measure = &context.piece.measures[index];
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
        let music = measure.music.get(&id);
        let mut staff = Self {
            id,
            chords: Vec::new(),
            beams: Vec::new(),
            transposition,
            clef: state.clef,
            clefs: music.map(|music| music.clefs.clone()).unwrap_or_default(),
            key,
            old_key,
            whole_rest: false,
        };
        staff.clef = staff.clef_at(Fraction::ZERO);
        state.clef = staff.clefs.last().map_or(state.clef, |change| change.clef);
        staff
    }

    fn clef_at(&self, at: Fraction) -> Clef {
        let current = self.clefs.iter().rev().find(|change| change.at <= at);
        current.map_or(self.clef, |change| change.clef)
    }

    fn add_heads(
        &self,
        context: &Context<'a>,
        index: usize,
        chord: &mut Chord<'a>,
        notes: impl Iterator<Item = &'a Note>,
    ) {
        let octaves = context.octaves_at(self.id, context.starts[index] + chord.at);
        let bottom_line = self.clef_at(chord.at).bottom_line();
        for note in notes {
            let written = note.pitch.transposed(self.transposition);
            chord.heads.push(Head {
                note,
                position: written.diatonic() - octaves * 7 - bottom_line - 4,
                symbol: chord::head_symbol(chord.entry.duration.value, note.head),
                x: Length::ZERO,
                accidental: None,
            });
        }
        chord.heads.sort_by_key(|head| head.position);
    }

    /// Voices that sound together keep to their own side.
    fn find_sides(&mut self) {
        let spans: Vec<(usize, Fraction, Fraction)> = self
            .chords
            .iter()
            .filter(|chord| !chord.is_hidden)
            .map(|chord| (chord.layer, chord.at, chord.at + chord.length))
            .collect();
        let usual = |voice: usize| (voice / 2 + voice % 2).is_multiple_of(2);
        for chord in &mut self.chords {
            let end = chord.at + chord.length;
            let others = spans
                .iter()
                .filter(|&&(voice, from, to)| voice != chord.layer && from < end && to > chord.at)
                .map(|&(voice, _, _)| voice);
            // A single voice makes way for a guest.
            let nearest = others.min();
            chord.side = match nearest {
                Some(guest) if guest >= GUESTS && chord.layer < GUESTS => Some(!usual(guest)),
                Some(_) => Some(usual(chord.layer)),
                None => chord.side,
            };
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
        let own = symbol_box(chord.rest_symbol(), chord.size);
        if let Some(position) = chord.entry.rest_position {
            let position = i32::from(position);
            // Nobody wants a rest on top of the notes of another voice.
            let area = own.moved(Length::ZERO, y_of(position));
            let is_free = |other: &Chord<'_>| {
                other.heads.iter().all(|head| {
                    let y = y_of(head.position);
                    y + sp(50) <= area.top || y - sp(50) >= area.bottom
                })
            };
            let mut others = self.chords.iter().filter(|other| {
                other.layer != chord.layer && other.at == chord.at && !other.is_hidden
            });
            if others.all(is_free) {
                return position;
            }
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

    fn find_accidentals(&mut self, context: &Context<'a>, index: usize) {
        let transposition = self.transposition;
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

    fn together(&self, all: &[&Chord<'_>], a: &Chord<'_>, b: &Chord<'_>) -> bool {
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
            .filter(|chord| stretch(chord.at) == stretch(a.at))
            .all(|chord| chord.length >= eighth && chord.entry.duration.dots == 0)
    }
}

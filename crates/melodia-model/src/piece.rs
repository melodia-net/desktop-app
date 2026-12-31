use serde::{Deserialize, Serialize};

use crate::{
    Articulation, ArticulationKind, Barline, Clef, Entry, EntryId, Fraction, GroupSymbol, Ids,
    Instrument, InstrumentId, Interval, KeySignature, Layer, Line, LyricLine, MarkId, Measure,
    MeasureId, Mix, NewInstrument, Offset, PieceId, Sound, Staff, StaffAttributes, StaffGroup,
    StaffId, Styles, Text, TimeSignature, is_default, timed,
};

/// One piece of music, such as a song or a movement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    /// Its identity.
    pub id: PieceId,
    /// Title, composer and the like.
    #[serde(default, skip_serializing_if = "is_default")]
    pub info: PieceInfo,
    /// The instruments, in score order.
    #[serde(default, skip_serializing_if = "is_default")]
    pub instruments: Vec<Instrument>,
    /// The staves, from top to bottom.
    #[serde(default, skip_serializing_if = "is_default")]
    pub staves: Vec<Staff>,
    /// Staves that are joined at the left. Outer groups come first.
    #[serde(default, skip_serializing_if = "is_default")]
    pub groups: Vec<StaffGroup>,
    /// The measures, with the music of every staff.
    #[serde(default, skip_serializing_if = "is_default")]
    pub measures: Vec<Measure>,
    /// Slurs, hairpins and other lines. They live here because they can run
    /// from one measure to another.
    #[serde(default, skip_serializing_if = "is_default")]
    pub lines: Vec<Line>,
    /// How measures are numbered, in order of their first measure.
    #[serde(default, skip_serializing_if = "is_default")]
    pub numbering: Vec<NumberRegion>,
    /// Words that were typed in the Lyrics window and have no note yet.
    #[serde(default, skip_serializing_if = "is_default")]
    pub waiting_lyrics: Vec<WaitingLyrics>,
}

/// Words that will go under the notes of a voice, after the ones that are there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaitingLyrics {
    /// The staff.
    pub staff: StaffId,
    /// The layer, from 0.
    #[serde(default, skip_serializing_if = "is_default")]
    pub layer: usize,
    /// Whether it is the second voice of the layer.
    #[serde(default, skip_serializing_if = "is_default")]
    pub second: bool,
    /// Verse, chorus or section.
    pub line: LyricLine,
    /// The words, with hyphens between their syllables.
    pub text: String,
}

/// Title, composer and the like.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(missing_docs, reason = "the names say it all")]
pub struct PieceInfo {
    #[serde(default, skip_serializing_if = "is_default")]
    pub title: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub composer: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub arranger: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub lyricist: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub copyright: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub description: String,
}

/// A stretch of measures with one way of numbering.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumberRegion {
    /// The measure it starts at.
    pub start: MeasureId,
    /// The number of that measure.
    pub first_number: i32,
    /// Text before each number.
    #[serde(default, skip_serializing_if = "is_default")]
    pub prefix: String,
    /// Which numbers are printed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub show: ShowNumbers,
    /// The staves that have them, besides those with the attribute
    /// [`measure_numbers`](crate::StaffAttributes::measure_numbers).
    #[serde(default, skip_serializing_if = "is_default")]
    pub staves: NumberedStaves,
    /// Where a number starts, from the top line of its staff at the start of its
    /// measure. Without it, numbers stand clear of the music.
    #[serde(default, skip_serializing_if = "is_default")]
    pub place: Option<Offset>,
}

/// The staves of a system that have measure numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberedStaves {
    /// The top one.
    #[default]
    Top,
    /// The bottom one.
    Bottom,
    /// Both of them.
    TopAndBottom,
    /// Neither.
    None,
}

/// Which measure numbers are printed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShowNumbers {
    /// None.
    Never,
    /// At the start of each system except the first.
    #[default]
    Systems,
    /// Every so many measures.
    Every(u16),
}

impl Piece {
    /// Creates a piece without staves or measures.
    #[must_use]
    pub fn new(id: PieceId) -> Self {
        Self {
            id,
            info: PieceInfo::default(),
            instruments: Vec::new(),
            staves: Vec::new(),
            groups: Vec::new(),
            measures: Vec::new(),
            lines: Vec::new(),
            numbering: Vec::new(),
            waiting_lyrics: Vec::new(),
        }
    }

    /// Adds an instrument with a staff for each clef, below the others, and
    /// returns its identity. It is untransposed and has no sound yet.
    pub fn add_instrument(
        &mut self,
        ids: &mut Ids,
        name: impl Into<Text>,
        clefs: &[Clef],
    ) -> InstrumentId {
        let id = ids.next();
        let staves: Vec<Staff> = clefs
            .iter()
            .map(|&clef| Staff::new(ids.next(), clef))
            .collect();
        self.instruments.push(Instrument {
            id,
            name: name.into(),
            short_name: Text::default(),
            transposition: Interval::UNISON,
            sound: Sound::Unset,
            mix: Mix::default(),
            staves: staves.iter().map(|staff| staff.id).collect(),
        });
        self.staves.extend(staves);
        id
    }

    /// Puts an instrument before the one at a place, or after the last, and
    /// returns its identity. Several staves get a brace.
    pub fn insert_instrument(
        &mut self,
        ids: &mut Ids,
        at: usize,
        new: &NewInstrument,
    ) -> InstrumentId {
        let at = at.min(self.instruments.len());
        let below = self.instruments[at..]
            .iter()
            .find_map(|instrument| instrument.staves.first());
        let place = below.and_then(|id| self.staves.iter().position(|staff| staff.id == *id));
        let place = place.unwrap_or(self.staves.len());

        let id = self.add_instrument(ids, Text::plain(&new.name), &new.clefs);
        let Some(mut instrument) = self.instruments.pop() else {
            return id;
        };
        instrument.short_name = Text::plain(&new.short_name);
        instrument.transposition = new.transposition;
        instrument.sound = new.sound;
        let count = instrument.staves.len();
        let from = self.staves.len() - count;
        for staff in &mut self.staves[from..] {
            staff.attributes.lines = new.lines;
        }
        self.staves[place..].rotate_right(count);
        if let [first, .., last] = instrument.staves[..] {
            let mut brace = StaffGroup::new(ids.next(), first, last, GroupSymbol::Brace);
            brace.joined_barlines = true;
            self.groups.push(brace);
        }
        self.instruments.insert(at, instrument);
        id
    }

    /// The place of a measure, counted from 0.
    #[must_use]
    pub fn measure_index(&self, id: MeasureId) -> Option<usize> {
        self.measures.iter().position(|measure| measure.id == id)
    }

    /// A staff by its identity.
    #[must_use]
    pub fn staff(&self, id: StaffId) -> Option<&Staff> {
        self.staves.iter().find(|staff| staff.id == id)
    }

    /// The instrument that a staff belongs to.
    #[must_use]
    pub fn instrument_of(&self, staff: StaffId) -> Option<&Instrument> {
        self.instruments
            .iter()
            .find(|instrument| instrument.staves.contains(&staff))
    }

    /// The groups of staves in a system that starts with a measure.
    pub fn groups_at(&self, measure: usize) -> impl Iterator<Item = &StaffGroup> {
        self.groups.iter().filter(move |group| {
            group.measures.is_none_or(|(first, last)| {
                let starts = self.measure_index(first).unwrap_or(0);
                let ends = self.measure_index(last).unwrap_or(usize::MAX);
                (starts..=ends).contains(&measure)
            })
        })
    }

    /// Every entry with the index of its measure and its staff.
    pub fn entries(&self) -> impl Iterator<Item = (usize, StaffId, &Entry)> {
        self.measures
            .iter()
            .enumerate()
            .flat_map(|(index, measure)| {
                measure.music.iter().flat_map(move |(&staff, music)| {
                    music
                        .layers
                        .iter()
                        .flat_map(|layer| layer.passages().flat_map(|(_, entries)| entries))
                        .map(move |entry| (index, staff, entry))
                })
            })
    }

    /// An entry by its identity. It searches the whole piece, so build an index
    /// from [`Piece::entries`] to find many.
    #[must_use]
    pub fn entry(&self, id: EntryId) -> Option<&Entry> {
        self.entries()
            .find_map(|(_, _, entry)| (entry.id == id).then_some(entry))
    }

    /// The chords of a measure that are rolled as one over several staves, each
    /// with its mark and from the top down.
    #[must_use]
    pub fn joined_rolls(&self, measure: usize) -> Vec<Vec<(MarkId, &Entry)>> {
        let Some(measure) = self.measures.get(measure) else {
            return Vec::new();
        };
        let mut joined = Vec::new();
        for instrument in self.instruments.iter().filter(|own| own.staves.len() > 1) {
            let mut rolls = Vec::new();
            for (place, staff) in instrument.staves.iter().enumerate() {
                let layers = measure.music.get(staff).map(|music| &music.layers);
                for (at, entries) in layers.into_iter().flatten().flat_map(Layer::passages) {
                    let is_roll =
                        |mark: &&Articulation| matches!(mark.kind, ArticulationKind::Arpeggio(_));
                    // Few passages have a rolled chord.
                    if !(entries.iter())
                        .any(|entry| entry.articulations.iter().any(|m| is_roll(&m)))
                    {
                        continue;
                    }
                    rolls.extend(timed(at, entries).into_iter().filter_map(|one| {
                        let mark = one.entry.articulations.iter().find(is_roll)?;
                        Some((one.at, place, mark, one.entry))
                    }));
                }
            }
            rolls.sort_by_key(|&(at, place, ..)| (at, place));
            let together = rolls.chunk_by(|above, below| above.0 == below.0 && above.2.joins_below);
            joined.extend(
                together
                    .filter(|chords| chords.len() > 1)
                    .map(|chords| chords.iter().map(|chord| (chord.2.id, chord.3)).collect()),
            );
        }
        joined
    }

    /// The time signature of a staff at a measure.
    #[must_use]
    pub fn time_at(&self, staff: StaffId, measure: usize) -> TimeSignature {
        let own = |measure: &Measure| measure.music.get(&staff)?.time.clone();
        self.latest(measure, |measure| own(measure))
            .or_else(|| self.latest(measure, |measure| measure.time.clone()))
            .unwrap_or_default()
    }

    /// The sounding key of a staff at a measure.
    #[must_use]
    pub fn key_at(&self, staff: StaffId, measure: usize) -> KeySignature {
        let own = |measure: &Measure| measure.music.get(&staff)?.key;
        self.latest(measure, |measure| own(measure))
            .or_else(|| self.latest(measure, |measure| measure.key))
            .unwrap_or_default()
            .key
    }

    /// The clef in effect on a staff at a moment, with a change at that very
    /// moment included.
    #[must_use]
    pub fn clef_at(&self, staff: StaffId, measure: usize, at: Fraction) -> Clef {
        let within = |index: usize, limit: Option<Fraction>| {
            let music = self.measures.get(index)?.music.get(&staff)?;
            let mut clefs = music.clefs.iter().rev();
            let change = clefs.find(|change| limit.is_none_or(|limit| change.at <= limit))?;
            Some(change.clef)
        };
        within(measure, Some(at))
            .or_else(|| (0..measure).rev().find_map(|index| within(index, None)))
            .or_else(|| Some(self.staff(staff)?.clef))
            .unwrap_or(Clef::TREBLE)
    }

    /// How a staff looks at a moment, with its staff styles applied.
    #[must_use]
    pub fn attributes_at(
        &self,
        styles: &Styles,
        staff: StaffId,
        measure: usize,
        at: Fraction,
    ) -> StaffAttributes {
        let Some(staff) = self.staff(staff) else {
            return StaffAttributes::default();
        };
        let mut attributes = staff.attributes.clone();
        for region in &staff.styles {
            let place = |(id, at)| Some((self.measure_index(id)?, at));
            let started = place(region.start).is_some_and(|start| start <= (measure, at));
            let ended = place(region.end).is_none_or(|end| end <= (measure, at));
            let mut known = styles.staff_styles.iter();
            if started
                && !ended
                && let Some(style) = known.find(|style| style.id == region.style)
            {
                style.changes.apply(&mut attributes);
            }
        }
        attributes
    }

    /// The interval from the sounding to the written pitch at a moment.
    #[must_use]
    pub fn transposition_at(
        &self,
        styles: &Styles,
        staff: StaffId,
        measure: usize,
        at: Fraction,
    ) -> Interval {
        self.attributes_at(styles, staff, measure, at)
            .transposition
            .or_else(|| Some(self.instrument_of(staff)?.transposition))
            .unwrap_or_default()
    }

    /// The real length of a measure.
    #[must_use]
    pub fn measure_length(&self, measure: usize) -> Fraction {
        self.measures
            .get(measure)
            .and_then(|measure| measure.length)
            .or_else(|| {
                Some(
                    self.latest(measure, |measure| measure.time.clone())?
                        .length(),
                )
            })
            .unwrap_or(Fraction::WHOLE)
    }

    /// When each measure starts, counted from the start of the piece, without
    /// repeats. The last value is the length of the piece.
    #[must_use]
    pub fn measure_starts(&self) -> Vec<Fraction> {
        let mut usual = Fraction::WHOLE;
        let mut at = Fraction::ZERO;
        let mut starts = Vec::with_capacity(self.measures.len() + 1);
        for measure in &self.measures {
            starts.push(at);
            if let Some(time) = &measure.time {
                usual = time.length();
            }
            at += measure.length.unwrap_or(usual);
        }
        starts.push(at);
        starts
    }

    /// The number of each measure, or nothing for one that is not counted.
    #[must_use]
    pub fn measure_numbers(&self) -> Vec<Option<i32>> {
        let mut next = 1;
        self.measures
            .iter()
            .map(|measure| {
                let mut regions = self.numbering.iter();
                if let Some(region) = regions.find(|region| region.start == measure.id) {
                    next = region.first_number;
                }
                if measure.unnumbered {
                    return None;
                }
                next += 1;
                Some(next - 1)
            })
            .collect()
    }

    /// Adds empty measures at the end. A final barline moves along.
    pub fn add_measures(&mut self, ids: &mut Ids, count: usize) {
        if count == 0 {
            return;
        }
        let last = self.measures.last_mut();
        let was_final = last
            .filter(|last| last.barline == Barline::Final)
            .map(|last| last.barline = Barline::Normal)
            .is_some();
        self.measures
            .extend((0..count).map(|_| Measure::new(ids.next())));
        if was_final && let Some(last) = self.measures.last_mut() {
            last.barline = Barline::Final;
        }
    }

    fn latest<T>(&self, measure: usize, find: impl Fn(&Measure) -> Option<T>) -> Option<T> {
        let until = self.measures.len().min(measure.saturating_add(1));
        self.measures[..until].iter().rev().find_map(find)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ClefChange, Document, KeyChange, Mode, Notation, NoteValue, StaffAttributeChanges,
        StaffStyle, StyleRegion,
    };

    fn piano() -> Document {
        Document::with_instrument("Piano", &[Clef::TREBLE, Clef::BASS], 4)
    }

    fn key(fifths: i8) -> KeyChange {
        KeyChange {
            key: KeySignature {
                fifths,
                mode: Mode::Major,
            },
            hidden: false,
        }
    }

    #[test]
    fn signatures_hold_until_the_next_one() {
        let mut piece = piano().pieces.remove(0);
        let [upper, lower] = [piece.staves[0].id, piece.staves[1].id];
        piece.measures[0].time = Some(TimeSignature::new(3, NoteValue::Quarter));
        piece.measures[0].key = Some(key(2));
        piece.measures[2].key = Some(key(-1));
        piece.measures[1].staff_mut(lower).key = Some(key(4));

        assert_eq!(piece.time_at(upper, 3).length(), Fraction::new(3, 4));
        assert_eq!(piece.key_at(upper, 1).fifths, 2);
        assert_eq!(piece.key_at(upper, 3).fifths, -1);
        assert_eq!(piece.key_at(lower, 0).fifths, 2);
        assert_eq!(piece.key_at(lower, 3).fifths, 4);
    }

    #[test]
    fn a_clef_applies_from_its_moment() {
        let mut piece = piano().pieces.remove(0);
        let lower = piece.staves[1].id;
        piece.measures[1].staff_mut(lower).clefs.push(ClefChange {
            at: Fraction::new(1, 2),
            clef: Clef::TREBLE,
            hidden: false,
        });
        assert_eq!(piece.clef_at(lower, 1, Fraction::QUARTER), Clef::BASS);
        assert_eq!(piece.clef_at(lower, 1, Fraction::new(1, 2)), Clef::TREBLE);
        assert_eq!(piece.clef_at(lower, 2, Fraction::ZERO), Clef::TREBLE);
    }

    #[test]
    fn a_pickup_shifts_starts_and_numbers() {
        let mut piece = piano().pieces.remove(0);
        piece.measures[0].time = Some(TimeSignature::new(3, NoteValue::Quarter));
        piece.measures[0].length = Some(Fraction::QUARTER);
        piece.measures[0].unnumbered = true;
        let quarters = |count| Fraction::new(count, 4);
        assert_eq!(piece.measure_starts(), [0, 1, 4, 7, 10].map(quarters));
        assert_eq!(piece.measure_length(0), quarters(1));
        assert_eq!(piece.measure_length(1), quarters(3));
        assert_eq!(piece.measure_numbers(), [None, Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn a_staff_style_applies_to_its_region_only() {
        let mut document = piano();
        let style = StaffStyle {
            id: document.ids.next(),
            name: "Slashes".to_owned(),
            changes: StaffAttributeChanges {
                notation: Some(Notation::Slashes),
                ..StaffAttributeChanges::default()
            },
        };
        let piece = &mut document.pieces[0];
        let staff = piece.staves[0].id;
        piece.staves[0].styles.push(StyleRegion {
            style: style.id,
            start: (piece.measures[1].id, Fraction::QUARTER),
            end: (piece.measures[2].id, Fraction::ZERO),
        });
        document.styles.staff_styles.push(style);

        let notation = |measure, at| {
            let attributes = document.pieces[0].attributes_at(&document.styles, staff, measure, at);
            attributes.notation
        };
        assert_eq!(notation(1, Fraction::ZERO), Notation::Standard);
        assert_eq!(notation(1, Fraction::QUARTER), Notation::Slashes);
        assert_eq!(notation(2, Fraction::ZERO), Notation::Standard);
    }

    #[test]
    fn the_final_barline_stays_at_the_end() {
        let mut document = piano();
        document.pieces[0].add_measures(&mut document.ids, 2);
        let barlines: Vec<_> = document.pieces[0]
            .measures
            .iter()
            .map(|measure| measure.barline)
            .collect();
        assert_eq!(
            barlines[3..],
            [Barline::Normal, Barline::Normal, Barline::Final]
        );
    }
}

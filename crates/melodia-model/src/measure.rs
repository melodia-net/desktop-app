use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    ChordSymbol, ClefChange, Entry, Expression, Fraction, KeySignature, MarkId, MeasureId,
    MeasureText, StaffId, Text, TimeSignature, is_default,
};

/// The number of layers in a staff.
pub const LAYERS: usize = 4;

/// One measure of the whole score, with the music of every staff.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    /// Its identity.
    pub id: MeasureId,
    /// A time signature that starts here. The first measure of a piece needs
    /// one.
    #[serde(default, skip_serializing_if = "is_default")]
    pub time: Option<TimeSignature>,
    /// A key that starts here.
    #[serde(default, skip_serializing_if = "is_default")]
    pub key: Option<KeyChange>,
    /// The real length, when it differs from the time signature, as in a
    /// pickup.
    #[serde(default, skip_serializing_if = "is_default")]
    pub length: Option<Fraction>,
    /// Not counted when measures are numbered, as for a pickup.
    #[serde(default, skip_serializing_if = "is_default")]
    pub unnumbered: bool,
    /// The barline at its end.
    #[serde(default, skip_serializing_if = "is_default")]
    pub barline: Barline,
    /// A repeat starts here.
    #[serde(default, skip_serializing_if = "is_default")]
    pub repeat_start: bool,
    /// A repeat ends here, and the passage is played this many times in all.
    #[serde(default, skip_serializing_if = "is_default")]
    pub repeat_end: Option<u8>,
    /// An ending that starts here.
    #[serde(default, skip_serializing_if = "is_default")]
    pub ending: Option<Ending>,
    /// Signs and instructions for finding the way through the piece.
    #[serde(default, skip_serializing_if = "is_default")]
    pub navigation: Vec<Navigation>,
    /// Dynamics, tempo marks and other expressions.
    #[serde(default, skip_serializing_if = "is_default")]
    pub expressions: Vec<Expression>,
    /// Chord symbols.
    #[serde(default, skip_serializing_if = "is_default")]
    pub chords: Vec<ChordSymbol>,
    /// Other text.
    #[serde(default, skip_serializing_if = "is_default")]
    pub texts: Vec<MeasureText>,
    /// The music on each staff. A staff that is missing has an empty measure,
    /// printed as a whole rest.
    #[serde(default, skip_serializing_if = "is_default")]
    pub music: BTreeMap<StaffId, StaffMeasure>,
}

impl Measure {
    /// Creates an empty measure.
    #[must_use]
    pub const fn new(id: MeasureId) -> Self {
        Self {
            id,
            time: None,
            key: None,
            length: None,
            unnumbered: false,
            barline: Barline::Normal,
            repeat_start: false,
            repeat_end: None,
            ending: None,
            navigation: Vec::new(),
            expressions: Vec::new(),
            chords: Vec::new(),
            texts: Vec::new(),
            music: BTreeMap::new(),
        }
    }

    /// The music on a staff, created when there is none yet.
    pub fn staff_mut(&mut self, staff: StaffId) -> &mut StaffMeasure {
        self.music.entry(staff).or_default()
    }
}

/// A key that starts at a measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyChange {
    /// The new key, as it sounds.
    pub key: KeySignature,
    /// Not printed, though it still applies.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
}

/// The music of one staff in one measure.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaffMeasure {
    /// The four layers.
    #[serde(default, skip_serializing_if = "is_default", with = "used_layers")]
    pub layers: [Layer; LAYERS],
    /// Clefs that take effect in this measure, in order of time.
    #[serde(default, skip_serializing_if = "is_default")]
    pub clefs: Vec<ClefChange>,
    /// A key for this staff alone. It holds until the staff's next one.
    #[serde(default, skip_serializing_if = "is_default")]
    pub key: Option<KeyChange>,
    /// A time signature for this staff alone. It holds until the staff's next
    /// one. The measure is still as long as the other staves'.
    #[serde(default, skip_serializing_if = "is_default")]
    pub time: Option<TimeSignature>,
}

/// Saves the layers up to the last one with music.
mod used_layers {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{LAYERS, Layer};

    pub(super) fn serialize<S: Serializer>(
        layers: &[Layer; LAYERS],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let used = layers.iter().rposition(|layer| !layer.is_empty());
        layers[..used.map_or(0, |last| last + 1)].serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<[Layer; LAYERS], D::Error> {
        let mut layers = Vec::<Layer>::deserialize(deserializer)?;
        if layers.len() > LAYERS {
            return Err(D::Error::custom("a staff has four layers"));
        }
        layers.resize_with(LAYERS, Layer::default);
        layers
            .try_into()
            .map_err(|_| D::Error::custom("a staff has four layers"))
    }
}

/// One of the four layers of a staff.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// The first voice, from the start of the measure without gaps.
    #[serde(default, skip_serializing_if = "is_default")]
    pub first: Vec<Entry>,
    /// The second voice, which only exists where it is needed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub second: Vec<Passage>,
}

/// A stretch of a second voice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Passage {
    /// Where it starts, as time since the start of the measure.
    pub at: Fraction,
    /// The entries, without gaps.
    #[serde(default, skip_serializing_if = "is_default")]
    pub entries: Vec<Entry>,
}

impl Layer {
    /// Whether nothing is written in it.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.first.is_empty() && self.second.is_empty()
    }

    /// Every stretch of entries with its start: the first voice, then the
    /// passages of the second.
    pub fn passages(&self) -> impl Iterator<Item = (Fraction, &[Entry])> {
        let second = self.second.iter();
        std::iter::once((Fraction::ZERO, self.first.as_slice()))
            .chain(second.map(|passage| (passage.at, passage.entries.as_slice())))
            .filter(|(_, entries)| !entries.is_empty())
    }
}

/// An entry with its real time.
#[derive(Clone, Copy, Debug)]
pub struct TimedEntry<'a> {
    /// The entry.
    pub entry: &'a Entry,
    /// Time since the start of the measure. For a grace note, that of the entry
    /// it leads to.
    pub at: Fraction,
    /// How long it really lasts. Zero for a grace note.
    pub length: Fraction,
}

/// Works out when each entry of a stretch really sounds, with its tuplets.
#[must_use]
pub fn timed(start: Fraction, entries: &[Entry]) -> Vec<TimedEntry<'_>> {
    // The tuplets that are open: the written time left in each, and its ratio.
    let mut open: Vec<(Fraction, Fraction)> = Vec::new();
    let mut at = start;
    let mut result = Vec::with_capacity(entries.len());
    for entry in entries {
        let mut length = Fraction::ZERO;
        if entry.grace.is_none() {
            let tuplets = entry.tuplets.iter().filter(|tuplet| tuplet.count > 0);
            open.extend(tuplets.map(|tuplet| (tuplet.written_length(), tuplet.ratio())));
            length = entry.duration.length();
            for (left, ratio) in open.iter_mut().rev() {
                *left -= length;
                length = length * *ratio;
            }
            open.retain(|(left, _)| *left > Fraction::ZERO);
        }
        result.push(TimedEntry { entry, at, length });
        at += length;
    }
    result
}

/// The barline at the end of a measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Barline {
    /// One thin line.
    #[default]
    Normal,
    /// Two thin lines.
    Double,
    /// A thin and a thick line.
    Final,
    /// One thick line.
    Heavy,
    /// A dashed line.
    Dashed,
    /// A dotted line.
    Dotted,
    /// A short line at the top of the staff.
    Tick,
    /// A line through the middle of the staff only.
    Short,
    /// None.
    Hidden,
}

/// A first, second or later ending.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ending {
    /// Its identity.
    pub id: MarkId,
    /// The passes it is played on, such as 1.
    #[serde(default, skip_serializing_if = "is_default")]
    pub passes: Vec<u8>,
    /// Text in place of the numbers.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: Option<Text>,
    /// How many measures it covers.
    pub measures: u16,
    /// Whether the bracket is closed at the end.
    #[serde(default, skip_serializing_if = "is_default")]
    pub closed: bool,
}

/// A sign or instruction for finding the way through the piece.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Navigation {
    /// Its identity.
    pub id: MarkId,
    /// What it means.
    pub kind: NavigationKind,
    /// The text that is printed, when it is not the usual one.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: Option<Text>,
}

/// The kinds of navigation. Signs apply at the start of their measure, and
/// instructions at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationKind {
    /// The segno sign.
    Segno,
    /// The coda sign, where the coda starts.
    Coda,
    /// Go to the coda, when coming from a jump.
    ToCoda,
    /// Stop here, when coming from a jump.
    Fine,
    /// Go back to the start.
    DaCapo(Until),
    /// Go back to the segno.
    DalSegno(Until),
}

/// Where the music goes on to after a jump back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Until {
    /// To the end.
    #[default]
    End,
    /// To Fine.
    Fine,
    /// To "to Coda", then to the coda.
    Coda,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Duration, Grace, Ids, NoteValue, Tuplet};

    fn rests(durations: &[Duration]) -> Vec<Entry> {
        let mut ids = Ids::default();
        durations
            .iter()
            .map(|&duration| Entry::rest(ids.next(), duration))
            .collect()
    }

    fn starts(entries: &[Entry]) -> Vec<Fraction> {
        let timed = timed(Fraction::ZERO, entries);
        timed.iter().map(|entry| entry.at).collect()
    }

    #[test]
    fn a_triplet_takes_the_time_of_two() {
        let mut entries = rests(&[NoteValue::Eighth.into(); 4]);
        entries[0].tuplets = vec![Tuplet::new(3, 2, NoteValue::Eighth)];
        let expected = [(0, 1), (1, 12), (1, 6), (1, 4)];
        assert_eq!(
            starts(&entries),
            expected.map(|(top, bottom)| Fraction::new(top, bottom))
        );
    }

    #[test]
    fn an_inner_tuplet_fills_its_place_in_the_outer_one() {
        // A quarter-note triplet whose second quarter is an eighth-note triplet.
        let (quarter, eighth) = (NoteValue::Quarter.into(), NoteValue::Eighth.into());
        let mut entries = rests(&[quarter, eighth, eighth, eighth, quarter, quarter]);
        entries[0].tuplets = vec![Tuplet::new(3, 2, NoteValue::Quarter)];
        entries[1].tuplets = vec![Tuplet::new(3, 2, NoteValue::Eighth)];
        let expected = [(0, 1), (1, 6), (2, 9), (5, 18), (1, 3), (1, 2)];
        assert_eq!(
            starts(&entries),
            expected.map(|(top, bottom)| Fraction::new(top, bottom))
        );
    }

    #[test]
    fn grace_notes_take_no_time() {
        let mut entries = rests(&[NoteValue::Eighth.into(), NoteValue::Quarter.into()]);
        entries[0].grace = Some(Grace { slashed: true });
        assert_eq!(starts(&entries), [Fraction::ZERO; 2]);
    }
}

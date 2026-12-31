use std::collections::{BTreeMap, HashSet};

use melodia_model::{
    Barline, Beam, Clef, ClefChange, Duration, Ending, Entry, Fraction, InstrumentId, Interval,
    KeyChange, KeySignature, LAYERS, Mode, NoteValue, Passage, Pitch, Sound, StaffId, SystemStart,
    Text, TimePart, TimeSignature, TimeSymbol, timed,
};
use roxmltree::Node;

use super::directions::{self, OpenLines};
use super::note::{self, OpenTuplet};
use super::{Reader, child, child_number, child_text, read_clef, read_staff_details, staff_number};

/// What carries over from one measure of a part to the next.
pub(super) struct Part<'a> {
    pub(super) staves: &'a [StaffId],
    /// From the written to the sounding pitch.
    pub(super) to_sounding: Interval,
    pub(super) lines: OpenLines,
    /// Whether its keys are drums.
    pub(super) is_percussion: bool,
    /// The drums that the part names, as MIDI keys.
    drums: BTreeMap<&'a str, u8>,
    divisions: i64,
    /// The measure in which the open ending started.
    ending: Option<usize>,
    is_first: bool,
}

impl Part<'_> {
    /// A staff by its number in the file. Unknown numbers mean the last staff.
    pub(super) fn staff(&self, number: usize) -> StaffId {
        self.staves[number.clamp(1, self.staves.len()) - 1]
    }

    /// The staff that a direction or chord symbol is for.
    pub(super) fn staff_of(&self, node: Node<'_, '_>) -> StaffId {
        self.staff(child_number(node, "staff").unwrap_or(1))
    }

    /// The drum that a note names. A part with only one need not name it.
    pub(super) fn drum(&self, name: Option<&str>) -> Option<u8> {
        match name {
            Some(name) => self.drums.get(name).copied(),
            None => self
                .drums
                .values()
                .next()
                .filter(|_| self.drums.len() == 1)
                .copied(),
        }
    }

    /// The time that a number of divisions takes.
    pub(super) fn time(&self, divisions: i64) -> Fraction {
        Fraction::checked_new(divisions, self.divisions.saturating_mul(4)).unwrap_or_default()
    }

    fn duration_of(&self, node: Node<'_, '_>) -> Fraction {
        let divisions = child_number::<f64>(node, "duration").unwrap_or(0.0);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "MusicXML divisions are whole numbers, though some write 1.0"
        )]
        self.time(divisions.round() as i64)
    }
}

/// An entry that was read, with the time the file gives it.
pub(super) struct Placed {
    pub(super) entry: Entry,
    pub(super) at: Fraction,
    pub(super) length: Fraction,
    /// The staff of the first note.
    pub(super) staff: StaffId,
    /// How many beams join it to the entry before.
    pub(super) beams_before: u8,
    /// Whether a beam goes on from it.
    pub(super) beam_goes_on: bool,
    /// The staff position of a rest, as the note that would be there.
    pub(super) rest_on: Option<Pitch>,
}

/// A voice of the file within one measure.
#[derive(Default)]
struct Voice {
    entries: Vec<Placed>,
    tuplets: Vec<OpenTuplet>,
}

/// Voices are numbered, but may have any name. Numbers are ordered as such.
type VoiceKey = (u32, String);

pub(super) fn read_part(
    reader: &mut Reader,
    part: Node<'_, '_>,
    instrument: InstrumentId,
    drums: BTreeMap<&str, u8>,
    staves: &[StaffId],
) {
    let mut state = Part {
        staves,
        to_sounding: Interval::UNISON,
        lines: OpenLines::default(),
        is_percussion: (reader.piece.instruments.iter())
            .any(|own| own.id == instrument && own.sound == Sound::Percussion),
        drums,
        divisions: 1,
        ending: None,
        is_first: reader.piece.instruments.first().map(|first| first.id) == Some(instrument),
    };
    let measures = part.children().filter(|node| node.has_tag_name("measure"));
    for (index, node) in measures.enumerate() {
        read_measure(reader, &mut state, index, node);
    }
    let transposition = state.to_sounding.inverted();
    let own = reader.piece.instruments.iter_mut();
    for own in own.filter(|own| own.id == instrument) {
        own.transposition = transposition;
    }
}

fn read_measure(reader: &mut Reader, part: &mut Part<'_>, index: usize, node: Node<'_, '_>) {
    let mut voices: BTreeMap<VoiceKey, Voice> = BTreeMap::new();
    let mut last_voice = VoiceKey::default();
    let mut at = Fraction::ZERO;
    let mut end = Fraction::ZERO;
    for item in node.children().filter(Node::is_element) {
        match item.tag_name().name() {
            "attributes" => attributes(reader, part, index, at, item),
            "note" => {
                if child(item, "chord").is_some() {
                    let voice = voices.get_mut(&last_voice);
                    if let Some(last) = voice.and_then(|voice| voice.entries.last_mut()) {
                        note::add_to_chord(reader, part, item, last);
                    }
                    continue;
                }
                last_voice = voice_key(item);
                let grace = child(item, "grace").is_some();
                let length = if grace {
                    Fraction::ZERO
                } else {
                    part.duration_of(item)
                };
                let voice = voices.entry(last_voice.clone()).or_default();
                let placed = note::read(reader, part, item, (at, length), &mut voice.tuplets);
                voice.entries.extend(placed);
                note::end_tuplets(item, &mut voice.tuplets, &mut voice.entries);
                at += length;
            }
            "backup" => at = (at - part.duration_of(item)).max(Fraction::ZERO),
            "forward" => at += part.duration_of(item),
            "direction" => {
                let offset = child_number(item, "offset").map_or(Fraction::ZERO, |d| part.time(d));
                let at = (at + offset).max(Fraction::ZERO);
                directions::read(reader, part, index, at, item);
            }
            "harmony" => directions::read_chord(reader, part, index, at, item),
            "barline" => barline(reader, part, index, item),
            "print" => {
                if item.attribute("new-page") == Some("yes") {
                    reader.system_break(index, SystemStart::Page);
                } else if item.attribute("new-system") == Some("yes") {
                    reader.system_break(index, SystemStart::System);
                }
            }
            "sound" => directions::read_sound(reader, index, at, item),
            _ => reader.leave_out(item),
        }
        end = end.max(at);
    }

    let nominal = reader.piece.measure_length(index);
    let has_music = !voices.is_empty();
    let measure = &mut reader.piece.measures[index];
    let is_short = part.is_first && has_music && end > Fraction::ZERO && end < nominal;
    if is_short || end > nominal {
        measure.length = Some(end);
    }
    if node.attribute("implicit") == Some("yes") || node.attribute("number") == Some("0") {
        measure.unnumbered = true;
    }
    let length = measure.length.unwrap_or(nominal);
    place_voices(reader, part, index, length, voices);
    join_rolls(reader, part, index);
}

/// Joins the chords that are rolled as one over several staves.
fn join_rolls(reader: &mut Reader, part: &Part<'_>, index: usize) {
    let numbers = std::mem::take(&mut reader.rolls);
    if numbers.len() < 2 {
        return;
    }
    let music = &mut reader.piece.measures[index].music;
    // The rolls of the staves below, by their time and number.
    let mut below: HashSet<(Fraction, &str)> = HashSet::new();
    for staff in part.staves.iter().rev() {
        let mut own = Vec::new();
        for layer in music
            .get_mut(staff)
            .into_iter()
            .flat_map(|music| &mut music.layers)
        {
            let first = std::iter::once((Fraction::ZERO, &mut layer.first));
            let second = layer.second.iter_mut();
            for (at, entries) in first.chain(second.map(|one| (one.at, &mut one.entries))) {
                let times: Vec<_> = timed(at, entries).iter().map(|one| one.at).collect();
                for (entry, at) in entries.iter_mut().zip(times) {
                    for mark in &mut entry.articulations {
                        if let Some(number) = numbers.get(&mark.id) {
                            mark.joins_below = below.contains(&(at, number.as_str()));
                            own.push((at, number.as_str()));
                        }
                    }
                }
            }
        }
        below.extend(own);
    }
}

fn voice_key(node: Node<'_, '_>) -> VoiceKey {
    let name = child_text(node, "voice").unwrap_or("1");
    (name.parse().unwrap_or(u32::MAX), name.to_owned())
}

/// Turns the voices of the file into layers.
fn place_voices(
    reader: &mut Reader,
    part: &Part<'_>,
    index: usize,
    length: Fraction,
    voices: BTreeMap<VoiceKey, Voice>,
) {
    let mut by_staff: BTreeMap<StaffId, Vec<Vec<Placed>>> = BTreeMap::new();
    for voice in voices.into_values() {
        for (staff, mut entries) in split_by_staff(voice.entries) {
            for placed in &mut entries {
                for note in &mut placed.entry.notes {
                    // A note on its own staff is not a cross-staff note.
                    note.cross_staff = note.cross_staff.filter(|&other| other != staff);
                }
            }
            by_staff.entry(staff).or_default().push(entries);
        }
    }
    for (staff, voices) in by_staff {
        debug_assert!(part.staves.contains(&staff));
        let alone = voices.len() == 1;
        let changes: Vec<(Fraction, Clef)> = std::iter::once(Fraction::ZERO)
            .chain(
                reader.piece.measures[index]
                    .music
                    .get(&staff)
                    .into_iter()
                    .flat_map(|music| music.clefs.iter().map(|change| change.at)),
            )
            .map(|at| (at, reader.piece.clef_at(staff, index, at)))
            .collect();
        let clefs = |at| {
            let current = changes.iter().rev().find(|(from, _)| *from <= at);
            current.map_or(Clef::TREBLE, |&(_, clef)| clef)
        };
        let measure = &mut reader.piece.measures[index];
        for (number, voice) in voices.into_iter().enumerate() {
            // An empty staff shows a whole rest by itself.
            if let [only] = voice.as_slice()
                && only.entry.is_rest()
                && only.length == length
                && (alone || only.entry.hidden)
            {
                continue;
            }
            let layer = &mut measure.staff_mut(staff).layers[number % LAYERS];
            let start = if number < LAYERS {
                Fraction::ZERO
            } else {
                voice.first().map_or(Fraction::ZERO, |first| first.at)
            };
            let mut entries: Vec<Entry> = Vec::new();
            let mut at = start;
            let mut flags_before = 0;
            let mut in_beam = false;
            for mut placed in voice {
                if placed.at < at {
                    *reader.left_out.entry("note".to_owned()).or_default() += 1;
                    continue;
                }
                fill_gap(&mut reader.document.ids, &mut entries, placed.at - at);
                at = placed.at + placed.length;
                let flags = placed.entry.duration.value.flags();
                placed.entry.beam = match placed.beams_before {
                    _ if flags == 0 => Beam::Auto,
                    // Rests have no beams of their own.
                    0 if in_beam && placed.entry.is_rest() => Beam::Join,
                    0 => Beam::Break,
                    beams if beams < flags.min(flags_before) => Beam::Partial(beams),
                    _ => Beam::Join,
                };
                if placed.entry.grace.is_none() && !placed.entry.is_rest() {
                    in_beam = placed.beam_goes_on;
                }
                if placed.entry.grace.is_none() || flags_before == 0 {
                    flags_before = flags;
                }
                if let Some(pitch) = placed.rest_on.filter(|_| placed.entry.is_rest()) {
                    let middle = clefs(placed.at).bottom_line() + 4;
                    let position = i8::try_from(pitch.diatonic() - middle);
                    placed.entry.rest_position = position.ok();
                }
                entries.push(placed.entry);
            }
            if number < LAYERS {
                layer.first = entries;
            } else {
                layer.second.push(Passage { at: start, entries });
            }
        }
    }
}

/// Gives a voice to the staff that holds most of it. A voice that is on two
/// staves at the same time is really two.
fn split_by_staff(mut entries: Vec<Placed>) -> Vec<(StaffId, Vec<Placed>)> {
    let mut counts: BTreeMap<StaffId, usize> = BTreeMap::new();
    for placed in &entries {
        *counts.entry(placed.staff).or_default() += 1;
    }
    entries.sort_by_key(|placed| placed.at);
    let overlaps = entries
        .windows(2)
        .any(|pair| pair[1].at < pair[0].at + pair[0].length);
    if overlaps && counts.len() > 1 {
        let mut result: Vec<(StaffId, Vec<Placed>)> =
            counts.keys().map(|&staff| (staff, Vec::new())).collect();
        for placed in entries {
            if let Some((_, own)) = result.iter_mut().find(|(staff, _)| *staff == placed.staff) {
                own.push(placed);
            }
        }
        return result;
    }
    let most = counts.values().copied().max();
    let home = counts.iter().find(|&(_, &count)| Some(count) == most);
    home.map(|(&staff, _)| vec![(staff, entries)])
        .unwrap_or_default()
}

/// Layers have no gaps, so what the file skips becomes hidden rests.
fn fill_gap(ids: &mut melodia_model::Ids, entries: &mut Vec<Entry>, mut gap: Fraction) {
    while gap > Fraction::ZERO {
        let fits = |value: &NoteValue| value.length() <= gap;
        let Some(value) = NoteValue::ALL.into_iter().rev().find(fits) else {
            break;
        };
        let mut rest = Entry::rest(ids.next(), value);
        rest.hidden = true;
        entries.push(rest);
        gap -= value.length();
    }
}

fn attributes(
    reader: &mut Reader,
    part: &mut Part<'_>,
    index: usize,
    at: Fraction,
    node: Node<'_, '_>,
) {
    if let Some(divisions) = child_number(node, "divisions").filter(|&number: &i64| number > 0) {
        part.divisions = divisions;
    }
    if let Some(transpose) = child(node, "transpose") {
        let number = |name| child_number::<i32>(transpose, name).unwrap_or(0);
        let octaves = number("octave-change");
        part.to_sounding = Interval {
            steps: number("diatonic") + octaves * 7,
            semitones: number("chromatic") + octaves * 12,
        };
    }
    let style = child(node, "measure-style");
    if style.is_some_and(|style| child(style, "multiple-rest").is_some())
        && let Some(layout) = reader.document.layouts.first_mut()
    {
        // Which measures those are follows from the music.
        layout.join_rests = Some(2);
    }
    let measure = &mut reader.piece.measures[index];
    for item in node.children().filter(Node::is_element) {
        match item.tag_name().name() {
            "key" => {
                let Some(key) = read_key(item, part.to_sounding) else {
                    continue;
                };
                let only = item.attribute("number").map(|_| staff_number(item));
                if part.is_first && only.is_none_or(|staff| staff == 1) {
                    measure.key = Some(key);
                } else if measure.key.map(|change| change.key) != Some(key.key) {
                    for (number, &staff) in (1..).zip(part.staves) {
                        if only.is_none_or(|only| only == number) {
                            measure.staff_mut(staff).key = Some(key);
                        }
                    }
                }
            }
            "time" => {
                let Some(time) = read_time(item) else {
                    continue;
                };
                let only = item.attribute("number").map(|_| staff_number(item));
                if part.is_first && only.is_none_or(|staff| staff == 1) {
                    measure.time = Some(time);
                } else if measure.time.as_ref() != Some(&time) {
                    for (number, &staff) in (1..).zip(part.staves) {
                        if only.is_none_or(|only| only == number) {
                            measure.staff_mut(staff).time = Some(time.clone());
                        }
                    }
                }
            }
            "clef" => {
                let Some(clef) = read_clef(item) else {
                    continue;
                };
                let staff = part.staff(staff_number(item));
                // The first clef belongs to the staff itself.
                let own = reader.piece.staves.iter().find(|own| own.id == staff);
                let is_own = own.is_some_and(|own| own.clef == clef);
                if index == 0 && at == Fraction::ZERO && is_own {
                    continue;
                }
                let clefs = &mut measure.staff_mut(staff).clefs;
                let place = clefs.partition_point(|change| change.at <= at);
                let hidden = item.attribute("print-object") == Some("no");
                clefs.insert(place, ClefChange { at, clef, hidden });
            }
            "staff-details" => {
                let staff = part.staff(staff_number(item));
                let own = reader.piece.staves.iter().find(|own| own.id == staff);
                let usual = own.map(|own| own.attributes.clone()).unwrap_or_default();
                let mut here = usual.clone();
                // Changes within the piece are not read yet.
                if !read_staff_details(item, &mut here) || here != usual {
                    *reader.left_out.entry("staff-details".into()).or_default() += 1;
                }
            }
            "divisions" | "staves" | "transpose" => {}
            "measure-style" if child(item, "multiple-rest").is_some() => {}
            other => *reader.left_out.entry(other.to_owned()).or_default() += 1,
        }
    }
}

fn read_key(node: Node<'_, '_>, to_sounding: Interval) -> Option<KeyChange> {
    let written = KeySignature {
        fifths: child_number::<i8>(node, "fifths")?.clamp(-7, 7),
        mode: match child_text(node, "mode") {
            Some("minor") => Mode::Minor,
            _ => Mode::Major,
        },
    };
    Some(KeyChange {
        key: written.transposed(to_sounding),
        hidden: node.attribute("print-object") == Some("no"),
    })
}

fn read_time(node: Node<'_, '_>) -> Option<TimeSignature> {
    let mut parts = Vec::new();
    let mut counts = Vec::new();
    for item in node.children().filter(Node::is_element) {
        let text = item.text().unwrap_or_default().trim();
        match item.tag_name().name() {
            "beats" => {
                counts = text
                    .split('+')
                    .filter_map(|count| count.trim().parse().ok())
                    .filter(|&count: &u16| count > 0)
                    .collect();
            }
            "beat-type" => {
                let whole = Fraction::checked_new(1, text.parse().ok()?)?;
                let unit = Duration::from_length(whole).filter(|unit| unit.dots == 0)?;
                parts.push(TimePart {
                    counts: std::mem::take(&mut counts),
                    unit: unit.value,
                });
            }
            _ => {}
        }
    }
    parts.retain(|part| !part.counts.is_empty());
    let symbol = match node.attribute("symbol") {
        _ if node.attribute("print-object") == Some("no") => TimeSymbol::Hidden,
        Some("common") => TimeSymbol::Common,
        Some("cut") => TimeSymbol::Cut,
        _ => TimeSymbol::Numbers,
    };
    (!parts.is_empty()).then_some(TimeSignature { parts, symbol })
}

fn barline(reader: &mut Reader, part: &mut Part<'_>, index: usize, node: Node<'_, '_>) {
    for item in node.children().filter(Node::is_element) {
        match item.tag_name().name() {
            "fermata" | "segno" | "coda" => reader.leave_out(item),
            _ => {}
        }
    }
    // Barlines are the same in every part.
    if !part.is_first {
        return;
    }
    let ids = &mut reader.document.ids;
    let is_left = node.attribute("location") == Some("left");
    let style = child_text(node, "bar-style").map(|style| match style {
        "light-light" => Barline::Double,
        "light-heavy" => Barline::Final,
        "heavy" | "heavy-heavy" | "heavy-light" => Barline::Heavy,
        "dashed" => Barline::Dashed,
        "dotted" => Barline::Dotted,
        "tick" => Barline::Tick,
        "short" => Barline::Short,
        "none" => Barline::Hidden,
        _ => Barline::Normal,
    });
    let repeat = child(node, "repeat");
    if let Some(style) = style
        && repeat.is_none()
    {
        // A barline on the left is the one at the end of the measure before.
        let owner = if is_left {
            index.checked_sub(1)
        } else {
            Some(index)
        };
        if let Some(owner) = owner {
            reader.piece.measures[owner].barline = style;
        }
    }
    let measure = &mut reader.piece.measures[index];
    if let Some(repeat) = repeat {
        if repeat.attribute("direction") == Some("forward") {
            measure.repeat_start = true;
        } else {
            let times = repeat
                .attribute("times")
                .and_then(|times| times.parse().ok());
            measure.repeat_end = Some(times.unwrap_or(2));
        }
    }
    let Some(ending) = child(node, "ending") else {
        return;
    };
    if ending.attribute("type") == Some("start") {
        let numbers = ending.attribute("number").unwrap_or_default();
        let passes = numbers
            .split([',', ' '])
            .filter_map(|number| number.trim().trim_end_matches('.').parse().ok())
            .collect();
        let text = ending.text().map(str::trim).unwrap_or_default();
        let usual = |text: &str| {
            text.chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ' '))
        };
        measure.ending = Some(Ending {
            id: ids.next(),
            passes,
            text: (!usual(text)).then(|| Text::plain(text)),
            measures: 1,
            closed: false,
        });
        part.ending = Some(index);
    } else if let Some(start) = part.ending.take()
        && let Some(open) = &mut reader.piece.measures[start].ending
    {
        open.measures = u16::try_from(index - start + 1).unwrap_or(u16::MAX);
        open.closed = ending.attribute("type") == Some("stop");
    }
}

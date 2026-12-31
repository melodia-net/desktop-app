//! Writes the measures of one instrument.

use std::collections::{BTreeMap, HashMap, HashSet};

use melodia_model::{
    Barline, Clef, ClefSign, EntryId, Fraction, Instrument, Interval, KeyChange, LyricLine, MarkId,
    Measure, MeasureId, Mode, StaffAttributeChanges, StaffId, SystemStart, TimeSignature,
    TimeSymbol, TimedEntry, timed,
};

use super::accidentals::Accidentals;
use super::beams::beams;
use super::marks::{Item, LineEnd};
use super::xml::Xml;
use super::{LeftOut, Writer, part_id};

/// A stretch of entries with a voice of its own.
pub(super) struct Voice<'a> {
    pub(super) number: usize,
    /// The place of its staff in the instrument.
    pub(super) staff: usize,
    pub(super) start: Fraction,
    pub(super) entries: Vec<TimedEntry<'a>>,
}

/// Where an entry is.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) measure: usize,
    pub(super) staff: usize,
    pub(super) at: Fraction,
    pub(super) length: Fraction,
    /// Its place in the order of the file.
    pub(super) order: usize,
}

/// What stays the same, or carries over, from measure to measure.
pub(super) struct Part<'w, 'a> {
    pub(super) writer: &'w mut Writer<'a>,
    pub(super) instrument: &'a Instrument,
    pub(super) is_first: bool,
    /// Its identity in the file.
    pub(super) id: String,
    /// Units of time in a quarter note.
    divisions: i64,
    /// When each measure starts.
    pub(super) starts: Vec<Fraction>,
    pub(super) measures: HashMap<MeasureId, usize>,
    pub(super) places: HashMap<EntryId, Place>,
    /// Where ties end: the staff, the time since the start and the pitch.
    pub(super) tie_ends: HashSet<(usize, Fraction, i32)>,
    pub(super) line_ends: HashMap<EntryId, Vec<LineEnd>>,
    /// Whether the last syllable of a line of lyrics goes on.
    pub(super) open_words: HashMap<(usize, usize, LyricLine), bool>,
    /// The numbers of chords that are rolled as one, by their marks.
    pub(super) rolls: HashMap<MarkId, usize>,
    /// Each staff's own key and time signature.
    own_keys: Vec<Option<KeyChange>>,
    own_times: Vec<Option<TimeSignature>>,
    key: KeyChange,
    time: TimeSignature,
    transpositions: Vec<Interval>,
}

/// What is the same for all notes of a measure.
pub(super) struct Context {
    pub(super) index: usize,
    pub(super) accidentals: Accidentals,
    pub(super) transpositions: Vec<Interval>,
}

impl<'a> Writer<'a> {
    pub(super) fn part(&mut self, xml: &mut Xml, instrument: &'a Instrument, index: usize) {
        let piece = self.piece;
        let staves = instrument.staves.len();
        let measures = piece.measures.iter().enumerate();
        let rolls = (0..piece.measures.len()).flat_map(|index| {
            let joined = piece.joined_rolls(index).into_iter().zip(1..);
            joined.flat_map(|(chords, number)| chords.into_iter().map(move |one| (one.0, number)))
        });
        let mut part = Part {
            writer: self,
            instrument,
            is_first: index == 0,
            id: part_id(index),
            divisions: 1,
            starts: piece.measure_starts(),
            measures: measures.map(|(index, one)| (one.id, index)).collect(),
            places: HashMap::new(),
            tie_ends: HashSet::new(),
            line_ends: HashMap::new(),
            open_words: HashMap::new(),
            rolls: rolls.collect(),
            own_keys: vec![None; staves],
            own_times: vec![None; staves],
            key: KeyChange::default(),
            time: TimeSignature::default(),
            transpositions: vec![Interval::UNISON; staves],
        };
        part.survey();
        part.count_styles();
        let mut items = part.items();
        part.fit_marks(&items);
        let numbers = piece.measure_numbers();
        let endings = endings(&piece.measures);
        for (index, measure) in piece.measures.iter().enumerate() {
            let number = numbers[index].map_or_else(|| format!("X{index}"), |n| n.to_string());
            let implicit = measure.unnumbered.then_some("yes");
            let attributes = [("number", Some(number.as_str())), ("implicit", implicit)];
            let items = items.remove(&index).unwrap_or_default();
            xml.element("measure", &attributes, |xml| {
                part.system_break(xml, measure);
                let (context, clefs) = part.attributes(xml, index, measure);
                left_barline(xml, measure);
                part.music(xml, context, items, clefs);
                right_barline(xml, measure, endings.get(&index).copied());
            });
        }
    }
}

impl<'a> Part<'_, 'a> {
    /// The voices of a measure, staff by staff.
    pub(super) fn voices(&self, index: usize) -> Vec<Voice<'a>> {
        let piece = self.writer.piece;
        let staves = &self.instrument.staves;
        let mut voices = Vec::new();
        for (staff, id) in staves.iter().enumerate() {
            let Some(music) = piece.measures[index].music.get(id) else {
                continue;
            };
            for (layer, source) in music.layers.iter().enumerate() {
                let number = staff * music.layers.len() + layer + 1;
                let second = number + staves.len() * music.layers.len();
                let first = (number, Fraction::ZERO, source.first.as_slice());
                let passages = source.second.iter();
                let passages =
                    passages.map(|passage| (second, passage.at, passage.entries.as_slice()));
                voices.extend(
                    std::iter::once(first)
                        .chain(passages)
                        .filter(|(_, _, entries)| !entries.is_empty())
                        .map(|(number, start, entries)| Voice {
                            number,
                            staff,
                            start,
                            entries: timed(start, entries),
                        }),
                );
            }
        }
        voices
    }

    /// Counts the regions that look different in a way that is not written.
    /// Another transposition is.
    fn count_styles(&mut self) {
        let known = &self.writer.document.styles.staff_styles;
        let staves = self.writer.piece.staves.iter();
        let regions = staves
            .filter(|staff| self.instrument.staves.contains(&staff.id))
            .flat_map(|staff| &staff.styles);
        let lost = regions.filter(|region| {
            let style = known.iter().find(|style| style.id == region.style);
            style.is_some_and(|style| {
                let written = StaffAttributeChanges {
                    transposition: style.changes.transposition,
                    ..StaffAttributeChanges::default()
                };
                style.changes != written
            })
        });
        for _ in 0..lost.count() {
            self.writer.leave_out(LeftOut::StaffStyle);
        }
    }

    /// Finds the unit of time, and where each entry and the end of each tie is.
    fn survey(&mut self) {
        let mut divisions = Some(1_i64);
        let mut fit = |at: Fraction| {
            divisions = divisions.and_then(|current| finer(current, at));
        };
        let mut order = 0;
        for index in 0..self.writer.piece.measures.len() {
            fit(self.writer.piece.measure_length(index));
            for voice in self.voices(index) {
                fit(voice.start);
                for timed in &voice.entries {
                    let end = timed.at + timed.length;
                    fit(end);
                    let place = Place {
                        measure: index,
                        staff: voice.staff,
                        at: timed.at,
                        length: timed.length,
                        order,
                    };
                    order += 1;
                    self.places.insert(timed.entry.id, place);
                    for note in &timed.entry.notes {
                        if note.tie.is_some_and(|tie| !tie.let_ring) {
                            let end = self.starts[index] + end;
                            let pitch = note.pitch.midi_quarter_tones();
                            self.tie_ends.insert((voice.staff, end, pitch));
                        }
                    }
                }
            }
        }
        // Divides well by the usual tuplets. Only used where nothing fits.
        const FALLBACK: i64 = 645_120;
        self.divisions = divisions.unwrap_or(FALLBACK);
    }

    /// Makes the unit of time fit marks between the notes too, as far as it can.
    fn fit_marks(&mut self, items: &BTreeMap<usize, Vec<Item>>) {
        let staves = &self.instrument.staves;
        let measures = self.writer.piece.measures.iter();
        let clefs = measures
            .flat_map(|measure| staves.iter().filter_map(|staff| measure.music.get(staff)))
            .flat_map(|music| music.clefs.iter().map(|change| change.at));
        for at in items.values().flatten().map(|item| item.at).chain(clefs) {
            self.divisions = finer(self.divisions, at).unwrap_or(self.divisions);
        }
    }

    /// The nearest whole number of units.
    pub(super) fn ticks(&self, at: Fraction) -> i64 {
        let units = at * 4 * self.divisions;
        (units + Fraction::new(1, 2)).floor()
    }

    fn system_break(&self, xml: &mut Xml, measure: &Measure) {
        if !self.is_first || self.starts.is_empty() {
            return;
        }
        let writer = &self.writer;
        let start = writer
            .document
            .score()
            .and_then(|score| score.pieces.get(&writer.piece.id)?.systems.get(&measure.id))
            .map(|system| system.start);
        let is_first = writer.piece.measures.first().map(|first| first.id) == Some(measure.id);
        match start {
            Some(SystemStart::Page) if !is_first => {
                xml.empty("print", &[("new-page", Some("yes"))]);
            }
            Some(SystemStart::System) if !is_first => {
                xml.empty("print", &[("new-system", Some("yes"))]);
            }
            _ => {}
        }
    }

    /// Writes the signatures at the start of a measure. Returns what its notes
    /// need, and the clefs that come later in it.
    fn attributes(
        &mut self,
        xml: &mut Xml,
        index: usize,
        measure: &Measure,
    ) -> (Context, Vec<(usize, Fraction, Clef, bool)>) {
        let piece = self.writer.piece;
        let styles = &self.writer.document.styles;
        let staves = &self.instrument.staves;
        let music = |staff: &StaffId| measure.music.get(staff);
        let is_start = index == 0;

        let transpositions: Vec<Interval> = staves
            .iter()
            .map(|&staff| piece.transposition_at(styles, staff, index, Fraction::ZERO))
            .collect();
        self.key = measure.key.unwrap_or(self.key);
        if let Some(time) = &measure.time {
            self.time = time.clone();
        }
        let mut keys = Vec::new();
        let mut times = Vec::new();
        let mut transposed = Vec::new();
        let mut clefs = Vec::new();
        for (staff, id) in staves.iter().enumerate() {
            let own = music(id);
            let own_key = own.and_then(|own| own.key);
            let own_time = own.and_then(|own| own.time.clone());
            let moves = self.transpositions[staff] != transpositions[staff];
            let key_changes = own_key.is_some()
                || (measure.key.is_some() && self.own_keys[staff].is_none())
                || is_start
                || moves;
            let time_changes = own_time.is_some()
                || (measure.time.is_some() && self.own_times[staff].is_none())
                || is_start;
            self.own_keys[staff] = own_key.or(self.own_keys[staff]);
            self.own_times[staff] = own_time.or_else(|| self.own_times[staff].take());
            if key_changes {
                let mut key = self.own_keys[staff].unwrap_or(self.key);
                key.key = key.key.transposed(transpositions[staff]);
                keys.push((staff, key));
            }
            if time_changes {
                times.push((staff, self.time_of(staff).clone()));
            }
            if moves {
                transposed.push((staff, transpositions[staff]));
            }
            let changes = own.map(|own| own.clefs.as_slice()).unwrap_or_default();
            if is_start && !changes.iter().any(|change| change.at == Fraction::ZERO) {
                let first = piece.staff(*id).map_or(Clef::TREBLE, |staff| staff.clef);
                clefs.push((staff, Fraction::ZERO, first, false));
            }
            clefs.extend(
                changes
                    .iter()
                    .map(|change| (staff, change.at, change.clef, change.hidden)),
            );
        }
        self.transpositions.clone_from(&transpositions);

        let (now, later): (Vec<_>, Vec<_>) = clefs
            .into_iter()
            .partition(|(_, at, ..)| *at <= Fraction::ZERO);
        let all = staves.len();
        let changes = [keys.len(), times.len(), transposed.len(), now.len()];
        if is_start || changes.iter().any(|&count| count > 0) {
            xml.element("attributes", &[], |xml| {
                if is_start {
                    xml.text("divisions", &[], self.divisions);
                }
                for_staves(&keys, all, |number, key| write_key(xml, number, *key));
                for_staves(&times, all, |number, time| write_time(xml, number, time));
                if is_start && all > 1 {
                    xml.text("staves", &[], all);
                }
                for &(staff, _, clef, hidden) in &now {
                    write_clef(xml, (all > 1).then_some(staff), clef, hidden);
                }
                if is_start {
                    self.staff_details(xml);
                }
                for_staves(&transposed, all, |number, by| {
                    write_transpose(xml, number, *by);
                });
            });
        }

        let mut context = Context {
            index,
            accidentals: Accidentals::default(),
            transpositions,
        };
        self.accidentals(&mut context);
        (context, later)
    }

    fn staff_details(&self, xml: &mut Xml) {
        let staves = &self.instrument.staves;
        for (staff, id) in staves.iter().enumerate() {
            let staff_of_piece = self.writer.piece.staff(*id);
            let own = staff_of_piece.map(|staff| staff.attributes.clone());
            let own = own.unwrap_or_default();
            if own.lines != 5 || own.size != 100 {
                let number = (staff + 1).to_string();
                let number = (staves.len() > 1).then_some(number.as_str());
                xml.element("staff-details", &[("number", number)], |xml| {
                    if own.lines != 5 {
                        xml.text("staff-lines", &[], own.lines);
                    }
                    if own.size != 100 {
                        xml.text("staff-size", &[], own.size);
                    }
                });
            }
        }
    }

    fn time_of(&self, staff: usize) -> &TimeSignature {
        self.own_times[staff].as_ref().unwrap_or(&self.time)
    }

    /// The staff that a note is drawn on.
    pub(super) fn drawn_on(&self, home: usize, other: Option<StaffId>) -> usize {
        let staves = &self.instrument.staves;
        other
            .and_then(|other| staves.iter().position(|&staff| staff == other))
            .unwrap_or(home)
    }

    fn accidentals(&self, context: &mut Context) {
        let mut notes = Vec::new();
        for voice in self.voices(context.index) {
            for timed in &voice.entries {
                let time = (timed.at, timed.entry.grace.is_none());
                notes.extend(
                    timed
                        .entry
                        .notes
                        .iter()
                        .map(|note| (time, voice.staff, note)),
                );
            }
        }
        // Stable, so grace notes keep their order.
        notes.sort_by_key(|(time, ..)| *time);
        for ((at, is_full), home, note) in notes {
            let staff = self.drawn_on(home, note.cross_staff);
            let written = note.pitch.transposed(context.transpositions[home]);
            let key = self.own_keys[staff].unwrap_or(self.key).key;
            let key = key.transposed(context.transpositions[staff]);
            let now = self.starts[context.index] + at;
            let pitch = note.pitch.midi_quarter_tones();
            let is_tied = is_full && self.tie_ends.contains(&(home, now, pitch));
            context.accidentals.add(note, written, staff, key, is_tied);
        }
    }

    fn music(
        &mut self,
        xml: &mut Xml,
        mut context: Context,
        items: Vec<Item>,
        clefs: Vec<(usize, Fraction, Clef, bool)>,
    ) {
        let index = context.index;
        let length = self.writer.piece.measure_length(index);
        let mut cursor = Cursor::default();
        let mut by_staff: Vec<Vec<Item>> = self.instrument.staves.iter().map(|_| vec![]).collect();
        for item in items {
            by_staff[item.staff].push(item);
        }
        for (staff, at, clef, hidden) in clefs {
            by_staff[staff].push(Item::clef(staff, at, clef, hidden));
        }
        let mut voices = self.voices(index).into_iter().peekable();
        for (staff, mut items) in by_staff.into_iter().enumerate() {
            items.sort_by_key(|item| (item.at, item.phase));
            let mut items = items.into_iter().peekable();
            let own = std::iter::from_fn(|| voices.next_if(|voice| voice.staff == staff));
            let own: Vec<Voice<'_>> = own.collect();
            if own.is_empty() && length > Fraction::ZERO {
                self.go_to(xml, &mut cursor, Fraction::ZERO);
                while let Some(item) = items.next_if(|item| item.at < length) {
                    self.item(xml, &mut cursor, &item);
                }
                self.whole_rest(xml, staff, length);
                cursor.moved(length);
            }
            for voice in own {
                self.go_to(xml, &mut cursor, voice.start);
                let time = self.time_of(staff);
                let beams = beams(&voice.entries, time);
                let mut tuplets = super::note::tuplets(&voice.entries);
                for (order, timed) in voice.entries.iter().enumerate() {
                    let end = timed.at + timed.length;
                    while let Some(item) = items.next_if(|item| item.at < end) {
                        self.item(xml, &mut cursor, &item);
                    }
                    let tuplet = std::mem::take(&mut tuplets[order]);
                    self.entry(xml, &mut context, &voice, order, &beams[order], tuplet);
                    cursor.moved(end);
                }
            }
            for item in items {
                self.item(xml, &mut cursor, &item);
            }
        }
        // A measure that is not filled still has its length.
        if cursor.furthest < length {
            self.go_to(xml, &mut cursor, length);
        }
    }

    fn whole_rest(&self, xml: &mut Xml, staff: usize, length: Fraction) {
        xml.element("note", &[], |xml| {
            xml.empty("rest", &[("measure", Some("yes"))]);
            xml.text("duration", &[], self.ticks(length));
            xml.text("voice", &[], staff * melodia_model::LAYERS + 1);
            self.staff_number(xml, staff);
        });
    }

    /// Names the staff, where there is more than one.
    pub(super) fn staff_number(&self, xml: &mut Xml, staff: usize) {
        if self.instrument.staves.len() > 1 {
            xml.text("staff", &[], staff + 1);
        }
    }

    fn go_to(&self, xml: &mut Xml, cursor: &mut Cursor, at: Fraction) {
        let distance = self.ticks(at) - self.ticks(cursor.at);
        let name = if distance < 0 { "backup" } else { "forward" };
        if distance != 0 {
            xml.element(name, &[], |xml| xml.text("duration", &[], distance.abs()));
        }
        cursor.moved(at);
    }

    fn item(&self, xml: &mut Xml, cursor: &mut Cursor, item: &Item) {
        if let Some((clef, hidden)) = item.new_clef() {
            // A clef cannot have an offset.
            let back = cursor.at;
            self.go_to(xml, cursor, item.at);
            let several = self.instrument.staves.len() > 1;
            xml.element("attributes", &[], |xml| {
                write_clef(xml, several.then_some(item.staff), clef, hidden);
            });
            self.go_to(xml, cursor, back);
            return;
        }
        if item.is_sound() {
            // Few programs know that a sound can have an offset too.
            let back = cursor.at;
            self.go_to(xml, cursor, item.at);
            item.write(xml, 0, |_| {});
            self.go_to(xml, cursor, back);
            return;
        }
        let offset = self.ticks(item.at) - self.ticks(cursor.at);
        item.write(xml, offset, |xml| self.staff_number(xml, item.staff));
    }
}

/// The units in a quarter note that make a moment a whole number too. None when
/// there would be too many: programs read these numbers as 32 bits, and a long
/// measure has to fit.
fn finer(divisions: i64, at: Fraction) -> Option<i64> {
    const MOST: i64 = 1 << 21;
    let needed = (at * 4).denominator();
    let more = Fraction::new(divisions, needed).denominator();
    divisions.checked_mul(more).filter(|&all| all <= MOST)
}

/// Where the file is in a measure.
#[derive(Default)]
struct Cursor {
    at: Fraction,
    furthest: Fraction,
}

impl Cursor {
    fn moved(&mut self, to: Fraction) {
        self.at = to;
        self.furthest = self.furthest.max(to);
    }
}

/// Writes once what is the same for all staves, and else per staff.
fn for_staves<T: PartialEq>(
    values: &[(usize, T)],
    staves: usize,
    mut write: impl FnMut(Option<usize>, &T),
) {
    let same = values.windows(2).all(|pair| pair[0].1 == pair[1].1);
    if same && values.len() == staves {
        if let Some((_, value)) = values.first() {
            write(None, value);
        }
        return;
    }
    for (staff, value) in values {
        write(Some(*staff), value);
    }
}

fn number(staff: Option<usize>) -> Option<String> {
    staff.map(|staff| (staff + 1).to_string())
}

fn write_key(xml: &mut Xml, staff: Option<usize>, change: KeyChange) {
    let number = number(staff);
    let attributes = [
        ("number", number.as_deref()),
        ("print-object", change.hidden.then_some("no")),
    ];
    xml.element("key", &attributes, |xml| {
        xml.text("fifths", &[], change.key.fifths);
        let mode = match change.key.mode {
            Mode::Major => "major",
            Mode::Minor => "minor",
        };
        xml.text("mode", &[], mode);
    });
}

fn write_time(xml: &mut Xml, staff: Option<usize>, time: &TimeSignature) {
    let number = number(staff);
    let symbol = match time.symbol {
        TimeSymbol::Common => Some("common"),
        TimeSymbol::Cut => Some("cut"),
        _ => None,
    };
    let hidden = (time.symbol == TimeSymbol::Hidden).then_some("no");
    let attributes = [
        ("number", number.as_deref()),
        ("symbol", symbol),
        ("print-object", hidden),
    ];
    xml.element("time", &attributes, |xml| {
        for part in &time.parts {
            let counts: Vec<String> = part.counts.iter().map(u16::to_string).collect();
            xml.text("beats", &[], counts.join("+"));
            let whole = Fraction::WHOLE / part.unit.length();
            xml.text("beat-type", &[], whole.floor().max(1));
        }
    });
}

fn write_clef(xml: &mut Xml, staff: Option<usize>, clef: Clef, hidden: bool) {
    let number = number(staff);
    let attributes = [
        ("number", number.as_deref()),
        ("print-object", hidden.then_some("no")),
    ];
    xml.element("clef", &attributes, |xml| {
        let sign = match clef.sign {
            ClefSign::G => "G",
            ClefSign::F => "F",
            ClefSign::C => "C",
            ClefSign::Percussion => "percussion",
            ClefSign::Tab => "TAB",
        };
        xml.text("sign", &[], sign);
        xml.text("line", &[], clef.line);
        if clef.octave != 0 {
            xml.text("clef-octave-change", &[], clef.octave);
        }
    });
}

/// `by` goes from the sounding to the written pitch, and MusicXML the other way.
fn write_transpose(xml: &mut Xml, staff: Option<usize>, by: Interval) {
    let number = number(staff);
    let back = by.inverted();
    let octaves = back.steps / 7;
    xml.element("transpose", &[("number", number.as_deref())], |xml| {
        xml.text("diatonic", &[], back.steps - octaves * 7);
        xml.text("chromatic", &[], back.semitones - octaves * 12);
        if octaves != 0 {
            xml.text("octave-change", &[], octaves);
        }
    });
}

/// The measures where an ending ends: its numbers, and whether it is closed.
fn endings(measures: &[Measure]) -> BTreeMap<usize, (&Measure, bool)> {
    let mut result = BTreeMap::new();
    for (index, measure) in measures.iter().enumerate() {
        if let Some(ending) = &measure.ending {
            let last = index + usize::from(ending.measures.max(1)) - 1;
            result.insert(last.min(measures.len() - 1), (measure, ending.closed));
        }
    }
    result
}

fn passes(measure: &Measure) -> String {
    let passes = measure.ending.iter().flat_map(|ending| &ending.passes);
    let passes: Vec<String> = passes
        .filter(|&&pass| pass > 0)
        .map(u8::to_string)
        .collect();
    passes.join(",")
}

fn left_barline(xml: &mut Xml, measure: &Measure) {
    if !measure.repeat_start && measure.ending.is_none() {
        return;
    }
    xml.element("barline", &[("location", Some("left"))], |xml| {
        if measure.repeat_start {
            xml.text("bar-style", &[], "heavy-light");
        }
        if let Some(ending) = &measure.ending {
            let numbers = passes(measure);
            let usual = || {
                let passes = ending.passes.iter().map(|pass| format!("{pass}."));
                passes.collect::<Vec<_>>().join(", ")
            };
            let text = ending
                .text
                .as_ref()
                .map_or_else(usual, |text| text.to_plain());
            let attributes = [("number", Some(numbers.as_str())), ("type", Some("start"))];
            xml.text("ending", &attributes, text);
        }
        if measure.repeat_start {
            xml.empty("repeat", &[("direction", Some("forward"))]);
        }
    });
}

fn right_barline(xml: &mut Xml, measure: &Measure, ending: Option<(&Measure, bool)>) {
    let style = match measure.barline {
        _ if measure.repeat_end.is_some() => Some("light-heavy"),
        Barline::Normal => None,
        Barline::Double => Some("light-light"),
        Barline::Final => Some("light-heavy"),
        Barline::Heavy => Some("heavy"),
        Barline::Dashed => Some("dashed"),
        Barline::Dotted => Some("dotted"),
        Barline::Tick => Some("tick"),
        Barline::Short => Some("short"),
        Barline::Hidden => Some("none"),
    };
    if style.is_none() && ending.is_none() {
        return;
    }
    xml.element("barline", &[("location", Some("right"))], |xml| {
        if let Some(style) = style {
            xml.text("bar-style", &[], style);
        }
        if let Some((start, closed)) = ending {
            let kind = if closed { "stop" } else { "discontinue" };
            let numbers = passes(start);
            let attributes = [("number", Some(numbers.as_str())), ("type", Some(kind))];
            xml.empty("ending", &attributes);
        }
        if let Some(times) = measure.repeat_end {
            let times = (times > 2).then(|| times.to_string());
            let attributes = [("direction", Some("backward")), ("times", times.as_deref())];
            xml.empty("repeat", &attributes);
        }
    });
}

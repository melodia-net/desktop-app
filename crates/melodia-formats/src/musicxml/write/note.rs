//! Writes notes and rests, with everything attached to them.

use melodia_model::{
    AccidentalDisplay, ArpeggioDirection, Articulation, ArticulationKind as Kind, Duration, Entry,
    FermataLength, Fraction, LyricConnection, LyricLine, Note, NoteHead, Pitch, Placement, Sound,
    StemDirection, Step, TimedEntry, Tremolo, Tuplet, TupletBracket, TupletNumber,
};

use super::beams::Beams;
use super::part::{Context, Part, Voice};
use super::xml::Xml;
use super::{LeftOut, MAX_NUMBER, drum_id, side, sound_id, value_name};

/// What tuplets do at one entry.
#[derive(Default)]
pub(super) struct TupletsHere<'a> {
    /// Notes played, in the time of how many, when it is in a tuplet at all.
    ratio: Option<(i64, i64)>,
    /// The value that is counted, when it is not the entry's own.
    unit: Option<Duration>,
    starts: Vec<(usize, &'a Tuplet)>,
    stops: Vec<usize>,
}

struct OpenTuplet<'a> {
    left: Fraction,
    tuplet: &'a Tuplet,
    /// Without one, the notes say enough: a tremolo between two notes.
    number: Option<usize>,
}

/// Follows the tuplets of a voice from entry to entry.
pub(super) fn tuplets<'a>(entries: &[TimedEntry<'a>]) -> Vec<TupletsHere<'a>> {
    let mut open: Vec<OpenTuplet<'_>> = Vec::new();
    let mut result: Vec<TupletsHere<'_>> = Vec::with_capacity(entries.len());
    let mut last = None;
    for (index, timed) in entries.iter().enumerate() {
        let entry = timed.entry;
        let mut here = TupletsHere::default();
        if entry.grace.is_none() {
            for tuplet in entry.tuplets.iter().filter(|tuplet| tuplet.count > 0) {
                let is_tremolo = matches!(entry.tremolo, Some(Tremolo::WithNext(_)))
                    && tuplet.number == TupletNumber::Hidden;
                let depth = open.len() + 1;
                let number = (!is_tremolo && depth <= MAX_NUMBER).then_some(depth);
                here.starts.extend(number.map(|number| (number, tuplet)));
                open.push(OpenTuplet {
                    left: tuplet.written_length(),
                    tuplet,
                    number,
                });
            }
            here.ratio = ratio(&open);
            if let [only] = open.as_slice() {
                let unit = only.tuplet.unit;
                here.unit = Some(unit).filter(|&unit| {
                    unit == only.tuplet.normal_unit && unit.value != entry.duration.value
                });
            }
            let mut length = entry.duration.length();
            for tuplet in open.iter_mut().rev() {
                tuplet.left -= length;
                length = length * tuplet.tuplet.ratio();
            }
            let ended = open.iter().filter(|tuplet| tuplet.left <= Fraction::ZERO);
            here.stops
                .extend(ended.rev().filter_map(|tuplet| tuplet.number));
            open.retain(|tuplet| tuplet.left > Fraction::ZERO);
            last = Some(index);
        }
        result.push(here);
    }
    // A tuplet that is not full ends with the voice.
    if let Some(last) = last {
        let left = open.iter().rev().filter_map(|tuplet| tuplet.number);
        result[last].stops.extend(left);
    }
    result
}

fn ratio(open: &[OpenTuplet<'_>]) -> Option<(i64, i64)> {
    let mut result = (1_i64, 1_i64);
    for tuplet in open.iter().map(|open| open.tuplet) {
        let (actual, normal) = if tuplet.unit == tuplet.normal_unit {
            (i64::from(tuplet.count), i64::from(tuplet.normal_count))
        } else {
            let ratio = tuplet.ratio();
            (ratio.denominator(), ratio.numerator())
        };
        result = (
            result.0.saturating_mul(actual),
            result.1.saturating_mul(normal),
        );
    }
    (!open.is_empty()).then_some(result)
}

impl Part<'_, '_> {
    /// Writes a note, chord or rest.
    pub(super) fn entry(
        &mut self,
        xml: &mut Xml,
        context: &mut Context,
        voice: &Voice<'_>,
        order: usize,
        beams: &Beams,
        tuplets: TupletsHere<'_>,
    ) {
        let timed = &voice.entries[order];
        let entry = timed.entry;
        let ticks = self.ticks(timed.at + timed.length) - self.ticks(timed.at);
        let takes_time = entry.grace.is_none() && ticks > 0;
        if entry.grace.is_none() && ticks <= 0 && (entry.hidden || entry.is_rest()) {
            self.writer.leave_out(LeftOut::Note);
            return;
        }
        let before = order
            .checked_sub(1)
            .map(|before| voice.entries[before].entry);
        let tremolo_before = match before.and_then(|before| before.tremolo) {
            Some(Tremolo::WithNext(strokes)) => Some(strokes),
            _ => None,
        };
        let one = OneEntry {
            timed,
            staff: voice.staff,
            voice: voice.number,
            ticks: takes_time.then_some(ticks),
            beams,
            tuplets: &tuplets,
            tremolo_before,
        };
        if entry.is_rest() {
            self.note(xml, context, &one, None);
        }
        for index in 0..entry.notes.len() {
            self.note(xml, context, &one, Some(index));
        }
    }

    fn note(&mut self, xml: &mut Xml, context: &Context, one: &OneEntry<'_>, index: Option<usize>) {
        let entry = one.timed.entry;
        let note = index.map(|index| &entry.notes[index]);
        let is_first = index.is_none_or(|index| index == 0);
        let hidden = entry.hidden.then_some("no");
        let is_percussion = self.instrument.sound == Sound::Percussion;
        xml.element("note", &[("print-object", hidden)], |xml| {
            if one.ticks.is_none() {
                let slash = entry.grace.is_some_and(|grace| grace.slashed);
                xml.empty("grace", &[("slash", slash.then_some("yes"))]);
            }
            if entry.silent {
                xml.empty("cue", &[]);
            }
            if !is_first {
                xml.empty("chord", &[]);
            }
            match note {
                Some(note) => {
                    let by = context.transpositions[one.staff];
                    let written = note.pitch.transposed(by);
                    if is_percussion {
                        // Says only where it is drawn.
                        write_place(xml, "unpitched", written.diatonic());
                    } else {
                        write_pitch(xml, written);
                    }
                }
                None => self.rest(xml, context, one),
            }
            if let Some(ticks) = one.ticks {
                xml.text("duration", &[], ticks);
            }
            let ties = note
                .map(|note| self.ties(context, one, note))
                .unwrap_or_default();
            // A cue has no sound to hold.
            if ties.sounds_from && !entry.silent {
                xml.empty("tie", &[("type", Some("stop"))]);
            }
            if ties.sounds_on && !entry.silent {
                xml.empty("tie", &[("type", Some("start"))]);
            }
            if let Some(note) = note.filter(|_| is_percussion) {
                let own = || sound_id(&self.id);
                let id = note.drum.map_or_else(own, |key| drum_id(&self.id, key));
                xml.empty("instrument", &[("id", Some(&id))]);
            }
            xml.text("voice", &[], one.voice);
            if let Some(name) = value_name(entry.duration.value) {
                let small = match entry.size {
                    _ if entry.grace.is_some() => None,
                    ..85 => Some("cue"),
                    _ => entry.silent.then_some("full"),
                };
                xml.text("type", &[("size", small)], name);
                for _ in 0..entry.duration.dots {
                    xml.empty("dot", &[]);
                }
            }
            if let Some(note) = note
                && let Some(name) = context.accidentals.printed(note.id)
            {
                let brackets = note.accidental == AccidentalDisplay::Parenthesised;
                let extra = note.accidental == AccidentalDisplay::Shown;
                let attributes = [
                    ("cautionary", extra.then_some("yes")),
                    ("parentheses", brackets.then_some("yes")),
                ];
                xml.text("accidental", &attributes, name);
            }
            if one.ticks.is_some() {
                time_modification(xml, one.tuplets);
            }
            match entry.stem {
                StemDirection::Up => xml.text("stem", &[], "up"),
                StemDirection::Down => xml.text("stem", &[], "down"),
                StemDirection::Hidden => xml.text("stem", &[], "none"),
                StemDirection::Auto => {}
            }
            if let Some(note) = note {
                note_head(xml, note.head);
            }
            let drawn_on =
                note.map_or(one.staff, |note| self.drawn_on(one.staff, note.cross_staff));
            self.staff_number(xml, drawn_on);
            if is_first {
                for (level, state) in one.beams.iter().enumerate().take(8) {
                    let level = (level + 1).to_string();
                    xml.text("beam", &[("number", Some(&level))], state);
                }
            }
            self.notations(xml, one, index, ties);
            if is_first {
                self.lyrics(xml, one);
            }
        });
    }

    fn rest(&self, xml: &mut Xml, context: &Context, one: &OneEntry<'_>) {
        let Some(position) = one.timed.entry.rest_position else {
            xml.empty("rest", &[]);
            return;
        };
        let staff = self.instrument.staves[one.staff];
        let clef = self
            .writer
            .piece
            .clef_at(staff, context.index, one.timed.at);
        let diatonic = clef.bottom_line() + 4 + i32::from(position);
        write_place(xml, "rest", diatonic);
    }

    fn ties(&self, context: &Context, one: &OneEntry<'_>, note: &Note) -> Ties {
        let now = self.starts[context.index] + one.timed.at;
        let place = (one.staff, now, note.pitch.midi_quarter_tones());
        let from = one.ticks.is_some() && self.tie_ends.contains(&place);
        Ties {
            sounds_from: from,
            sounds_on: note.tie.is_some_and(|tie| !tie.let_ring),
            drawn_from: from || note.tie_from_nowhere,
        }
    }

    fn notations(&mut self, xml: &mut Xml, one: &OneEntry<'_>, index: Option<usize>, ties: Ties) {
        let entry = one.timed.entry;
        let note = index.map(|index| &entry.notes[index]);
        let is_first = index.is_none_or(|index| index == 0);
        let is_last = index.is_none_or(|index| index + 1 == entry.notes.len());
        let mut inside = Xml::default();
        if ties.drawn_from {
            inside.empty("tied", &[("type", Some("stop"))]);
        }
        if let Some(tie) = note.and_then(|note| note.tie) {
            let kind = if tie.let_ring { "let-ring" } else { "start" };
            let orientation = match tie.placement {
                Placement::Auto => None,
                Placement::Above => Some("over"),
                Placement::Below => Some("under"),
            };
            inside.empty(
                "tied",
                &[("type", Some(kind)), ("orientation", orientation)],
            );
        }
        let mut ornaments = Xml::default();
        if is_first {
            for (number, tuplet) in &one.tuplets.starts {
                start_tuplet(&mut inside, *number, tuplet);
            }
            for number in &one.tuplets.stops {
                let number = number.to_string();
                inside.empty(
                    "tuplet",
                    &[("type", Some("stop")), ("number", Some(&number))],
                );
            }
            for end in self.line_ends.remove(&entry.id).unwrap_or_default() {
                end.write(&mut inside, &mut ornaments);
            }
            let tremolo = match entry.tremolo {
                Some(Tremolo::Repeated(strokes)) => Some(("single", strokes)),
                Some(Tremolo::WithNext(strokes)) => Some(("start", strokes)),
                None => one.tremolo_before.map(|strokes| ("stop", strokes)),
            };
            if let Some((kind, strokes)) = tremolo {
                ornaments.text("tremolo", &[("type", Some(kind))], strokes.min(8));
            }
        }
        self.articulations(&mut inside, ornaments, entry, is_first, is_last);
        let inside = inside.finish();
        if !inside.is_empty() {
            xml.element("notations", &[], |xml| xml.append(&Xml::new(&inside)));
        }
    }

    fn articulations(
        &mut self,
        inside: &mut Xml,
        mut ornaments: Xml,
        entry: &Entry,
        is_first: bool,
        is_last: bool,
    ) {
        let (mut marks, mut technical) = (Xml::default(), Xml::default());
        for Articulation {
            id,
            kind,
            placement,
            ..
        } in &entry.articulations
        {
            // These two are around the whole chord. The rest is on its first note.
            match kind {
                Kind::Arpeggio(direction) => {
                    let direction = match direction {
                        ArpeggioDirection::Unmarked => None,
                        ArpeggioDirection::Up => Some("up"),
                        ArpeggioDirection::Down => Some("down"),
                    };
                    let number = self.rolls.get(id).map(ToString::to_string);
                    let number = ("number", number.as_deref());
                    inside.empty("arpeggiate", &[number, ("direction", direction)]);
                }
                Kind::NonArpeggio if is_first || is_last => {
                    let end = if is_first { "bottom" } else { "top" };
                    inside.empty("non-arpeggiate", &[("type", Some(end))]);
                }
                _ => {}
            }
            if !is_first {
                continue;
            }
            let at = [("placement", side(*placement))];
            match kind {
                Kind::Staccato => marks.empty("staccato", &at),
                Kind::Staccatissimo => marks.empty("staccatissimo", &at),
                Kind::Tenuto => marks.empty("tenuto", &at),
                Kind::Accent => marks.empty("accent", &at),
                Kind::Marcato => marks.empty("strong-accent", &at),
                Kind::Portato => marks.empty("detached-legato", &at),
                Kind::BreathMark => marks.empty("breath-mark", &at),
                Kind::Caesura => marks.empty("caesura", &at),
                Kind::Trill => ornaments.empty("trill-mark", &at),
                Kind::ShortTrill => ornaments.empty("inverted-mordent", &at),
                Kind::Mordent => ornaments.empty("mordent", &at),
                Kind::Turn => ornaments.empty("turn", &at),
                Kind::InvertedTurn => ornaments.empty("inverted-turn", &at),
                Kind::UpBow => technical.empty("up-bow", &at),
                Kind::DownBow => technical.empty("down-bow", &at),
                Kind::Harmonic => technical.empty("harmonic", &at),
                Kind::Plus => technical.empty("stopped", &at),
                Kind::Fingering(finger) => technical.text("fingering", &at, finger),
                Kind::Fermata(length) => {
                    let below = *placement == Placement::Below;
                    let shape = match length {
                        FermataLength::Short => "angled",
                        FermataLength::Normal => "normal",
                        FermataLength::Long => "square",
                    };
                    let kind = if below { "inverted" } else { "upright" };
                    inside.text("fermata", &[("type", Some(kind))], shape);
                }
                Kind::Arpeggio(_) | Kind::NonArpeggio => {}
                Kind::Symbol(_) => self.writer.leave_out(LeftOut::Symbol),
            }
        }
        for (name, content) in [
            ("ornaments", ornaments),
            ("technical", technical),
            ("articulations", marks),
        ] {
            let content = content.finish();
            if !content.is_empty() {
                inside.element(name, &[], |xml| xml.append(&Xml::new(&content)));
            }
        }
    }

    fn lyrics(&mut self, xml: &mut Xml, one: &OneEntry<'_>) {
        for syllable in &one.timed.entry.lyrics {
            let said = self.writer.plain(&syllable.text);
            let goes_on = syllable.connection == LyricConnection::Hyphen;
            let place = (one.staff, one.voice, syllable.line);
            let before = self.open_words.insert(place, goes_on);
            let (is_first, went_on) = (before.is_none(), before.unwrap_or(false));
            if said.is_empty() {
                continue;
            }
            let (LyricLine::Verse(digits) | LyricLine::Chorus(digits) | LyricLine::Section(digits)) =
                syllable.line;
            let styles = &self.writer.document.styles.lyrics;
            let said = if syllable.numbered || (styles.numbers(syllable.line) && is_first) {
                format!("{digits}.\u{A0}{said}")
            } else {
                said
            };
            let number = match syllable.line {
                LyricLine::Verse(number) => number.to_string(),
                LyricLine::Chorus(number) => format!("chorus{number}"),
                LyricLine::Section(number) => format!("section{number}"),
            };
            xml.element("lyric", &[("number", Some(&number))], |xml| {
                let syllabic = match (went_on, goes_on) {
                    (false, false) => "single",
                    (false, true) => "begin",
                    (true, true) => "middle",
                    (true, false) => "end",
                };
                xml.text("syllabic", &[], syllabic);
                for (order, part) in said.split(ELISION).enumerate() {
                    if order > 0 {
                        xml.text("elision", &[], ELISION);
                    }
                    xml.text("text", &[], part);
                }
                if syllable.connection == LyricConnection::Extender {
                    xml.empty("extend", &[]);
                }
            });
        }
    }
}

/// The curve that joins two syllables on one note.
const ELISION: char = '\u{203F}';

/// An entry that is being written, note by note.
struct OneEntry<'e> {
    timed: &'e TimedEntry<'e>,
    staff: usize,
    voice: usize,
    /// None for a grace note.
    ticks: Option<i64>,
    beams: &'e Beams,
    tuplets: &'e TupletsHere<'e>,
    /// The strokes of a tremolo that the entry before began.
    tremolo_before: Option<u8>,
}

#[derive(Clone, Copy, Default)]
struct Ties {
    sounds_from: bool,
    sounds_on: bool,
    drawn_from: bool,
}

fn time_modification(xml: &mut Xml, tuplets: &TupletsHere<'_>) {
    let Some((actual, normal)) = tuplets.ratio else {
        return;
    };
    xml.element("time-modification", &[], |xml| {
        xml.text("actual-notes", &[], actual);
        xml.text("normal-notes", &[], normal);
        if let Some(unit) = tuplets.unit
            && let Some(name) = value_name(unit.value)
        {
            xml.text("normal-type", &[], name);
            for _ in 0..unit.dots {
                xml.empty("normal-dot", &[]);
            }
        }
    });
}

fn start_tuplet(xml: &mut Xml, number: usize, tuplet: &Tuplet) {
    let number = number.to_string();
    let shown = match tuplet.number {
        TupletNumber::Hidden => "none",
        TupletNumber::Count => "actual",
        TupletNumber::Ratio => "both",
    };
    let bracket = match tuplet.bracket {
        TupletBracket::Auto => None,
        TupletBracket::Shown => Some("yes"),
        TupletBracket::Hidden => Some("no"),
    };
    let attributes = [
        ("type", Some("start")),
        ("number", Some(number.as_str())),
        ("bracket", bracket),
        ("placement", side(tuplet.placement)),
        ("show-number", Some(shown)),
    ];
    let names = (
        value_name(tuplet.unit.value),
        value_name(tuplet.normal_unit.value),
    );
    let (Some(unit), Some(normal_unit)) = names else {
        xml.empty("tuplet", &attributes);
        return;
    };
    xml.element("tuplet", &attributes, |xml| {
        for (element, count, name, dots) in [
            ("tuplet-actual", tuplet.count, unit, tuplet.unit.dots),
            (
                "tuplet-normal",
                tuplet.normal_count,
                normal_unit,
                tuplet.normal_unit.dots,
            ),
        ] {
            xml.element(element, &[], |xml| {
                xml.text("tuplet-number", &[], count);
                xml.text("tuplet-type", &[], name);
                for _ in 0..dots {
                    xml.empty("tuplet-dot", &[]);
                }
            });
        }
    });
}

fn note_head(xml: &mut Xml, head: NoteHead) {
    let name = match head {
        NoteHead::Normal => return,
        NoteHead::Cross => "x",
        NoteHead::Diamond => "diamond",
        NoteHead::Triangle => "triangle",
        NoteHead::Slash => "slash",
        NoteHead::Hidden => "none",
    };
    xml.text("notehead", &[], name);
}

/// Something without a pitch at a place on the staff.
fn write_place(xml: &mut Xml, name: &str, diatonic: i32) {
    xml.element(name, &[], |xml| {
        let step = usize::try_from(diatonic.rem_euclid(7)).unwrap_or(0);
        xml.text("display-step", &[], step_name(Step::ALL[step]));
        xml.text("display-octave", &[], diatonic.div_euclid(7).clamp(0, 9));
    });
}

fn write_pitch(xml: &mut Xml, pitch: Pitch) {
    xml.element("pitch", &[], |xml| {
        xml.text("step", &[], step_name(pitch.step));
        let alteration = pitch.alteration.in_quarter_tones();
        if alteration != 0 {
            xml.text("alter", &[], alter(alteration));
        }
        xml.text("octave", &[], pitch.octave.clamp(0, 9));
    });
}

/// Quarter tones as semitones, which may be halves.
pub(super) fn alter(quarter_tones: i8) -> String {
    super::decimal(i64::from(quarter_tones) * 5, 1)
}

pub(super) const fn step_name(step: Step) -> &'static str {
    match step {
        Step::C => "C",
        Step::D => "D",
        Step::E => "E",
        Step::F => "F",
        Step::G => "G",
        Step::A => "A",
        Step::B => "B",
    }
}

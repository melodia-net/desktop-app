//! Writes dynamics, tempo, texts, chord symbols and lines.

use std::collections::BTreeMap;

use melodia_model::{
    Anchor, ChordNote, ChordSymbol, Clef, Dynamic, EntryId, Expression, ExpressionKind, Fraction,
    Interval, Line, LineKind, LineStyle, MarkId, Metronome, Navigation, NavigationKind, PedalStyle,
    Pitch, Placement, Scope, Tempo, Text, TextContent, TextLook, TextStyles, Until,
};

use super::super::symbols::symbol_name;
use super::note::{alter, step_name};
use super::part::{Part, Place};
use super::xml::Xml;
use super::{LeftOut, MAX_NUMBER, Writer, decimal, side, value_name};

/// Something at a moment of a measure that is not a note.
pub(super) struct Item {
    pub(super) staff: usize,
    pub(super) at: Fraction,
    /// Lines end before others start.
    pub(super) phase: u8,
    kind: ItemKind,
}

enum ItemKind {
    Clef(Clef, bool),
    /// A direction: its types, side and playback.
    Direction {
        types: Vec<Xml>,
        placement: Placement,
        sound: Vec<(&'static str, String)>,
    },
    /// Playback without a mark.
    Sound(Vec<(&'static str, String)>),
    /// A chord symbol, up to its place.
    Chord(Xml),
}

impl Item {
    pub(super) const fn clef(staff: usize, at: Fraction, clef: Clef, hidden: bool) -> Self {
        Self {
            staff,
            at,
            phase: 0,
            kind: ItemKind::Clef(clef, hidden),
        }
    }

    pub(super) const fn new_clef(&self) -> Option<(Clef, bool)> {
        match self.kind {
            ItemKind::Clef(clef, hidden) => Some((clef, hidden)),
            _ => None,
        }
    }

    pub(super) const fn is_sound(&self) -> bool {
        matches!(self.kind, ItemKind::Sound(_))
    }

    pub(super) fn write(&self, xml: &mut Xml, offset: i64, staff: impl FnOnce(&mut Xml)) {
        let write_offset = |xml: &mut Xml| {
            if offset != 0 {
                xml.text("offset", &[], offset);
            }
        };
        let write_sound = |xml: &mut Xml, sound: &[(&'static str, String)]| {
            let attributes: Vec<_> = sound
                .iter()
                .map(|(name, value)| (*name, Some(value.as_str())))
                .collect();
            xml.empty("sound", &attributes);
        };
        match &self.kind {
            ItemKind::Clef(..) => {}
            ItemKind::Direction {
                types,
                placement,
                sound,
            } => {
                xml.element("direction", &[("placement", side(*placement))], |xml| {
                    for one in types {
                        xml.element("direction-type", &[], |xml| xml.append(one));
                    }
                    write_offset(xml);
                    staff(xml);
                    if !sound.is_empty() {
                        write_sound(xml, sound);
                    }
                });
            }
            ItemKind::Sound(sound) => write_sound(xml, sound),
            ItemKind::Chord(content) => xml.element("harmony", &[], |xml| {
                xml.append(content);
                write_offset(xml);
                staff(xml);
            }),
        }
    }
}

/// The start or end of a line that holds on to notes.
pub(super) struct LineEnd {
    kind: LineKind,
    number: usize,
    is_start: bool,
    placement: Placement,
}

impl LineEnd {
    pub(super) fn write(&self, notations: &mut Xml, ornaments: &mut Xml) {
        let number = self.number.to_string();
        let kind = if self.is_start { "start" } else { "stop" };
        let (LineKind::Slur(style) | LineKind::Glissando(style)) = self.kind else {
            if self.is_start {
                ornaments.empty("trill-mark", &[]);
            }
            let attributes = [("type", Some(kind)), ("number", Some(number.as_str()))];
            ornaments.empty("wavy-line", &attributes);
            return;
        };
        let line_type = self.is_start.then(|| line_type(style));
        let attributes = [
            ("type", Some(kind)),
            ("number", Some(number.as_str())),
            ("line-type", line_type),
            ("placement", side(self.placement).filter(|_| self.is_start)),
        ];
        if matches!(self.kind, LineKind::Slur(_)) {
            notations.empty("slur", &attributes);
        } else {
            let name = if style == LineStyle::Wavy {
                "glissando"
            } else {
                "slide"
            };
            notations.empty(name, &attributes[..3]);
        }
    }
}

const fn line_type(style: LineStyle) -> &'static str {
    match style {
        LineStyle::Solid | LineStyle::Hidden => "solid",
        LineStyle::Dashed => "dashed",
        LineStyle::Dotted => "dotted",
        LineStyle::Wavy => "wavy",
    }
}

/// A moment in the order of the file, for lines that hold on to a time.
type Moment = (usize, usize, Fraction, u8);

impl Part<'_, '_> {
    /// Everything that is not a note, by measure. Also finds which lines start
    /// and end at which entries.
    pub(super) fn items(&mut self) -> BTreeMap<usize, Vec<Item>> {
        let mut items: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
        let piece = self.writer.piece;
        let mut letters = 0;
        for (index, measure) in piece.measures.iter().enumerate() {
            let here = items.entry(index).or_default();
            let is_first = self.is_first;
            for navigation in measure.navigation.iter().filter(|_| is_first) {
                here.push(self.navigation(navigation, piece.measure_length(index)));
            }
            for expression in &measure.expressions {
                if matches!(expression.kind, ExpressionKind::RehearsalMark(None)) {
                    letters += 1;
                }
                if let Some(staff) = self.scope(expression.scope) {
                    here.extend(self.expression(expression, staff, letters));
                }
            }
            for text in &measure.texts {
                if self.is_hidden(text.id) {
                    if self.scope(text.scope).is_some() {
                        self.writer.leave_out(LeftOut::HiddenMark);
                    }
                    continue;
                }
                if !text.strokes.is_empty() && self.scope(text.scope).is_some() {
                    self.writer.leave_out(LeftOut::Drawing);
                }
                let look = &self.writer.document.styles.texts.technique;
                if let Some(staff) = self.scope(text.scope)
                    && let Some(words) =
                        pedal(&text.text).or_else(|| words(self.writer, &text.text, look))
                {
                    let direction = direction(vec![words], text.placement, Vec::new());
                    here.push(at(staff, text.at, direction));
                }
            }
            for chord in &measure.chords {
                if let Some(staff) = self.scope(Scope::Staff(chord.staff)) {
                    let styles = &self.writer.document.styles;
                    let by = piece.transposition_at(styles, chord.staff, index, chord.at);
                    here.push(at(staff, chord.at, ItemKind::Chord(harmony(chord, by))));
                }
            }
        }
        self.lines(&mut items);
        items
    }

    /// Whether the score, which is what the file shows, leaves a mark to the parts.
    fn is_hidden(&self, mark: MarkId) -> bool {
        let score = self.writer.document.layouts.first();
        score.is_some_and(|score| score.hidden_marks.contains(&mark))
    }

    /// The staff of this instrument that something is for. What is for the
    /// whole piece stands in the first instrument.
    fn scope(&self, scope: Scope) -> Option<usize> {
        match scope {
            Scope::Piece => self.is_first.then_some(0),
            Scope::Staff(staff) => {
                let mut staves = self.instrument.staves.iter();
                staves.position(|&own| own == staff)
            }
        }
    }

    fn navigation(&mut self, navigation: &Navigation, end: Fraction) -> Item {
        use NavigationKind as Kind;
        let sign = |name: &str| {
            let mut xml = Xml::default();
            xml.empty(name, &[]);
            Some(xml)
        };
        let until = |start: &str, until: Until| match until {
            Until::End => start.to_owned(),
            Until::Fine => format!("{start} al Fine"),
            Until::Coda => format!("{start} al Coda"),
        };
        let (sign, usual, sound) = match navigation.kind {
            Kind::Segno => (sign("segno"), String::new(), ("segno", "segno")),
            Kind::Coda => (sign("coda"), String::new(), ("coda", "coda")),
            Kind::ToCoda => (None, "To Coda".to_owned(), ("tocoda", "coda")),
            Kind::Fine => (None, "Fine".to_owned(), ("fine", "yes")),
            Kind::DaCapo(to) => (None, until("D.C.", to), ("dacapo", "yes")),
            Kind::DalSegno(to) => (None, until("D.S.", to), ("dalsegno", "segno")),
        };
        let time = if sign.is_some() { Fraction::ZERO } else { end };
        let look = &self.writer.document.styles.texts.navigation;
        let said = navigation.text.as_ref();
        let content = sign
            .or_else(|| words(self.writer, said?, look))
            .or_else(|| words(self.writer, &Text::plain(usual), look))
            .unwrap_or_default();
        let sound = vec![(sound.0, sound.1.to_owned())];
        at(0, time, direction(vec![content], Placement::Above, sound))
    }

    fn expression(&mut self, source: &Expression, staff: usize, letters: usize) -> Option<Item> {
        let is_hidden = source.hidden || self.is_hidden(source.id);
        let styles: &TextStyles = &self.writer.document.styles.texts;
        let mut types = Vec::new();
        let mut sound = Vec::new();
        let writer = &mut *self.writer;
        match &source.kind {
            ExpressionKind::Dynamic {
                dynamic,
                words: said,
            } => {
                let mut xml = Xml::default();
                xml.element("dynamics", &[], |xml| {
                    xml.empty(dynamic_name(*dynamic), &[])
                });
                types.push(xml);
                let said = said.as_ref();
                types.extend(said.and_then(|said| words(writer, said, &styles.expressive)));
            }
            ExpressionKind::Tempo(tempo) => {
                let said = tempo.words.as_ref();
                types.extend(said.and_then(|said| words(writer, said, &styles.tempo)));
                if let Some(metronome) = tempo.metronome {
                    types.extend(metronome_mark(tempo, metronome));
                    sound.push(("tempo", quarters_per_minute(metronome)));
                }
            }
            ExpressionKind::Expressive(text) | ExpressionKind::Technique(text)
                if let Some(pedal) = pedal(text) =>
            {
                types.push(pedal);
            }
            ExpressionKind::TempoChange(text) => {
                types.extend(words(writer, text, &styles.tempo));
            }
            ExpressionKind::Expressive(text) => {
                types.extend(words(writer, text, &styles.expressive));
            }
            ExpressionKind::Technique(text) => {
                types.extend(words(writer, text, &styles.technique));
            }
            ExpressionKind::RehearsalMark(text) => {
                let said = match text {
                    Some(text) => writer.plain(text),
                    None => letter(letters),
                };
                if !said.trim().is_empty() {
                    let mut xml = Xml::default();
                    xml.text("rehearsal", &[], said.trim());
                    types.push(xml);
                }
            }
        }
        if is_hidden || types.is_empty() {
            // Only a tempo can do something without being seen.
            if sound.is_empty() {
                writer.leave_out(LeftOut::HiddenMark);
                return None;
            }
            return Some(at(staff, source.at, ItemKind::Sound(sound)));
        }
        let direction = direction(types, source.placement, sound);
        Some(at(staff, source.at, direction))
    }

    fn lines(&mut self, items: &mut BTreeMap<usize, Vec<Item>>) {
        let piece = self.writer.piece;
        let mut on_notes: BTreeMap<&str, Vec<(&Line, EntryId, EntryId)>> = BTreeMap::new();
        let mut in_time: BTreeMap<&str, Vec<(&Line, Moment, Moment)>> = BTreeMap::new();
        for line in &piece.lines {
            if !self.is_here(line.start) {
                continue;
            }
            let name = match line.kind {
                LineKind::Slur(_) => "slur",
                LineKind::Glissando(LineStyle::Wavy) => "glissando",
                LineKind::Glissando(_) => "slide",
                LineKind::Trill => "trill",
                LineKind::Crescendo | LineKind::Diminuendo => "wedge",
                LineKind::Octave(_) => "octave",
                LineKind::Pedal(_) => "pedal",
                LineKind::Text { .. } => "text",
            };
            if matches!(name, "slur" | "glissando" | "slide" | "trill") {
                let ends = self.entry_at(line.start).zip(self.entry_at(line.end));
                match ends.filter(|(start, end)| start != end) {
                    Some((start, end)) => {
                        let lines = on_notes.entry(name).or_default();
                        lines.push((line, start, end));
                    }
                    None => self.writer.leave_out(LeftOut::Line),
                }
                continue;
            }
            let ends = self.moment(line.start, 1).zip(self.moment(line.end, 0));
            let time = |moment: &Moment| self.starts[moment.0] + moment.2;
            match ends.filter(|(start, end)| time(start) < time(end)) {
                Some((start, end)) => {
                    in_time.entry(name).or_default().push((line, start, end));
                }
                None => self.writer.leave_out(LeftOut::Line),
            }
        }

        for lines in on_notes.into_values() {
            let order = |entry: &EntryId| self.places[entry].order;
            let spans: Vec<_> = lines
                .iter()
                .map(|(_, start, end)| (order(start), order(end)))
                .collect();
            for ((line, start, end), number) in lines.into_iter().zip(numbers(&spans)) {
                let Some(number) = number else {
                    self.writer.leave_out(LeftOut::Line);
                    continue;
                };
                for (entry, is_start) in [(start, true), (end, false)] {
                    self.line_ends.entry(entry).or_default().push(LineEnd {
                        kind: line.kind.clone(),
                        number,
                        is_start,
                        placement: line.placement,
                    });
                }
            }
        }
        for lines in in_time.into_values() {
            let spans: Vec<_> = lines.iter().map(|&(_, start, end)| (start, end)).collect();
            for ((line, start, end), number) in lines.into_iter().zip(numbers(&spans)) {
                let Some(number) = number else {
                    self.writer.leave_out(LeftOut::Line);
                    continue;
                };
                for (moment, is_start) in [(start, true), (end, false)] {
                    let types = self.line_type(line, number, is_start);
                    if types.is_empty() {
                        continue;
                    }
                    let (measure, staff, time, phase) = moment;
                    let kind = direction(types, line.placement, Vec::new());
                    let mut item = at(staff, time, kind);
                    item.phase = phase;
                    items.entry(measure).or_default().push(item);
                }
            }
        }
        // Where notes hold several ends, lines stop before others start.
        for ends in self.line_ends.values_mut() {
            ends.sort_by_key(|end| end.is_start);
        }
    }

    fn line_type(&mut self, line: &Line, number: usize, is_start: bool) -> Vec<Xml> {
        let number = number.to_string();
        let number = ("number", Some(number.as_str()));
        let start_or_stop = ("type", Some(if is_start { "start" } else { "stop" }));
        let mut xml = Xml::default();
        match &line.kind {
            LineKind::Crescendo | LineKind::Diminuendo => {
                let kind = match line.kind {
                    _ if !is_start => "stop",
                    LineKind::Crescendo => "crescendo",
                    _ => "diminuendo",
                };
                xml.empty("wedge", &[("type", Some(kind)), number]);
            }
            LineKind::Octave(octaves) => {
                // It says where the notes are printed, not where they sound.
                let kind = match octaves {
                    _ if !is_start => "stop",
                    1.. => "down",
                    _ => "up",
                };
                let size = (i32::from(octaves.unsigned_abs().clamp(1, 3)) * 7 + 1).to_string();
                let attributes = [("type", Some(kind)), number, ("size", Some(size.as_str()))];
                xml.empty("octave-shift", &attributes);
            }
            LineKind::Pedal(style) => {
                let (line, sign) = match style {
                    PedalStyle::Symbols => ("no", "yes"),
                    PedalStyle::Bracket => ("yes", "no"),
                    PedalStyle::SymbolAndBracket => ("yes", "yes"),
                };
                let attributes = [
                    start_or_stop,
                    number,
                    ("line", Some(line)),
                    ("sign", Some(sign)),
                ];
                xml.empty("pedal", &attributes);
            }
            LineKind::Text { text, style, hook } => {
                let mut types = Vec::new();
                if is_start && let Some(text) = text {
                    let look = &self.writer.document.styles.texts.technique;
                    types.extend(words(self.writer, text, look));
                }
                if *style != LineStyle::Hidden {
                    if *style == LineStyle::Dashed && !hook {
                        xml.empty("dashes", &[start_or_stop, number]);
                    } else {
                        let end = if *hook && !is_start { "down" } else { "none" };
                        let attributes = [
                            start_or_stop,
                            number,
                            ("line-end", Some(end)),
                            ("line-type", Some(line_type(*style))),
                        ];
                        xml.empty("bracket", &attributes);
                    }
                    types.push(xml);
                }
                return types;
            }
            LineKind::Slur(_) | LineKind::Glissando(_) | LineKind::Trill => return Vec::new(),
        }
        vec![xml]
    }

    fn is_here(&self, anchor: Anchor) -> bool {
        match anchor {
            Anchor::Entry(entry) => self.places.contains_key(&entry),
            Anchor::Position(position) => self.instrument.staves.contains(&position.staff),
        }
    }

    /// The entry that an end of a line is at.
    fn entry_at(&self, anchor: Anchor) -> Option<EntryId> {
        let position = match anchor {
            Anchor::Entry(entry) => return self.places.contains_key(&entry).then_some(entry),
            Anchor::Position(position) => position,
        };
        let index = *self.measures.get(&position.measure)?;
        let staff = self.scope(Scope::Staff(position.staff))?;
        let voices = self.voices(index);
        let voice = voices.iter().find(|voice| voice.staff == staff)?;
        let mut entries = voice.entries.iter().rev();
        let found = entries.find(|timed| timed.at <= position.at)?;
        Some(found.entry.id)
    }

    /// The time that an end of a line is at. One that ends on a note lasts as
    /// long as the note.
    fn moment(&self, anchor: Anchor, phase: u8) -> Option<Moment> {
        let (measure, staff, at) = match anchor {
            Anchor::Entry(entry) => {
                let place: &Place = self.places.get(&entry)?;
                let end = if phase == 0 {
                    place.length
                } else {
                    Fraction::ZERO
                };
                (place.measure, place.staff, place.at + end)
            }
            Anchor::Position(position) => (
                *self.measures.get(&position.measure)?,
                self.scope(Scope::Staff(position.staff))?,
                position.at,
            ),
        };
        Some((measure, staff, at, phase))
    }
}

/// Numbers for lines, so that none has the number of another that is still
/// going on. None when too many go on at once.
fn numbers<K: Ord + Copy>(spans: &[(K, K)]) -> Vec<Option<usize>> {
    let ordered = |&(start, end): &(K, K)| (start.min(end), start.max(end));
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&index| ordered(&spans[index]));
    let mut busy: Vec<K> = Vec::new();
    let mut result = vec![None; spans.len()];
    for index in order {
        let (start, end) = ordered(&spans[index]);
        if let Some(free) = busy.iter().position(|&until| until < start) {
            busy[free] = end;
            result[index] = Some(free + 1);
        } else if busy.len() < MAX_NUMBER {
            busy.push(end);
            result[index] = Some(busy.len());
        }
    }
    result
}

const fn at(staff: usize, at: Fraction, kind: ItemKind) -> Item {
    Item {
        staff,
        at,
        phase: 1,
        kind,
    }
}

const fn direction(
    types: Vec<Xml>,
    placement: Placement,
    sound: Vec<(&'static str, String)>,
) -> ItemKind {
    ItemKind::Direction {
        types,
        placement,
        sound,
    }
}

/// The words of a text with their style, or nothing when it is blank.
fn words(writer: &mut Writer<'_>, text: &Text, look: &TextLook) -> Option<Xml> {
    let mut xml = Xml::default();
    let mut is_blank = true;
    for run in &text.runs {
        if let TextContent::Music(symbols) = &run.content {
            for symbol in symbols.chars() {
                match symbol_name(symbol) {
                    Some(name) => xml.text("symbol", &[], name),
                    None => writer.leave_out(LeftOut::TextSymbol),
                }
            }
            is_blank &= xml.is_empty();
            continue;
        }
        let said = writer.said(&run.content);
        if said.is_empty() {
            continue;
        }
        is_blank &= said.trim().is_empty();
        // A point is 4 EVPU.
        let size = run
            .style
            .size
            .map(|size| decimal(i64::from(size.units()) * 100 / 256, 2));
        let bold = run.style.bold.unwrap_or(look.bold);
        let italic = run.style.italic.unwrap_or(look.italic);
        let spacing = decimal(i64::from(run.style.tracking), 3);
        let attributes = [
            ("font-family", run.style.family.as_deref()),
            ("font-style", Some(if italic { "italic" } else { "normal" })),
            ("font-size", size.as_deref().filter(|&size| size != "0")),
            ("font-weight", Some(if bold { "bold" } else { "normal" })),
            ("underline", run.style.underline.then_some("1")),
            (
                "letter-spacing",
                (run.style.tracking != 0).then_some(spacing.as_str()),
            ),
        ];
        xml.text("words", &attributes, said);
    }
    (!is_blank).then_some(xml)
}

/// A pedal sign that stands alone. MusicXML has a mark of its own for it, which
/// other programs also play.
fn pedal(text: &Text) -> Option<Xml> {
    const PRESSED: &str = "\u{E650}";
    const RELEASED: &str = "\u{E655}";
    let [run] = text.runs.as_slice() else {
        return None;
    };
    let kind = match &run.content {
        TextContent::Music(symbol) if symbol == PRESSED => "start",
        TextContent::Music(symbol) if symbol == RELEASED => "stop",
        _ => return None,
    };
    let mut xml = Xml::default();
    let attributes = [
        ("type", Some(kind)),
        ("line", Some("no")),
        ("sign", Some("yes")),
    ];
    xml.empty("pedal", &attributes);
    Some(xml)
}

/// A, B, C and so on to Z, then AA, BB and so on.
fn letter(number: usize) -> String {
    let number = number.max(1) - 1;
    let letter = char::from(b'A' + u8::try_from(number % 26).unwrap_or(0));
    std::iter::repeat_n(letter, number / 26 + 1).collect()
}

fn metronome_mark(tempo: &Tempo, metronome: Metronome) -> Option<Xml> {
    let name = value_name(metronome.unit.value).filter(|_| tempo.show_metronome)?;
    let mut xml = Xml::default();
    let brackets = tempo.words.is_some().then_some("yes");
    xml.element("metronome", &[("parentheses", brackets)], |xml| {
        xml.text("beat-unit", &[], name);
        for _ in 0..metronome.unit.dots {
            xml.empty("beat-unit-dot", &[]);
        }
        let speed = i64::from(metronome.millibeats_per_minute);
        xml.text("per-minute", &[], decimal(speed, 3));
    });
    Some(xml)
}

fn quarters_per_minute(metronome: Metronome) -> String {
    let speed = i64::from(metronome.millibeats_per_minute);
    let speed = metronome.unit.length() * 4 * speed;
    decimal((speed + Fraction::new(1, 2)).floor(), 3)
}

const fn dynamic_name(dynamic: Dynamic) -> &'static str {
    match dynamic {
        Dynamic::Niente => "n",
        Dynamic::Pppppp => "pppppp",
        Dynamic::Ppppp => "ppppp",
        Dynamic::Pppp => "pppp",
        Dynamic::Ppp => "ppp",
        Dynamic::Pp => "pp",
        Dynamic::P => "p",
        Dynamic::Mp => "mp",
        Dynamic::Mf => "mf",
        Dynamic::F => "f",
        Dynamic::Ff => "ff",
        Dynamic::Fff => "fff",
        Dynamic::Ffff => "ffff",
        Dynamic::Fffff => "fffff",
        Dynamic::Ffffff => "ffffff",
        Dynamic::Fp => "fp",
        Dynamic::Fz => "fz",
        Dynamic::Sf => "sf",
        Dynamic::Sfz => "sfz",
        Dynamic::Sffz => "sffz",
        Dynamic::Sfp => "sfp",
        Dynamic::Sfpp => "sfpp",
        Dynamic::Rf => "rf",
        Dynamic::Rfz => "rfz",
    }
}

/// A chord symbol, with its notes as they are written for the instrument.
fn harmony(chord: &ChordSymbol, by: Interval) -> Xml {
    let written = |note: ChordNote| Pitch::new(note.step, note.alteration, 4).transposed(by);
    let write = |xml: &mut Xml, name: &str, note: ChordNote| {
        let note = written(note);
        xml.element(name, &[], |xml| {
            xml.text(&format!("{name}-step"), &[], step_name(note.step));
            let alteration = note.alteration.in_quarter_tones();
            if alteration != 0 {
                xml.text(&format!("{name}-alter"), &[], alter(alteration));
            }
        });
    };
    let mut xml = Xml::default();
    if let Some(root) = chord.root {
        write(&mut xml, "root", root);
        let shown = [("text", Some(chord.suffix.as_str()))];
        xml.text("kind", &shown, chord_kind(&chord.suffix));
    } else {
        // MusicXML wants a root even where there is no chord.
        xml.element("root", &[], |xml| {
            xml.text("root-step", &[("text", Some(""))], "C");
        });
        let shown = Some(chord.suffix.as_str()).filter(|suffix| !suffix.is_empty());
        xml.text("kind", &[("text", shown.or(Some("N.C.")))], "none");
    }
    if let Some(bass) = chord.bass {
        write(&mut xml, "bass", bass);
    }
    xml
}

/// The kind of chord that a suffix means, for programs that play it.
fn chord_kind(suffix: &str) -> &'static str {
    match suffix {
        "" => "major",
        "m" | "min" | "-" | "mi" => "minor",
        "+" | "aug" => "augmented",
        "dim" | "\u{B0}" | "o" => "diminished",
        "7" => "dominant",
        "maj7" | "\u{394}" | "\u{394}7" | "M7" | "ma7" => "major-seventh",
        "m7" | "min7" | "-7" | "mi7" => "minor-seventh",
        "dim7" | "\u{B0}7" | "o7" => "diminished-seventh",
        "+7" | "aug7" => "augmented-seventh",
        "m7(b5)" | "m7b5" | "\u{F8}" | "\u{F8}7" => "half-diminished",
        "m(maj7)" => "major-minor",
        "6" => "major-sixth",
        "m6" => "minor-sixth",
        "9" => "dominant-ninth",
        "maj9" => "major-ninth",
        "m9" => "minor-ninth",
        "11" => "dominant-11th",
        "maj11" => "major-11th",
        "m11" => "minor-11th",
        "13" => "dominant-13th",
        "maj13" => "major-13th",
        "m13" => "minor-13th",
        "sus2" => "suspended-second",
        "sus" | "sus4" => "suspended-fourth",
        "5" => "power",
        _ => "other",
    }
}

use melodia_model::{
    AccidentalDisplay, Alteration, ArpeggioDirection, Articulation, ArticulationKind as Kind,
    Duration, Entry, EntryId, FermataLength, Fraction, Grace, LineKind, LineStyle, LyricConnection,
    LyricLine, Note, NoteHead, NoteValue, Pitch, Placement, Step, Syllable, Text, Tie, Tremolo,
    Tuplet, TupletBracket, TupletNumber,
};
use roxmltree::Node;

use super::measure::{Part, Placed};
use super::{Reader, child, child_number, child_text};

/// Size of cue notes in percent.
const CUE_SIZE: u16 = 70;

/// A tuplet that has not ended yet.
pub(super) struct OpenTuplet {
    /// The written time that is left in it.
    left: Fraction,
    /// The written time so far.
    written: Fraction,
    ratio: Fraction,
    /// The entry it started on, and its place among the tuplets there.
    start: (EntryId, usize),
    /// Whether the file marks its end, which then says how long it is.
    marked: bool,
}

/// Ends the marked tuplets that stop at a note, and gives them the unit that
/// their length asks for. A triplet that starts on a sixteenth note may still
/// be one of eighth notes.
pub(super) fn end_tuplets(node: Node<'_, '_>, open: &mut Vec<OpenTuplet>, entries: &mut [Placed]) {
    let is_stop =
        |node: &Node<'_, '_>| node.has_tag_name("tuplet") && node.attribute("type") == Some("stop");
    for _ in node.descendants().filter(is_stop) {
        let Some(last) = open.iter().rposition(|tuplet| tuplet.marked) else {
            return;
        };
        let ended = open.remove(last);
        let (id, place) = ended.start;
        let mut starts = entries.iter_mut().rev();
        let start = starts.find(|placed| placed.entry.id == id);
        let tuplet = start.and_then(|placed| placed.entry.tuplets.get_mut(place));
        if let Some(tuplet) = tuplet
            && ended.left != Fraction::ZERO
            && tuplet.unit == tuplet.normal_unit
            && let Some(unit) =
                Duration::from_length(ended.written / Fraction::from(i64::from(tuplet.count)))
        {
            tuplet.unit = unit;
            tuplet.normal_unit = unit;
        }
    }
}

/// Reads a note or rest that starts a new entry.
pub(super) fn read(
    reader: &mut Reader,
    part: &mut Part<'_>,
    node: Node<'_, '_>,
    (at, length): (Fraction, Fraction),
    tuplets: &mut Vec<OpenTuplet>,
) -> Option<Placed> {
    let grace = child(node, "grace");
    let modification = child(node, "time-modification");
    let duration = written_duration(node, modification, length);
    let Some(duration) = duration else {
        reader.leave_out(node);
        return None;
    };
    let mut entry = Entry::rest(reader.document.ids.next(), duration);
    entry.hidden = node.attribute("print-object") == Some("no");
    let size = child(node, "type").and_then(|kind| kind.attribute("size"));
    let is_small = size == Some("cue") && grace.is_none();
    if is_small || (child(node, "cue").is_some() && size != Some("full")) {
        entry.size = CUE_SIZE;
    }
    entry.silent = child(node, "cue").is_some();
    entry.grace = grace.map(|grace| Grace {
        slashed: grace.attribute("slash") == Some("yes"),
    });
    if grace.is_none() {
        entry.tuplets = started_tuplets(node, modification, &entry, tuplets);
        let mut length = duration.length();
        for open in tuplets.iter_mut().rev() {
            open.left -= length;
            open.written += length;
            length = length * open.ratio;
        }
        tuplets.retain(|open| open.marked || open.left > Fraction::ZERO);
    }
    let rest_on = child(node, "rest").and_then(|rest| {
        Some(Pitch::new(
            child_text(rest, "display-step").and_then(read_step)?,
            Alteration::NATURAL,
            child_number(rest, "display-octave")?,
        ))
    });
    let mut placed = Placed {
        entry,
        at,
        length,
        staff: part.staff(child_number(node, "staff").unwrap_or(1)),
        beams_before: beams_before(node),
        beam_goes_on: node.children().any(|beam| {
            let state = beam.text().map(str::trim);
            beam.has_tag_name("beam") && matches!(state, Some("begin" | "continue"))
        }),
        rest_on,
    };
    add_to_chord(reader, part, node, &mut placed);
    Some(placed)
}

/// Adds a note with everything attached to it.
pub(super) fn add_to_chord(
    reader: &mut Reader,
    part: &mut Part<'_>,
    node: Node<'_, '_>,
    placed: &mut Placed,
) {
    let staff = part.staff(child_number(node, "staff").unwrap_or(1));
    let entry = &mut placed.entry;
    if let Some(pitch) = read_pitch(node) {
        let sounding = pitch.transposed(part.to_sounding);
        let mut note = Note::new(reader.document.ids.next(), sounding);
        note.cross_staff = Some(staff);
        if child(node, "unpitched").is_some() {
            let instrument = child(node, "instrument").and_then(|node| node.attribute("id"));
            note.drum = part.drum(instrument);
        } else if part.is_percussion {
            // Some programs write the key of a drum as a pitch.
            let key = sounding.midi_quarter_tones().div_euclid(2);
            note.drum = u8::try_from(key).ok().filter(|key| *key < 128);
        }
        if let Some(accidental) = child(node, "accidental") {
            let is = |name| accidental.attribute(name) == Some("yes");
            if is("parentheses") || is("bracket") {
                note.accidental = AccidentalDisplay::Parenthesised;
            } else if is("cautionary") || is("editorial") {
                note.accidental = AccidentalDisplay::Shown;
            }
        }
        note.head = match child_text(node, "notehead") {
            Some("x" | "cross" | "circle-x") => NoteHead::Cross,
            Some("diamond") => NoteHead::Diamond,
            Some("triangle" | "inverted triangle") => NoteHead::Triangle,
            Some("slash" | "slashed") => NoteHead::Slash,
            Some("none") => NoteHead::Hidden,
            _ => NoteHead::Normal,
        };
        let sounds_on = node
            .children()
            .any(|tie| tie.has_tag_name("tie") && tie.attribute("type") == Some("start"));
        if sounds_on {
            note.tie = Some(Tie::default());
        }
        let place = entry.notes.partition_point(|other| {
            (other.pitch.diatonic(), other.pitch.midi_quarter_tones())
                <= (sounding.diatonic(), sounding.midi_quarter_tones())
        });
        entry.notes.insert(place, note);
        let note = &mut entry.notes[place];
        for tied in node.descendants().filter(|node| node.has_tag_name("tied")) {
            match tied.attribute("type") {
                Some("start") => {
                    note.tie = Some(Tie {
                        placement: placement(tied),
                        let_ring: false,
                    });
                }
                Some("let-ring") => {
                    note.tie = Some(Tie {
                        placement: placement(tied),
                        let_ring: true,
                    });
                }
                _ => {}
            }
        }
    }
    for lyric in node.children().filter(|node| node.has_tag_name("lyric")) {
        entry.lyrics.extend(read_lyric(lyric));
    }
    for notations in node
        .children()
        .filter(|node| node.has_tag_name("notations"))
    {
        for item in notations.children().filter(Node::is_element) {
            notation(reader, part, item, placed);
        }
    }
}

fn notation(reader: &mut Reader, part: &mut Part<'_>, node: Node<'_, '_>, placed: &mut Placed) {
    let entry = &mut placed.entry;
    match node.tag_name().name() {
        "tied" | "tuplet" => {}
        "slur" => {
            let kind = LineKind::Slur(line_style(node));
            part.lines
                .on_entry(reader, "slur", node, kind, placement(node), entry.id);
        }
        "glissando" | "slide" => {
            let kind = LineKind::Glissando(line_style(node));
            part.lines
                .on_entry(reader, "glissando", node, kind, Placement::Auto, entry.id);
        }
        "articulations" | "ornaments" | "technical" => {
            for mark in node.children().filter(Node::is_element) {
                match mark.tag_name().name() {
                    "tremolo" => {
                        let strokes = mark.text().and_then(|text| text.trim().parse().ok());
                        let strokes: u8 = strokes.unwrap_or(3);
                        entry.tremolo = match mark.attribute("type") {
                            Some("start") => Some(Tremolo::WithNext(strokes)),
                            Some("stop") => None,
                            _ => Some(Tremolo::Repeated(strokes)),
                        };
                    }
                    "wavy-line" => {
                        part.lines.on_entry(
                            reader,
                            "trill",
                            mark,
                            LineKind::Trill,
                            Placement::Auto,
                            entry.id,
                        );
                    }
                    // The sign before a wavy line is part of that line.
                    "trill-mark" if starts_wavy_line(node) => {}
                    _ => match articulation(mark) {
                        Some(kind) => add_mark(reader, entry, kind, placement(mark)),
                        None => reader.leave_out(mark),
                    },
                }
            }
        }
        "fermata" => {
            let length = match node.text().map(str::trim) {
                Some("angled" | "double-angled") => FermataLength::Short,
                Some("square" | "double-square") => FermataLength::Long,
                _ => FermataLength::Normal,
            };
            let side = match node.attribute("type") {
                Some("inverted") => Placement::Below,
                _ => placement(node),
            };
            add_mark(reader, entry, Kind::Fermata(length), side);
        }
        "arpeggiate" => {
            let direction = match node.attribute("direction") {
                Some("up") => ArpeggioDirection::Up,
                Some("down") => ArpeggioDirection::Down,
                _ => ArpeggioDirection::Unmarked,
            };
            add_mark(reader, entry, Kind::Arpeggio(direction), Placement::Auto);
            // Chords with the same number at the same time are rolled as one.
            if let (Some(number), Some(mark)) =
                (node.attribute("number"), entry.articulations.last())
            {
                reader.rolls.insert(mark.id, number.to_owned());
            }
        }
        "non-arpeggiate" => add_mark(reader, entry, Kind::NonArpeggio, Placement::Auto),
        _ => reader.leave_out(node),
    }
}

/// Every note of a chord may repeat a mark, but the chord has it once.
fn add_mark(reader: &mut Reader, entry: &mut Entry, kind: Kind, placement: Placement) {
    let is_new = |mark: &Articulation| mark.kind != kind;
    if entry.articulations.iter().all(is_new) {
        entry.articulations.push(Articulation {
            id: reader.document.ids.next(),
            kind,
            placement,
            joins_below: false,
        });
    }
}

fn starts_wavy_line(ornaments: Node<'_, '_>) -> bool {
    ornaments
        .children()
        .any(|node| node.has_tag_name("wavy-line") && node.attribute("type") == Some("start"))
}

fn articulation(node: Node<'_, '_>) -> Option<Kind> {
    Some(match node.tag_name().name() {
        "staccato" => Kind::Staccato,
        "staccatissimo" | "spiccato" => Kind::Staccatissimo,
        "tenuto" => Kind::Tenuto,
        "accent" => Kind::Accent,
        "strong-accent" => Kind::Marcato,
        "detached-legato" => Kind::Portato,
        "breath-mark" => Kind::BreathMark,
        "caesura" => Kind::Caesura,
        "trill-mark" => Kind::Trill,
        "inverted-mordent" => Kind::ShortTrill,
        "mordent" => Kind::Mordent,
        "turn" => Kind::Turn,
        "inverted-turn" => Kind::InvertedTurn,
        "up-bow" => Kind::UpBow,
        "down-bow" => Kind::DownBow,
        "harmonic" | "open-string" => Kind::Harmonic,
        "stopped" | "snap-pizzicato" => Kind::Plus,
        "fingering" => Kind::Fingering(node.text()?.trim().to_owned()),
        _ => return None,
    })
}

fn written_duration(
    node: Node<'_, '_>,
    modification: Option<Node<'_, '_>>,
    length: Fraction,
) -> Option<Duration> {
    let is_dot = |node: &Node<'_, '_>| node.has_tag_name("dot");
    let dots = node.children().filter(is_dot).count();
    if let Some(value) = child_text(node, "type").and_then(note_value) {
        return Some(Duration::dotted(value, u8::try_from(dots).ok()?));
    }
    // Rests that fill a measure often have no type.
    let ratio = modification.and_then(ratio).unwrap_or(Fraction::WHOLE);
    Duration::from_length(length / ratio)
}

fn ratio(modification: Node<'_, '_>) -> Option<Fraction> {
    let number = |name| child_number::<i64>(modification, name).filter(|&number| number > 0);
    Fraction::checked_new(number("normal-notes")?, number("actual-notes")?)
}

fn note_value(name: &str) -> Option<NoteValue> {
    Some(match name {
        "maxima" => NoteValue::Maxima,
        "long" => NoteValue::Longa,
        "breve" => NoteValue::Breve,
        "whole" => NoteValue::Whole,
        "half" => NoteValue::Half,
        "quarter" => NoteValue::Quarter,
        "eighth" => NoteValue::Eighth,
        "16th" => NoteValue::N16th,
        "32nd" => NoteValue::N32nd,
        "64th" => NoteValue::N64th,
        "128th" => NoteValue::N128th,
        "256th" => NoteValue::N256th,
        "512th" => NoteValue::N512th,
        "1024th" => NoteValue::N1024th,
        _ => return None,
    })
}

/// Finds the tuplets that start here, and opens them.
fn started_tuplets(
    node: Node<'_, '_>,
    modification: Option<Node<'_, '_>>,
    entry: &Entry,
    open: &mut Vec<OpenTuplet>,
) -> Vec<Tuplet> {
    let Some(modification) = modification else {
        open.clear();
        return Vec::new();
    };
    let whole = |name| child_number::<u16>(modification, name).filter(|&number| number > 0);
    let (Some(actual), Some(normal)) = (whole("actual-notes"), whole("normal-notes")) else {
        return Vec::new();
    };
    let dots = |name| {
        let dots = modification.children().filter(|dot| dot.has_tag_name(name));
        u8::try_from(dots.count()).unwrap_or(0)
    };
    let unit = child_text(modification, "normal-type")
        .and_then(note_value)
        .map_or(Duration::from(entry.duration.value), |value| {
            Duration::dotted(value, dots("normal-dot"))
        });
    let starts = node
        .descendants()
        .filter(|node| node.has_tag_name("tuplet") && node.attribute("type") == Some("start"));
    let mut tuplets: Vec<Tuplet> = starts
        .map(|start| {
            let side = |name| {
                let side = child(start, name)?;
                let count = child_number::<u16>(side, "tuplet-number").filter(|&n| n > 0)?;
                let value = child_text(side, "tuplet-type").and_then(note_value);
                let dots = side.children().filter(|dot| dot.has_tag_name("tuplet-dot"));
                let dots = u8::try_from(dots.count()).unwrap_or(0);
                Some((
                    count,
                    value.map_or(unit, |value| Duration::dotted(value, dots)),
                ))
            };
            let mut tuplet = Tuplet::new(actual, normal, unit);
            if let (Some(actual), Some(normal)) = (side("tuplet-actual"), side("tuplet-normal")) {
                (tuplet.count, tuplet.unit) = actual;
                (tuplet.normal_count, tuplet.normal_unit) = normal;
            }
            tuplet.number = match start.attribute("show-number") {
                Some("none") => TupletNumber::Hidden,
                Some("both") => TupletNumber::Ratio,
                _ => TupletNumber::Count,
            };
            tuplet.bracket = match start.attribute("bracket") {
                Some("yes") => TupletBracket::Shown,
                Some("no") => TupletBracket::Hidden,
                _ => TupletBracket::Auto,
            };
            tuplet.placement = placement(start);
            tuplet
        })
        .collect();
    let marked = !tuplets.is_empty();
    if tuplets.is_empty() && open.is_empty() {
        // The rhythm needs a tuplet that the file does not show.
        let mut tuplet = Tuplet::new(actual, normal, unit);
        tuplet.number = TupletNumber::Hidden;
        tuplet.bracket = TupletBracket::Hidden;
        tuplets.push(tuplet);
    }
    open.extend(
        tuplets
            .iter()
            .enumerate()
            .map(|(place, tuplet)| OpenTuplet {
                left: tuplet.written_length(),
                written: Fraction::ZERO,
                ratio: tuplet.ratio(),
                start: (entry.id, place),
                marked,
            }),
    );
    tuplets
}

/// How many beams join this note to the one before.
fn beams_before(node: Node<'_, '_>) -> u8 {
    let beams = node.children().filter(|node| node.has_tag_name("beam"));
    let joined = beams.filter(|beam| {
        let state = beam.text().map(str::trim);
        matches!(state, Some("continue" | "end"))
    });
    u8::try_from(joined.count()).unwrap_or(u8::MAX)
}

fn read_step(name: &str) -> Option<Step> {
    Some(match name {
        "C" => Step::C,
        "D" => Step::D,
        "E" => Step::E,
        "F" => Step::F,
        "G" => Step::G,
        "A" => Step::A,
        "B" => Step::B,
        _ => return None,
    })
}

fn read_pitch(node: Node<'_, '_>) -> Option<Pitch> {
    let (pitch, step, octave) = child(node, "pitch")
        .map(|pitch| (pitch, "step", "octave"))
        .or_else(|| Some((child(node, "unpitched")?, "display-step", "display-octave")))?;
    Some(Pitch::new(
        child_text(pitch, step).and_then(read_step)?,
        child_text(pitch, "alter").map_or(Alteration::NATURAL, read_alteration),
        child_number(pitch, octave)?,
    ))
}

/// Alterations are in semitones, with decimals for microtones.
pub(super) fn read_alteration(text: &str) -> Alteration {
    let semitones: f32 = text.parse().unwrap_or(0.0);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped to a few semitones"
    )]
    Alteration::quarter_tones((semitones.clamp(-4.0, 4.0) * 2.0).round() as i8)
}

fn read_lyric(node: Node<'_, '_>) -> Option<Syllable> {
    let mut text = String::new();
    for item in node.children().filter(Node::is_element) {
        match item.tag_name().name() {
            "text" => text.push_str(item.text().unwrap_or_default()),
            // The curve that joins two syllables on one note.
            "elision" => text.push('\u{203F}'),
            _ => {}
        }
    }
    let extends = child(node, "extend").is_some();
    if text.is_empty() {
        return None;
    }
    let number = node.attribute("number").unwrap_or("1");
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    let number_value = digits.parse().unwrap_or(1);
    let name = number.to_ascii_lowercase();
    let line = if name.contains("chorus") {
        LyricLine::Chorus(number_value)
    } else if name.contains("section") {
        LyricLine::Section(number_value)
    } else {
        LyricLine::Verse(number_value)
    };
    // Programs write the number of a verse as a part of its first word.
    let numbered = text.strip_prefix(&format!("{number_value}."));
    let numbered = numbered.map(|word| word.trim_start_matches([' ', '\u{A0}']).to_owned());
    let numbered = numbered.filter(|word| !word.is_empty());
    let connection = match child_text(node, "syllabic") {
        Some("begin" | "middle") => LyricConnection::Hyphen,
        _ if extends => LyricConnection::Extender,
        _ => LyricConnection::End,
    };
    Some(Syllable {
        numbered: numbered.is_some(),
        ..Syllable::new(line, Text::plain(numbered.unwrap_or(text)), connection)
    })
}

pub(super) fn placement(node: Node<'_, '_>) -> Placement {
    let side = node
        .attribute("placement")
        .or_else(|| node.attribute("orientation"));
    match side {
        Some("above" | "over") => Placement::Above,
        Some("below" | "under") => Placement::Below,
        _ => Placement::Auto,
    }
}

pub(super) fn line_style(node: Node<'_, '_>) -> LineStyle {
    match node.attribute("line-type") {
        Some("dashed") => LineStyle::Dashed,
        Some("dotted") => LineStyle::Dotted,
        Some("wavy") => LineStyle::Wavy,
        _ => LineStyle::Solid,
    }
}

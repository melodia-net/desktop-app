use std::collections::HashMap;

use melodia_model::{
    Anchor, ChordNote, ChordSymbol, Duration, Dynamic, EntryId, Expression, ExpressionKind,
    Fraction, Line, LineKind, LineStyle, Metronome, Navigation, NavigationKind, NoteValue,
    PedalStyle, Placement, Position, Scope, Step, Tempo, Text, TextContent, TextRun, TextStyle,
    Until,
};
use roxmltree::Node;

use super::measure::Part;
use super::note::{line_style, placement, read_alteration};
use super::{Reader, child, child_text};

/// Lines that have started and not ended, by their kind and number.
#[derive(Default)]
pub(super) struct OpenLines(HashMap<(&'static str, String), Line>);

impl OpenLines {
    /// Handles the start or end of a line at an entry.
    pub(super) fn on_entry(
        &mut self,
        reader: &mut Reader,
        name: &'static str,
        node: Node<'_, '_>,
        kind: LineKind,
        side: Placement,
        entry: EntryId,
    ) {
        self.handle(reader, name, node, kind, side, Anchor::Entry(entry));
    }

    fn handle(
        &mut self,
        reader: &mut Reader,
        name: &'static str,
        node: Node<'_, '_>,
        kind: LineKind,
        placement: Placement,
        anchor: Anchor,
    ) {
        let number = node.attribute("number").unwrap_or("1").to_owned();
        match node.attribute("type") {
            Some("stop") => {
                if let Some(mut line) = self.0.remove(&(name, number)) {
                    line.end = anchor;
                    reader.piece.lines.push(line);
                }
            }
            Some("continue" | "resume" | "discontinue" | "change") => {}
            _ => {
                let line = Line {
                    id: reader.document.ids.next(),
                    kind,
                    start: anchor,
                    end: anchor,
                    placement,
                };
                self.0.insert((name, number), line);
            }
        }
    }
}

/// Reads a direction: dynamics, words, hairpins and other lines.
pub(super) fn read(
    reader: &mut Reader,
    part: &mut Part<'_>,
    index: usize,
    at: Fraction,
    node: Node<'_, '_>,
) {
    let staff = part.staff_of(node);
    let side = placement(node);
    let position = Anchor::Position(Position {
        staff,
        measure: reader.piece.measures[index].id,
        at,
    });
    let mut words = Text::default();
    let mut dynamic = None;
    let mut metronome = None;
    let mut rehearsal = None;
    let types = node
        .children()
        .filter(|node| node.has_tag_name("direction-type"));
    for item in types.flat_map(|node| node.children().filter(Node::is_element)) {
        let lines = &mut part.lines;
        match item.tag_name().name() {
            "words" => words.runs.extend(read_words(item)),
            "dynamics" => dynamic = item.children().find_map(read_dynamic),
            "metronome" => metronome = read_metronome(item),
            "rehearsal" => rehearsal = item.text().map(|text| Text::plain(text.trim())),
            "wedge" => {
                let kind = match item.attribute("type") {
                    Some("diminuendo") => LineKind::Diminuendo,
                    _ => LineKind::Crescendo,
                };
                lines.handle(reader, "wedge", item, kind, side, position);
            }
            "octave-shift" => {
                let octaves = match item.attribute("size") {
                    Some("15") => 2,
                    Some("22") => 3,
                    _ => 1,
                };
                // MusicXML says which way the written notes move.
                let octaves = if item.attribute("type") == Some("up") {
                    -octaves
                } else {
                    octaves
                };
                lines.handle(
                    reader,
                    "octave",
                    item,
                    LineKind::Octave(octaves),
                    side,
                    position,
                );
            }
            "pedal" => {
                let line = item.attribute("line") == Some("yes");
                let sign = item.attribute("sign") != Some("no");
                let style = match (line, sign) {
                    (true, true) => PedalStyle::SymbolAndBracket,
                    (true, false) => PedalStyle::Bracket,
                    _ => PedalStyle::Symbols,
                };
                lines.handle(
                    reader,
                    "pedal",
                    item,
                    LineKind::Pedal(style),
                    side,
                    position,
                );
            }
            "dashes" | "bracket" => {
                let kind = LineKind::Text {
                    text: None,
                    style: if item.has_tag_name("dashes") {
                        LineStyle::Dashed
                    } else {
                        line_style(item)
                    },
                    hook: item.has_tag_name("bracket"),
                };
                lines.handle(reader, "text", item, kind, side, position);
            }
            "segno" => navigate(reader, index, NavigationKind::Segno, None),
            "coda" => navigate(reader, index, NavigationKind::Coda, None),
            _ => reader.leave_out(item),
        }
    }

    let sound = child(node, "sound");
    let has_words = !words.runs.is_empty();
    if has_words && let Some(sound) = sound {
        let before = reader.piece.measures[index].navigation.len();
        read_sound(reader, index, sound, Some(&words));
        if reader.piece.measures[index].navigation.len() > before {
            return;
        }
    }
    let tempo = sound
        .and_then(|sound| sound.attribute("tempo"))
        .and_then(|tempo| tempo.parse::<f64>().ok());
    let mut add = |kind, scope| {
        let id = reader.document.ids.next();
        reader.piece.measures[index].expressions.push(Expression {
            id,
            scope,
            at,
            kind,
            placement: side,
            hidden: false,
        });
    };
    let words = has_words.then_some(words);
    if let Some(text) = rehearsal {
        add(ExpressionKind::RehearsalMark(Some(text)), Scope::Piece);
    }
    if let Some(dynamic) = dynamic {
        add(
            ExpressionKind::Dynamic { dynamic, words },
            Scope::Staff(staff),
        );
    } else if metronome.is_some() || (tempo.is_some() && words.is_some()) {
        let show_metronome = metronome.is_some();
        let metronome = metronome.or_else(|| quarters_per_minute(tempo?));
        let tempo = Tempo {
            words,
            metronome,
            show_metronome,
        };
        add(ExpressionKind::Tempo(tempo), Scope::Piece);
    } else if let Some(words) = words {
        let plain = words.to_plain().to_lowercase();
        let changes = [
            "rit",
            "rall",
            "accel",
            "string",
            "a tempo",
            "tempo i",
            "allarg",
            "smorz",
            "calando",
            "più mosso",
            "meno mosso",
        ];
        let italic = words.runs.iter().any(|run| run.style.italic == Some(true));
        if changes.iter().any(|change| plain.starts_with(change)) {
            add(ExpressionKind::TempoChange(words), Scope::Staff(staff));
        } else if italic || side == Placement::Below {
            add(ExpressionKind::Expressive(words), Scope::Staff(staff));
        } else {
            add(ExpressionKind::Technique(words), Scope::Staff(staff));
        }
    }
}

/// Reads jumps, which MusicXML describes as instructions for playback.
pub(super) fn read_sound(
    reader: &mut Reader,
    index: usize,
    node: Node<'_, '_>,
    words: Option<&Text>,
) {
    let has = |name| node.attribute(name).is_some_and(|value| value != "no");
    let plain = words.map(Text::to_plain).unwrap_or_default().to_lowercase();
    let until = if plain.contains("fine") {
        Until::Fine
    } else if plain.contains("coda") {
        Until::Coda
    } else {
        Until::End
    };
    let kind = if has("dacapo") {
        NavigationKind::DaCapo(until)
    } else if has("dalsegno") {
        NavigationKind::DalSegno(until)
    } else if has("tocoda") {
        NavigationKind::ToCoda
    } else if has("fine") {
        NavigationKind::Fine
    } else {
        return;
    };
    navigate(reader, index, kind, words.cloned());
}

fn navigate(reader: &mut Reader, index: usize, kind: NavigationKind, text: Option<Text>) {
    let known = &reader.piece.measures[index].navigation;
    // Every part repeats the same instruction.
    if known.iter().any(|other| other.kind == kind) {
        return;
    }
    let id = reader.document.ids.next();
    let navigation = Navigation { id, kind, text };
    reader.piece.measures[index].navigation.push(navigation);
}

fn read_words(node: Node<'_, '_>) -> Option<TextRun> {
    let text = node.text()?.trim();
    if text.is_empty() {
        return None;
    }
    let is = |name, value| node.attribute(name).map(|found| found == value);
    Some(TextRun {
        content: TextContent::Plain(text.to_owned()),
        style: TextStyle {
            bold: is("font-weight", "bold"),
            italic: is("font-style", "italic"),
            ..TextStyle::default()
        },
    })
}

fn read_dynamic(node: Node<'_, '_>) -> Option<Dynamic> {
    Some(match node.tag_name().name() {
        "n" => Dynamic::Niente,
        "pppppp" => Dynamic::Pppppp,
        "ppppp" => Dynamic::Ppppp,
        "pppp" => Dynamic::Pppp,
        "ppp" => Dynamic::Ppp,
        "pp" => Dynamic::Pp,
        "p" => Dynamic::P,
        "mp" => Dynamic::Mp,
        "mf" => Dynamic::Mf,
        "f" => Dynamic::F,
        "ff" => Dynamic::Ff,
        "fff" => Dynamic::Fff,
        "ffff" => Dynamic::Ffff,
        "fffff" => Dynamic::Fffff,
        "ffffff" => Dynamic::Ffffff,
        "fp" => Dynamic::Fp,
        "fz" => Dynamic::Fz,
        "sf" => Dynamic::Sf,
        "sfz" => Dynamic::Sfz,
        "sffz" => Dynamic::Sffz,
        "sfp" => Dynamic::Sfp,
        "sfpp" => Dynamic::Sfpp,
        "rf" => Dynamic::Rf,
        "rfz" => Dynamic::Rfz,
        _ => return None,
    })
}

fn read_metronome(node: Node<'_, '_>) -> Option<Metronome> {
    let value = match child_text(node, "beat-unit")? {
        "whole" => NoteValue::Whole,
        "half" => NoteValue::Half,
        "quarter" => NoteValue::Quarter,
        "eighth" => NoteValue::Eighth,
        "16th" => NoteValue::N16th,
        "32nd" => NoteValue::N32nd,
        _ => return None,
    };
    let is_dot = |node: &Node<'_, '_>| node.has_tag_name("beat-unit-dot");
    let dots = node.children().filter(is_dot).count();
    let text = child_text(node, "per-minute")?;
    let digits = text.trim_start_matches(|c: char| !c.is_ascii_digit());
    let end = digits
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(digits.len());
    Some(Metronome {
        unit: Duration::dotted(value, u8::try_from(dots).ok()?),
        millibeats_per_minute: millibeats(digits[..end].parse().ok()?)?,
    })
}

fn quarters_per_minute(tempo: f64) -> Option<Metronome> {
    Some(Metronome {
        unit: NoteValue::Quarter.into(),
        millibeats_per_minute: millibeats(tempo)?,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range is checked first"
)]
fn millibeats(beats: f64) -> Option<u32> {
    (beats > 0.0 && beats < 100_000.0).then(|| (beats * 1000.0).round() as u32)
}

/// Reads a chord symbol.
pub(super) fn read_chord(
    reader: &mut Reader,
    part: &Part<'_>,
    index: usize,
    at: Fraction,
    node: Node<'_, '_>,
) {
    let note = |name: &str| -> Option<ChordNote> {
        let node = child(node, name)?;
        let step = match child_text(node, &format!("{name}-step"))? {
            "C" => Step::C,
            "D" => Step::D,
            "E" => Step::E,
            "F" => Step::F,
            "G" => Step::G,
            "A" => Step::A,
            "B" => Step::B,
            _ => return None,
        };
        let alteration = child_text(node, &format!("{name}-alter")).unwrap_or("0");
        Some(ChordNote {
            step,
            alteration: read_alteration(alteration),
        })
    };
    let kind = child(node, "kind");
    let shown = kind.and_then(|kind| kind.attribute("text"));
    let mut suffix = shown
        .unwrap_or_else(|| usual_suffix(kind.and_then(|kind| kind.text()).unwrap_or_default()))
        .to_owned();
    for degree in node.children().filter(|node| node.has_tag_name("degree")) {
        let value = child_text(degree, "degree-value").unwrap_or_default();
        let sign = match child_text(degree, "degree-alter") {
            Some("1") => "#",
            Some("-1") => "b",
            _ => "",
        };
        let action = match child_text(degree, "degree-type") {
            Some("add") if sign.is_empty() => "add",
            Some("subtract") => "no",
            _ => "",
        };
        suffix.push_str(&format!("({action}{sign}{value})"));
    }
    let symbol = ChordSymbol {
        id: reader.document.ids.next(),
        staff: part.staff_of(node),
        at,
        root: note("root"),
        suffix,
        bass: note("bass"),
    };
    reader.piece.measures[index].chords.push(symbol);
}

fn usual_suffix(kind: &str) -> &'static str {
    match kind.trim() {
        "minor" => "m",
        "augmented" => "+",
        "diminished" => "dim",
        "dominant" => "7",
        "major-seventh" => "maj7",
        "minor-seventh" => "m7",
        "diminished-seventh" => "dim7",
        "augmented-seventh" => "+7",
        "half-diminished" => "m7(b5)",
        "major-minor" => "m(maj7)",
        "major-sixth" => "6",
        "minor-sixth" => "m6",
        "dominant-ninth" => "9",
        "major-ninth" => "maj9",
        "minor-ninth" => "m9",
        "dominant-11th" => "11",
        "major-11th" => "maj11",
        "minor-11th" => "m11",
        "dominant-13th" => "13",
        "major-13th" => "maj13",
        "minor-13th" => "m13",
        "suspended-second" => "sus2",
        "suspended-fourth" => "sus4",
        "power" => "5",
        _ => "",
    }
}

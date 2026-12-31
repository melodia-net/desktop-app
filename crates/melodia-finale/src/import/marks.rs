use std::collections::HashSet;

use melodia_model::{
    Anchor, ChordNote, ChordSymbol, Element, Expression, ExpressionKind, Fraction, Handle, Layer,
    Line, LineKind, LineStyle, MarkId, MeasureText, Metronome, Offset, PedalStyle, Piece,
    Placement, Position, Scope, Segment, StaffId, Stroke, Tempo, Text, TextContent, timed,
};

use super::music::{placement, step};
use super::symbols::{dynamic, dynamic_letters, metronome_note};
use super::{Importer, small, units};
use crate::Loss;
use crate::exchange::{self, ChordPart, Run, Shape, ShapeEnd};

/// The height of a five-line staff in EVPU.
const STAFF_HEIGHT: i64 = 96;

/// How far above a staff the marks are that Finale puts there by itself.
const ABOVE: i64 = 101;

/// The height of a note in EVPU.
const NOTE: i64 = 24;

impl Importer<'_> {
    pub(super) fn marks(&mut self, piece: &mut Piece) {
        self.expressions(piece);
        for source in &self.score.measure_texts {
            let place = self.moment(source.measure, source.at);
            let (Some((index, at)), Some(staff)) = (place, self.staff(source.staff)) else {
                continue;
            };
            let text = self.text(&source.text);
            if source.hidden || text.runs.is_empty() {
                continue;
            }
            let id = self.ids.next();
            let (placement, y) = beside_staff(source.offset[1]);
            self.adjust(Element::Mark(id), Handle::Whole, [source.offset[0], y]);
            piece.measures[index].texts.push(MeasureText {
                id,
                scope: Scope::Staff(staff),
                at,
                text,
                placement,
                strokes: Vec::new(),
            });
        }
        for source in &self.score.chords {
            self.chord(source, piece);
        }
    }

    fn expressions(&mut self, piece: &mut Piece) {
        // Finale has a tempo or rehearsal mark for a list of staves once for each
        // staff. The one of the top staff is for all. The others repeat it in the
        // score, such as above the strings.
        let is_shared = |source: &exchange::Expression| {
            let kind = source.kind.as_str();
            source.staff_list.is_some() && matches!(kind, "tempo" | "tempo_change" | "rehearsal")
        };
        let key = |source: &exchange::Expression| {
            let runs = source.text.iter();
            let said: String = runs.map(|run| run.text.as_str()).collect();
            (source.measure, source.at.0, said, source.only_in.clone())
        };
        let sources = &self.score.expressions;
        let mut for_all: HashSet<_> = sources
            .iter()
            .filter(|source| is_shared(source) && source.staff == TOP_STAFF)
            .map(key)
            .collect();
        let mut listed = HashSet::new();
        for source in sources {
            let own = match source.staff {
                BOTTOM_STAFF => piece.staves.last().map(|staff| staff.id),
                staff => self.staff(staff),
            };
            // Like lines, marks stay behind when their staff is deleted.
            if source.staff > 0 && own.is_none() {
                continue;
            }
            let mut scope = own.map_or(Scope::Piece, Scope::Staff);
            let mut is_repeated = false;
            if is_shared(source) {
                let key = key(source);
                if !listed.insert((key.clone(), source.staff)) {
                    continue;
                }
                let everywhere = (key.0, key.1, key.2.clone(), None);
                is_repeated = source.staff != TOP_STAFF
                    && (for_all.contains(&everywhere) || for_all.contains(&key));
                if !is_repeated {
                    for_all.insert(key);
                    scope = Scope::Piece;
                }
            }
            self.expression(source, (scope, is_repeated), piece);
        }
    }

    fn expression(
        &mut self,
        source: &exchange::Expression,
        (scope, is_repeated): (Scope, bool),
        piece: &mut Piece,
    ) {
        if source.kind == "shape" && source.strokes.is_empty() {
            self.lose(Loss::ShapeExpression);
            return;
        }
        let Some((index, at)) = self.moment(source.measure, source.at) else {
            return;
        };
        let content = if source.strokes.is_empty() {
            self.expression_kind(source)
        } else {
            Some(Content::Text(Text::default()))
        };
        // Some of Finale's own hidden marks have no text at all.
        let Some(content) = content else { return };
        let id = self.ids.next();
        match source.only_in.as_deref() {
            Some("parts") => self.only_in_parts.push(id),
            None if !is_repeated => {}
            _ => self.only_in_score.push(id),
        }
        let in_score = source.offset.unwrap_or_default();
        let is_rehearsal = matches!(
            content,
            Content::Expression(ExpressionKind::RehearsalMark(_))
        );
        // The highest and lowest note there, from the top line.
        let beside = match scope {
            Scope::Staff(staff) => Some(staff),
            Scope::Piece => source.on_staff.and_then(|staff| self.staff(staff)),
        };
        let notes = beside.and_then(|staff| heights(piece, staff, index, at));
        let place = |moved| expression_place(source, moved, notes, is_rehearsal);
        let ([x, y], height) = place(in_score);
        let placement = match height {
            // What is for all staves is above the first.
            Some(_) if scope == Scope::Piece => Placement::Above,
            Some(height) => beside_staff(height).0,
            None => match source.vertical.as_str() {
                "above_staff" | "above_entry" | "above_staff_or_entry" => Placement::Above,
                "below_staff" | "below_entry" | "below_staff_or_entry" => Placement::Below,
                _ => side_of(source.default_offset[1] + y),
            },
        };
        let from_side = |height| from_side(height, placement);
        let element = Element::Mark(id);
        if height.is_some() || [x, y] != [0, 0] {
            let moved = [x, height.map_or(y, from_side)];
            self.adjust(element, Handle::Whole, moved);
        }
        for own in &source.in_parts {
            if own.offset != in_score {
                let ([x, y], height) = place(own.offset);
                let moved = [x, height.map_or(y, from_side)];
                self.adjust_in_part(own.part, element, Handle::Whole, moved);
            }
        }
        let hidden = self.hidden(source, id);
        let measure = &mut piece.measures[index];
        match content {
            Content::Expression(kind) => measure.expressions.push(Expression {
                id,
                scope,
                at,
                kind,
                placement,
                hidden,
            }),
            Content::Text(text) if !hidden => measure.texts.push(MeasureText {
                id,
                scope,
                at,
                text,
                placement,
                strokes: source.strokes.iter().map(stroke).collect(),
            }),
            Content::Text(_) => {}
        }
    }

    /// Whether a mark is hidden everywhere. Where only some layouts hide it,
    /// they say so themselves.
    fn hidden(&mut self, source: &exchange::Expression, id: MarkId) -> bool {
        let in_part = |part: i64| source.in_parts.iter().find(|own| own.part == part);
        let is_hidden = |part| in_part(part).map_or(source.hidden, |own| own.hidden);
        let parts = self.score.parts.iter().map(|part| part.id);
        let (hiding, showing): (Vec<_>, Vec<_>) = parts.partition(|&part| is_hidden(part));
        if showing.is_empty() {
            return source.hidden;
        }
        for part in hiding {
            self.hidden_in.entry(part).or_default().push(id);
        }
        false
    }

    /// Finale's categories say what a text is for. Older files have none, so
    /// the symbols decide first.
    fn expression_kind(&mut self, source: &exchange::Expression) -> Option<Content> {
        let whole = self.text(&source.text);
        if whole.runs.is_empty() {
            return None;
        }
        let framed = source.enclosure.is_some();
        let is_mark = source.kind == "rehearsal"
            || (framed && source.kind == "other" && whole.to_plain().trim().chars().count() <= 3);
        if framed && !is_mark {
            self.lose(Loss::Enclosure);
        }
        if is_mark {
            return Some(ExpressionKind::RehearsalMark(Some(whole)).into());
        }
        if let Some((letters, words)) = split_dynamic(&source.text)
            && let Some(dynamic) = dynamic(&letters)
        {
            let words = Some(self.text(&words)).filter(|words| !words.to_plain().trim().is_empty());
            return Some(ExpressionKind::Dynamic { dynamic, words }.into());
        }
        if let Some((before, metronome)) = split_metronome(&source.text) {
            let words = trim_bracket(self.text(&before));
            let tempo = Tempo {
                words: Some(words).filter(|words| !words.runs.is_empty()),
                metronome: Some(metronome),
                show_metronome: true,
            };
            return Some(ExpressionKind::Tempo(tempo).into());
        }
        Some(match source.kind.as_str() {
            "tempo" => {
                let words = Some(whole);
                ExpressionKind::Tempo(Tempo {
                    words,
                    ..Tempo::default()
                })
                .into()
            }
            "tempo_change" => ExpressionKind::TempoChange(whole).into(),
            "expressive" | "dynamics" => ExpressionKind::Expressive(whole).into(),
            "technique" => ExpressionKind::Technique(whole).into(),
            _ => Content::Text(whole),
        })
    }

    fn chord(&mut self, source: &exchange::Chord, piece: &mut Piece) {
        let place = self.moment(source.measure, source.at);
        let (Some((index, at)), Some(staff)) = (place, self.staff(source.staff)) else {
            return;
        };
        if source.fretboard {
            self.lose(Loss::Fretboard);
        }
        if source.root.is_none() && source.bass.is_none() && source.suffix.is_empty() {
            return;
        }
        let mut suffix = String::new();
        for part in &source.suffix {
            match chord_text(part) {
                Some(text) => suffix.push_str(&text),
                None => self.lose(Loss::ChordSymbol),
            }
        }
        let note = |[from_c, alteration]: [i64; 2]| ChordNote {
            step: step(from_c),
            alteration: melodia_model::Alteration::semitones(small(alteration.clamp(-2, 2))),
        };
        let id = self.ids.next();
        if let Some(moved) = source.offset {
            self.adjust(Element::Mark(id), Handle::Whole, moved);
        }
        piece.measures[index].chords.push(ChordSymbol {
            id,
            staff,
            at,
            root: source.root.map(note),
            suffix,
            bass: source.bass.map(note),
        });
    }

    pub(super) fn lines(&mut self, piece: &mut Piece) {
        for source in &self.score.shapes {
            // Hyphens and extensions come with the lyrics.
            if source.hidden || source.kind.starts_with("lyric_") {
                continue;
            }
            // Finale keeps the lines of staves that were deleted, such as in a
            // part that was made from a score, and does not show them.
            let deleted = |end: &ShapeEnd| self.staff(end.staff).is_none();
            if deleted(&source.start) || deleted(&source.end) {
                continue;
            }
            let Some(kind) = self.line_kind(source) else {
                self.lose(Loss::Line);
                continue;
            };
            let ends = if matches!(kind, LineKind::Octave(_)) {
                (
                    self.octave_end(piece, &source.start, true),
                    self.octave_end(piece, &source.end, false),
                )
            } else {
                (self.anchor(&source.start), self.anchor(&source.end))
            };
            let (Some(start), Some(end)) = ends else {
                self.lose(Loss::Line);
                continue;
            };
            if source.curve_before_break.is_some() || source.curve_after_break.is_some() {
                self.lose(Loss::SlurShape);
            }
            let id = self.ids.next();
            if let Some([start_x, start_y, end_x, end_y]) = source.curve {
                // Finale measures them from the ends too.
                let element = Element::Line(id, Segment::default());
                self.adjust(element, Handle::ControlStart, [start_x, start_y]);
                self.adjust(element, Handle::ControlEnd, [end_x, end_y]);
            }
            // Away from notes, heights are from the top of the staff, and both ends
            // count from the side that the first is on.
            let height = |end: &ShapeEnd| end.offset.map_or(0, |[_, y]| y);
            let (side, first) = beside_staff(height(&source.start));
            for (end, handle) in [(&source.start, Handle::Start), (&source.end, Handle::End)] {
                let [x, y] = end.offset.unwrap_or_default();
                let y = match source.on_notes {
                    true => y,
                    false => y - height(&source.start) + first,
                };
                let moved = [x, y];
                if moved != [0, 0] {
                    let element = Element::Line(id, Segment::default());
                    self.adjust(element, handle, moved);
                }
            }
            for own in &source.in_parts {
                let element = Element::Line(id, Segment::default());
                // Heights away from notes count from the same side as in the score.
                let from = if source.on_notes {
                    0
                } else {
                    first - height(&source.start)
                };
                for (end, [x, y], handle) in [
                    (&source.start, own.start, Handle::Start),
                    (&source.end, own.end, Handle::End),
                ] {
                    if [x, y] != end.offset.unwrap_or_default() {
                        self.adjust_in_part(own.part, element, handle, [x, y + from]);
                    }
                }
                if own.curve != source.curve.unwrap_or_default() {
                    let [start_x, start_y, end_x, end_y] = own.curve;
                    let start = (Handle::ControlStart, [start_x, start_y]);
                    for (handle, moved) in [start, (Handle::ControlEnd, [end_x, end_y])] {
                        self.adjust_in_part(own.part, element, handle, moved);
                    }
                }
            }
            piece.lines.push(Line {
                id,
                kind,
                start,
                end,
                placement: match (&source.side, source.on_notes) {
                    (_, false) => side,
                    (Some(side), true) => placement(Some(side.as_str())),
                    // A curve that was shaped shows its side.
                    (None, true) if let Some([_, start, _, end]) = source.curve => {
                        match (start.signum(), end.signum()) {
                            (1, 0 | 1) | (0, 1) => Placement::Above,
                            (-1, 0 | -1) | (0, -1) => Placement::Below,
                            _ => Placement::Auto,
                        }
                    }
                    (None, true) => Placement::Auto,
                },
            });
        }
        Self::sound_octaves(piece);
    }

    /// Finale stores the notes under an octave line as they are written.
    /// Melodia has them as they sound.
    fn sound_octaves(piece: &mut Piece) {
        let place = |piece: &Piece, anchor| match anchor {
            Anchor::Position(position) => {
                let position: Position = position;
                let mut measures = piece.measures.iter();
                let index = measures.position(|measure| measure.id == position.measure)?;
                Some((position.staff, (index, position.at)))
            }
            // Finale's octave lines never hold on to notes.
            Anchor::Entry(_) => None,
        };
        let lines = piece.lines.iter().filter_map(|line| {
            let LineKind::Octave(octaves) = line.kind else {
                return None;
            };
            let (staff, start) = place(piece, line.start)?;
            Some((octaves, staff, start, place(piece, line.end)?.1))
        });
        let lines: Vec<_> = lines.collect();
        for (index, measure) in piece.measures.iter_mut().enumerate() {
            for (&staff, music) in &mut measure.music {
                let here = lines.iter().filter(|&&(_, on, start, end)| {
                    on == staff && start.0 <= index && index <= end.0
                });
                let here: Vec<_> = here.collect();
                if here.is_empty() {
                    continue;
                }
                let octaves = |at| {
                    let now = (index, at);
                    let over = here.iter().filter(|line| line.2 <= now && now < line.3);
                    over.map(|line| line.0).sum::<i8>()
                };
                for layer in &mut music.layers {
                    let second = layer.second.iter_mut();
                    let passages = second.map(|passage| (passage.at, &mut passage.entries));
                    let first = (Fraction::ZERO, &mut layer.first);
                    for (start, entries) in std::iter::once(first).chain(passages) {
                        let times: Vec<_> =
                            timed(start, entries).iter().map(|one| one.at).collect();
                        for (entry, at) in entries.iter_mut().zip(times) {
                            for note in &mut entry.notes {
                                note.pitch.octave += octaves(at);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Where an octave line starts or ends, so that it covers the notes that it
    /// is drawn over. Finale keeps the place of its ends, which can be a little
    /// after the start of a note that is still under it.
    fn octave_end(&self, piece: &Piece, end: &ShapeEnd, is_start: bool) -> Option<Anchor> {
        let anchor = self.anchor(end)?;
        let Anchor::Position(mut position) = anchor else {
            return Some(anchor);
        };
        let (index, _) = self.moment(end.measure, end.at)?;
        let Some(music) = piece.measures[index].music.get(&position.staff) else {
            return Some(anchor);
        };
        let passages = music.layers.iter().flat_map(Layer::passages);
        let mut notes = passages
            .flat_map(|(start, entries)| timed(start, entries))
            .filter(|one| !one.entry.notes.is_empty());
        if is_start {
            let is_over = |at: Fraction, length: Fraction| {
                at < position.at && (position.at - at) * 8 <= length
            };
            if let Some(note) = notes.find(|one| is_over(one.at, one.length)) {
                position.at = note.at;
            }
        } else {
            // A third of the width of a note.
            let reaches = end.offset.is_some_and(|[x, _]| x > 8);
            if reaches && notes.any(|one| one.at == position.at) {
                position.at += Fraction::new(1, 4096);
            }
        }
        Some(Anchor::Position(position))
    }

    fn anchor(&self, end: &ShapeEnd) -> Option<Anchor> {
        if let Some(&entry) = end.entry.and_then(|entry| self.entries.get(&entry)) {
            return Some(Anchor::Entry(entry));
        }
        let (index, at) = self.moment(end.measure, end.at)?;
        Some(Anchor::Position(Position {
            staff: self.staff(end.staff)?,
            measure: self.measures[index].id,
            at,
        }))
    }

    fn line_kind(&mut self, source: &Shape) -> Option<LineKind> {
        let plain = |style| LineKind::Text {
            text: None,
            style,
            hook: source.end_hook,
        };
        Some(match source.kind.as_str() {
            "slur" => LineKind::Slur(LineStyle::Solid),
            "dashed_slur" => LineKind::Slur(LineStyle::Dashed),
            "crescendo" => LineKind::Crescendo,
            "decrescendo" => LineKind::Diminuendo,
            "octave_up" => LineKind::Octave(1),
            "octave_down" => LineKind::Octave(-1),
            "two_octaves_up" => LineKind::Octave(2),
            "two_octaves_down" => LineKind::Octave(-2),
            "trill" | "trill_line" => LineKind::Trill,
            "line" => plain(LineStyle::Solid),
            "dashed_line" => plain(LineStyle::Dashed),
            "glissando" | "custom_line" => return self.custom_line(source),
            _ => return None,
        })
    }

    fn custom_line(&mut self, source: &Shape) -> Option<LineKind> {
        let line = source.line.as_ref()?;
        let is_symbol = |run: &Run, name: &str| {
            let mut glyphs = run.glyphs.iter().flatten();
            glyphs.any(|(glyph, _)| glyph.starts_with(name))
        };
        let style = match line.style.as_str() {
            "dashed" => LineStyle::Dashed,
            "symbol" => {
                let glyph = line.symbol.as_ref().map_or("", |symbol| &symbol.glyph);
                if !glyph.starts_with("wiggle") {
                    self.lose(Loss::Line);
                }
                LineStyle::Wavy
            }
            _ => LineStyle::Solid,
        };
        if source.kind == "glissando" {
            return Some(LineKind::Glissando(style));
        }
        let hook = line.end_hook_64ths.is_some();
        let starts_with_pedal = line
            .start_text
            .iter()
            .any(|run| is_symbol(run, "keyboardPedalP"));
        if starts_with_pedal {
            return Some(LineKind::Pedal(if hook {
                PedalStyle::SymbolAndBracket
            } else {
                PedalStyle::Symbols
            }));
        }
        if !line.end_text.is_empty() || !line.center_text.is_empty() {
            self.lose(Loss::Line);
        }
        let text = self.text(&line.start_text);
        Some(LineKind::Text {
            text: Some(text).filter(|text| !text.runs.is_empty()),
            style,
            hook,
        })
    }
}

enum Content {
    Expression(ExpressionKind),
    Text(Text),
}

impl From<ExpressionKind> for Content {
    fn from(kind: ExpressionKind) -> Self {
        Self::Expression(kind)
    }
}

/// Finale's numbers for the top and the bottom staff of every system.
const TOP_STAFF: i64 = -1;
const BOTTOM_STAFF: i64 = -2;

/// Finale's heights go up.
fn stroke(&[x1, y1, x2, y2, thickness]: &[i64; 5]) -> Stroke {
    let place = |x: i64, y: i64| Offset {
        x: units(x),
        y: units(-y),
    };
    Stroke {
        from: place(x1, y1),
        to: place(x2, y2),
        thickness: units(thickness),
    }
}

/// The side of a staff that a height above its top line is on, and how far it is
/// from where Melodia measures the marks that are moved by hand.
fn beside_staff(height: i64) -> (Placement, i64) {
    let side = if height >= -STAFF_HEIGHT / 2 {
        Placement::Above
    } else {
        Placement::Below
    };
    (side, from_side(height, side))
}

/// How far something at a height is from where Melodia has it on that side.
fn from_side(height: i64, side: Placement) -> i64 {
    match side {
        Placement::Below => height + STAFF_HEIGHT + 80,
        _ => height - ABOVE,
    }
}

/// How far an expression was moved and how high it is above the top line. What
/// Finale places by itself, Melodia does too, so it has no height unless it was
/// moved by hand. `notes` are the highest and lowest note there.
fn expression_place(
    source: &exchange::Expression,
    [x, y]: exchange::Offset,
    notes: Option<(i64, i64)>,
    is_rehearsal: bool,
) -> (exchange::Offset, Option<i64>) {
    let [usual_x, usual_y] = source.default_offset;
    let by_hand = |how: &str| how == "manual" || how == "reference_line";
    let x = if by_hand(&source.horizontal) {
        usual_x + x
    } else {
        x
    };
    let (top, bottom) = (notes.map(|(top, _)| top), notes.map(|(_, bottom)| bottom));
    let height = match source.vertical.as_str() {
        _ if is_rehearsal => None,
        "manual" | "reference_line" => Some(usual_y + y),
        // Where there is a rest, they count from the middle line.
        "top_note" => Some(top.unwrap_or(-STAFF_HEIGHT / 2) + usual_y + y),
        "bottom_note" => Some(bottom.unwrap_or(-STAFF_HEIGHT / 2) + usual_y + y),
        "above_staff" if (x, y) != (0, 0) => Some(ABOVE + usual_y + y),
        "above_staff_or_entry" if (x, y) != (0, 0) => {
            let usual = usual_y + ABOVE;
            let entry = top.map(|top| top + NOTE / 2 + source.entry_offset);
            Some(entry.map_or(usual, |entry| entry.max(usual)) + y)
        }
        // Finale keeps it under low notes, but only at that place.
        "below_staff_or_entry" if (x, y) != (0, 0) => {
            let usual = usual_y - 2 * STAFF_HEIGHT;
            let entry = bottom.map(|bottom| bottom - NOTE / 2 + source.entry_offset);
            Some(entry.map_or(usual, |entry| entry.min(usual)) + y)
        }
        _ => None,
    };
    ([x, y], height)
}

/// The highest and lowest note that starts at a moment, above the top line.
fn heights(piece: &Piece, staff: StaffId, measure: usize, at: Fraction) -> Option<(i64, i64)> {
    let music = piece.measures.get(measure)?.music.get(&staff)?;
    let passages = music.layers.iter().flat_map(Layer::passages);
    let entries = passages.flat_map(|(start, entries)| timed(start, entries));
    let notes = entries
        .filter(|one| one.at == at)
        .flat_map(|one| &one.entry.notes);
    let top_line = piece.clef_at(staff, measure, at).bottom_line() + 8;
    let steps = notes.map(|note| i64::from(note.pitch.diatonic() - top_line));
    let (low, high) = steps.fold(None, |found, step| {
        let (low, high) = found.unwrap_or((step, step));
        Some((step.min(low), step.max(high)))
    })?;
    Some((high * NOTE / 2, low * NOTE / 2))
}

/// The side of the staff that a height from its top line is on.
fn side_of(height: i64) -> Placement {
    if height >= 0 {
        Placement::Above
    } else if height <= -STAFF_HEIGHT {
        Placement::Below
    } else {
        Placement::Auto
    }
}

/// The letters of a dynamic at the start of a text, and the words after it.
fn split_dynamic(runs: &[Run]) -> Option<(String, Vec<Run>)> {
    let mut letters = String::new();
    for (order, run) in runs.iter().enumerate() {
        let blank = run.text.trim().is_empty();
        let read: Option<String> = run
            .glyphs
            .iter()
            .flatten()
            .map(|(glyph, _)| dynamic_letters(glyph))
            .collect();
        match read {
            Some(read) if !read.is_empty() => letters.push_str(&read),
            _ if blank && letters.is_empty() => {}
            // Symbols in the middle of a text do not make it a dynamic.
            _ if letters.is_empty() => return None,
            _ => return Some((letters, runs[order..].to_vec())),
        }
    }
    (!letters.is_empty()).then_some((letters, Vec::new()))
}

/// Finds "♩ = 120", and what stands before it.
fn split_metronome(runs: &[Run]) -> Option<(Vec<Run>, Metronome)> {
    let find = |run: &Run| {
        let glyphs = run.glyphs.as_deref()?.iter();
        let mut notes = glyphs.enumerate();
        notes.find_map(|(at, (glyph, _))| Some((at, metronome_note(glyph)?)))
    };
    let (order, (at, value)) = runs
        .iter()
        .enumerate()
        .find_map(|(order, run)| Some((order, find(run)?)))?;
    let run = &runs[order];
    let dots = run.glyphs.iter().flatten().skip(at + 1);
    let dots = dots
        .take_while(|(glyph, _)| matches!(glyph.as_str(), "metAugmentationDot" | "augmentationDot"))
        .count();
    let after: String = signs(run)
        .skip(at + 1 + dots)
        .chain(runs[order + 1..].iter().flat_map(signs))
        .collect();
    let speed = after.trim().strip_prefix('=')?;
    let speed = speed.trim_end_matches(|c: char| c == ')' || c.is_whitespace());
    let speed = speed.trim_start_matches(|c: char| c.is_alphabetic() || " .".contains(c));
    let millibeats = thousandths(speed)?;

    let mut before = runs[..order].to_vec();
    before.push(Run {
        text: run.text.chars().take(at).collect(),
        glyphs: run
            .glyphs
            .as_ref()
            .map(|glyphs| glyphs.iter().take(at).cloned().collect()),
        ..run.clone()
    });
    Some((
        before,
        Metronome {
            unit: melodia_model::Duration::dotted(value, u8::try_from(dots).ok()?),
            millibeats_per_minute: millibeats,
        },
    ))
}

/// The letters of a text. A speed can also be spelled with a music font's equals
/// sign and numbers, such as those of tuplets.
fn signs(run: &Run) -> impl Iterator<Item = char> {
    let glyphs = run.glyphs.as_deref().unwrap_or_default();
    run.text.chars().enumerate().map(|(at, letter)| {
        let name = glyphs.get(at).map_or("", |(name, _)| name.as_str());
        if name == "timeSigEquals" {
            return '=';
        }
        let number = ["tuplet", "timeSig"]
            .iter()
            .find_map(|kind| name.strip_prefix(kind)?.parse::<u8>().ok());
        number.map_or(letter, |number| char::from(b'0' + number % 10))
    })
}

/// Reads "132" or "66.5" as thousandths, without floating point.
fn thousandths(number: &str) -> Option<u32> {
    let (whole, decimals) = number.split_once(['.', ',']).unwrap_or((number, ""));
    let digits = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(decimals) || decimals.len() > 3 {
        return None;
    }
    let result = format!("{whole}{decimals:0<3}").parse().ok();
    result.filter(|&speed| speed > 0)
}

/// Takes the open bracket off "Allegro (".
fn trim_bracket(mut text: Text) -> Text {
    while let Some(last) = text.runs.last_mut() {
        if let TextContent::Plain(said) = &mut last.content {
            let kept = said.trim_end_matches(|c: char| c == '(' || c.is_whitespace());
            said.truncate(kept.len());
            if said.is_empty() {
                text.runs.pop();
                continue;
            }
        }
        break;
    }
    text
}

fn chord_text(part: &ChordPart) -> Option<String> {
    let sign = part.sign.as_str();
    if let Some(number) = part.number {
        return Some(format!("{sign}{number}"));
    }
    let symbol = part.symbol.as_ref()?;
    let said = match symbol.glyph.as_str() {
        "accidentalSharp" | "csymAccidentalSharp" => "#".to_owned(),
        "accidentalFlat" | "csymAccidentalFlat" => "b".to_owned(),
        "accidentalNatural" | "csymAccidentalNatural" => "\u{266E}".to_owned(),
        "csymDiminished" => "\u{B0}".to_owned(),
        "csymHalfDiminished" => "\u{F8}".to_owned(),
        "csymAugmented" => "+".to_owned(),
        "csymMinor" => "-".to_owned(),
        "csymMajorSeventh" => "\u{394}".to_owned(),
        "csymParensLeftTall" | "csymParensLeftVeryTall" => "(".to_owned(),
        "csymParensRightTall" | "csymParensRightVeryTall" => ")".to_owned(),
        "csymBracketLeftTall" => "[".to_owned(),
        "csymBracketRightTall" => "]".to_owned(),
        "csymAlteredBassSlash" | "csymDiagonalArrangementSlash" => "/".to_owned(),
        "" => {
            let character = char::from_u32(symbol.char)?;
            let own_code = matches!(character, '\u{E000}'..='\u{F8FF}');
            (!character.is_control() && !own_code).then(|| character.to_string())?
        }
        _ => return None,
    };
    Some(format!("{sign}{said}"))
}

#[cfg(test)]
mod tests {
    use melodia_model::{Dynamic, NoteValue};

    use super::*;

    fn run(text: &str, glyphs: &[&str]) -> Run {
        let named = glyphs.iter().map(|&glyph| (glyph.to_owned(), 0)).collect();
        Run {
            text: text.to_owned(),
            glyphs: (!glyphs.is_empty()).then_some(named),
            ..Run::default()
        }
    }

    #[test]
    fn a_metronome_mark_is_found_in_its_text() {
        let text = [
            run("Allegro (", &[]),
            run("qd", &["metNoteQuarterUp", "metAugmentationDot"]),
            run(" = ca. 66.5)", &[]),
        ];
        let (before, metronome) = split_metronome(&text).unwrap();
        assert_eq!(before[0].text, "Allegro (");
        assert_eq!(
            metronome.unit,
            melodia_model::Duration::dotted(NoteValue::Quarter, 1)
        );
        assert_eq!(metronome.millibeats_per_minute, 66_500);
        let symbols = [
            run("q", &["noteQuarterUp"]),
            run("ÈÁ££", &["timeSigEquals", "tuplet1", "tuplet3", "tuplet3"]),
        ];
        let (_, metronome) = split_metronome(&symbols).unwrap();
        assert_eq!(metronome.millibeats_per_minute, 133_000);
        // A change of the beat is not a speed.
        let change = [run("q", &["metNoteQuarterUp"]), run(" = e", &[])];
        assert!(split_metronome(&change).is_none());
    }

    #[test]
    fn a_dynamic_is_split_from_its_words() {
        let (letters, words) =
            split_dynamic(&[run("p", &["dynamicPiano"]), run(" dolce", &[])]).unwrap();
        assert_eq!(dynamic(&letters), Some(Dynamic::P));
        assert_eq!(words[0].text, " dolce");
        assert!(split_dynamic(&[run("sempre ", &[]), run("p", &["dynamicPiano"])]).is_none());
    }

    #[test]
    fn chord_suffixes_are_spelled_out() {
        let part = |sign: &str, number| ChordPart {
            sign: sign.to_owned(),
            number,
            symbol: None,
        };
        assert_eq!(chord_text(&part("#", Some(11))).as_deref(), Some("#11"));
        assert_eq!(chord_text(&part("", None)), None);
    }
}

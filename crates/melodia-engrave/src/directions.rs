//! Dynamics, tempo marks, texts and lines, which belong to a moment instead of
//! a note.

use melodia_model::{
    Anchor, Dynamic, Element, ExpressionKind, Fraction, Length, Line, LineKind, LineStyle, MarkId,
    Metronome, NavigationKind, NoteValue, Offset, PedalStyle, Placement, Scope, Segment, StaffId,
    Stroke, Tempo, Text, TextLook, Until,
};
use melodia_text::smufl;

use crate::bar::PlacedLine;
use crate::curve::ByHand;
use crate::ink::{
    Ink, Rect, Run, STAFF_HEIGHT, font_for, sp, symbol_advance, symbol_box, text_box,
};
use crate::marks::rest_on;
use crate::strokes::wave;
use crate::system::{Score, System};
use crate::{Point, harmony, lyrics, words};

/// Something in a row of dynamics. Heights are from the middle of the row.
struct Item {
    from: Length,
    to: Length,
    start: Fraction,
    ink: Ink,
    areas: Vec<Rect>,
    /// How far someone moved it, from beside which staff, and whether from
    /// above that.
    by_hand: Option<(Offset, usize, bool)>,
}

impl Item {
    fn move_right(&mut self, by: Length) {
        self.from += by;
        self.to += by;
        let ink = std::mem::take(&mut self.ink);
        self.ink.append(ink, by, Length::ZERO);
        for area in &mut self.areas {
            *area = area.moved(by, Length::ZERO);
        }
    }
}

/// Dynamics that share a height, between two staves of one instrument.
pub(crate) struct Floating {
    /// The staff above.
    staff: usize,
    items: Vec<Item>,
    /// The highest place that is clear of the staff above.
    least: Length,
}

/// Draws everything that has its place on one staff. What goes in the middle
/// between two staves is returned, for when their distance is known.
pub(crate) fn draw_on_staves(score: &Score<'_>, system: &mut System<'_>) -> Vec<Floating> {
    let mut floating = Vec::new();
    for index in 0..system.staves.len() {
        let id = system.staves[index].id;
        draw_octave_lines(score, system, index, id);
        let texts = draw_staff_texts(score, system, index, id);
        draw_long_marks(score, system, index, id, &texts);
        for above in [false, true] {
            let mut items = row_items(score, system, index, above);
            for item in items.extract_if(.., |item| item.by_hand.is_some()) {
                let Some((by, own, above)) = item.by_hand else {
                    continue;
                };
                // The foot of the letters is under the middle of the row.
                let y = line_by_hand(above) - sp(50);
                let staff = &mut system.staves[own];
                for area in item.areas {
                    staff.block(area.moved(by.x, y + by.y));
                }
                staff.ink.append(item.ink, Length::ZERO, y);
            }
            for chain in chains(items) {
                let shared = !above && shares_instrument(score, system, index);
                let least = row_height(system, index, &chain, (above, shared));
                let staff = &mut system.staves[index];
                for item in &chain {
                    for area in &item.areas {
                        staff.block(area.moved(Length::ZERO, least));
                    }
                }
                if shared {
                    floating.push(Floating {
                        staff: index,
                        items: chain,
                        least,
                    });
                } else {
                    for item in chain {
                        staff.ink.append(item.ink, Length::ZERO, least);
                    }
                }
            }
        }
        lyrics::draw(score, system, index);
        harmony::draw(score, system, index);
        draw_pedals(score, system, index, id);
    }
    floating
}

/// Draws the dynamics between staves, halfway where there is room.
pub(crate) fn draw_floating(system: &mut System<'_>, floating: Vec<Floating>) {
    for Floating {
        staff,
        items,
        least,
    } in floating
    {
        let distance = system.staves[staff + 1].top - system.staves[staff].top;
        let lower = &system.staves[staff + 1].above;
        let limits = items.iter().flat_map(|item| &item.areas).map(|area| {
            let edge = lower.edge(area.left - ROW_SIDE, area.right + ROW_SIDE);
            distance + edge.unwrap_or(Length::ZERO).min(Length::ZERO) - ROW_GAP - area.bottom
        });
        let most = limits.min().unwrap_or(distance);
        let middle = (STAFF_HEIGHT + distance) / 2;
        let y = if most < least {
            (most + least) / 2
        } else {
            middle.clamp(least, most)
        };
        for item in items {
            system.staves[staff].ink.append(item.ink, Length::ZERO, y);
        }
    }
}

/// Whether the next staff belongs to the same instrument.
fn shares_instrument(score: &Score<'_>, system: &System<'_>, index: usize) -> bool {
    let piece = score.context.piece;
    let instrument = |index: usize| {
        let staff = system.staves.get(index)?;
        piece
            .instrument_of(staff.id)
            .map(|instrument| instrument.id)
    };
    instrument(index).is_some_and(|own| instrument(index + 1) == Some(own))
}

/// The height that marks are moved from when someone placed them by hand: a
/// fixed line beside the staff, as in Finale. So a speed can stand beside its
/// word, and nothing moves when the notes change.
const fn line_by_hand(above: bool) -> Length {
    if above { sp(-420) } else { sp(733) }
}

const ROW_GAP: Length = sp(60);
const ROW_SIDE: Length = sp(30);

fn row_height(
    system: &System<'_>,
    index: usize,
    items: &[Item],
    (above, shared): (bool, bool),
) -> Length {
    let staff = &system.staves[index];
    let heights = items.iter().flat_map(|item| &item.areas).map(|area| {
        let edge = staff
            .profile(above)
            .edge(area.left - ROW_SIDE, area.right + ROW_SIDE);
        if above {
            (edge.unwrap_or(Length::ZERO) - ROW_GAP).min(-sp(150)) - area.bottom
        } else {
            (edge.unwrap_or(STAFF_HEIGHT) + ROW_GAP).max(STAFF_HEIGHT + sp(120)) - area.top
        }
    });
    if above {
        heights.min().unwrap_or_default()
    } else if shared {
        // Between the staves of a piano they find their height later.
        heights.max().unwrap_or_default()
    } else {
        // All letters stand on the line where Finale has them too.
        let usual = line_by_hand(false) - sp(50);
        heights.max().unwrap_or_default().max(usual)
    }
}

/// Items that nearly touch stand at one height.
fn chains(mut items: Vec<Item>) -> Vec<Vec<Item>> {
    items.sort_by_key(|item| item.from);
    let mut chains: Vec<Vec<Item>> = Vec::new();
    for item in items {
        let last = chains.last_mut().filter(|chain| {
            let end = chain.iter().map(|item| item.to).max();
            end.is_some_and(|end| item.from - end < sp(300))
        });
        match last {
            Some(chain) => chain.push(item),
            None => chains.push(vec![item]),
        }
    }
    chains
}

/// The side that a dynamic, or something in its row, is on.
fn stands_above(score: &Score<'_>, staff: StaffId, placement: Placement) -> bool {
    // Singers read their words below the staff.
    let sung = placement == Placement::Auto && score.context.song.contains_key(&staff);
    placement == Placement::Above || sung
}

/// The row that something on a staff belongs to: marks above the lower staff of
/// a piano go with those below the upper one.
fn row_of(
    score: &Score<'_>,
    system: &System<'_>,
    staff: StaffId,
    placement: Placement,
) -> Option<(usize, bool)> {
    let index = system.staves.iter().position(|other| other.id == staff)?;
    let above = stands_above(score, staff, placement);
    if above && index > 0 && shares_instrument(score, system, index - 1) {
        return Some((index - 1, false));
    }
    Some((index, above))
}

fn row_items(score: &Score<'_>, system: &System<'_>, index: usize, above: bool) -> Vec<Item> {
    let piece = score.context.piece;
    let texts = &score.context.document.styles.texts;
    let belongs =
        |staff, placement| row_of(score, system, staff, placement) == Some((index, above));
    let mut items: Vec<Item> = Vec::new();
    for (place, measure) in system.measures.clone().enumerate() {
        // Nothing in a row may cross a barline.
        let barline = place
            .checked_sub(1)
            .and_then(|before| system.ends.get(before));
        let clear = barline.map_or(sp(-10_000), |&x| x + sp(60));
        let end = system.ends[place] - sp(40);
        for expression in &piece.measures[measure].expressions {
            let Scope::Staff(staff) = expression.scope else {
                continue;
            };
            if expression.hidden
                || !score.shows(expression.id)
                || !belongs(staff, expression.placement)
            {
                continue;
            }
            let element = Some(Element::Mark(expression.id));
            let start = score.context.starts[measure] + expression.at;
            let x = system.x_of(start);
            let mut ink = Ink::default();
            let area = match &expression.kind {
                ExpressionKind::Dynamic { dynamic, words } => {
                    let symbols = dynamic_symbols(*dynamic);
                    let width: Length = symbols
                        .iter()
                        .map(|&symbol| symbol_advance(symbol, 100))
                        .sum();
                    let left = (x + sp(59) - width / 2).min(end - width).max(clear);
                    let mut area = draw_symbols(&mut ink, element, &symbols, left, sp(50));
                    if let Some(words) = words {
                        let line = words::line(words, &texts.expressive);
                        let at = Point {
                            x: area.right + sp(50),
                            y: sp(50),
                        };
                        area = area.union(ink.text(element, &line, at));
                    }
                    area
                }
                ExpressionKind::Expressive(text) => {
                    let line = words::line(text, &texts.expressive);
                    ink.text(element, &line, Point { x, y: sp(50) })
                }
                _ => continue,
            };
            items.push(Item {
                from: area.left,
                to: area.right,
                start,
                ink,
                areas: vec![area],
                by_hand: score.moved(expression.id).and_then(|by| {
                    let own = system.staves.iter().position(|other| other.id == staff)?;
                    Some((by, own, stands_above(score, staff, expression.placement)))
                }),
            });
        }
    }
    items.sort_by_key(|item| (item.start, item.from));
    for number in 1..items.len() {
        let end = items[number - 1].to + sp(60);
        let overlap = end - items[number].from;
        let is_free = [number - 1, number].map(|own| items[own].by_hand.is_none());
        if overlap > Length::ZERO && is_free == [true; 2] {
            items[number].move_right(overlap);
        }
    }
    let words = items.len();
    for placed in &score.context.lines {
        let line = placed.line;
        let grows = match line.kind {
            LineKind::Crescendo => true,
            LineKind::Diminuendo => false,
            _ => continue,
        };
        let Some(stretch) = stretch(score, system, placed) else {
            continue;
        };
        if belongs(stretch.staff, line.placement)
            && let Some(item) = hairpin(score, system, line, grows, &stretch, &items[..words])
        {
            items.push(item);
        }
    }
    items
}

/// The part of a line that is in a system.
struct Stretch {
    staff: StaffId,
    start: Fraction,
    end: Fraction,
    /// Whether it ends with a note instead of before a moment.
    with_note: bool,
    starts_here: bool,
    ends_here: bool,
}

impl Stretch {
    fn segment(&self) -> Segment {
        Segment(u16::from(!self.starts_here))
    }
}

/// How the ends of a line were moved by hand in a system. Where it breaks, it
/// stays level with the nearer of its two ends.
fn ends_by_hand(score: &Score<'_>, line: &Line, stretch: &Stretch) -> [Offset; 2] {
    let of = |segment| ByHand::new(&score.context, Element::Line(line.id, segment), true);
    let whole = of(Segment(0));
    let level = |by: Option<Offset>| {
        by.map(|by| Offset {
            x: Length::ZERO,
            ..by
        })
    };
    let own = (!stretch.starts_here).then(|| of(stretch.segment()));
    let (own_start, own_end) = own.map_or((None, None), |own| (own.start, own.end));
    let start = if stretch.starts_here {
        whole.start
    } else {
        own_start.or(level(whole.end))
    };
    let end = if stretch.ends_here {
        own_end.or(whole.end)
    } else {
        own_end.or(level(whole.start))
    };
    [start, end].map(Option::unwrap_or_default)
}

fn stretch(score: &Score<'_>, system: &System<'_>, placed: &PlacedLine<'_>) -> Option<Stretch> {
    let (from, to) = score.time_range(&system.measures);
    let &PlacedLine {
        line,
        staff,
        start,
        end,
        ..
    } = placed;
    let with_note = matches!(line.end, Anchor::Entry(_));
    let is_past = if with_note { end < from } else { end <= from };
    if start >= to || is_past {
        return None;
    }
    Some(Stretch {
        staff,
        start,
        end,
        with_note,
        starts_here: start >= from,
        ends_here: if with_note { end < to } else { end <= to },
    })
}

impl System<'_> {
    /// Where a moment is, between the beats around it if nothing starts there.
    pub(crate) fn x_of(&self, time: Fraction) -> Length {
        let next = self.columns.partition_point(|&(at, _)| at < time);
        let after = self.columns.get(next).copied();
        if let Some((at, x)) = after
            && at == time
        {
            return x;
        }
        let Some((before, left)) = next
            .checked_sub(1)
            .and_then(|index| self.columns.get(index))
        else {
            return self.music_start;
        };
        let Some((at, right)) = after else {
            return self.ends.last().copied().unwrap_or(*left);
        };
        let part = (time - *before) / (at - *before);
        let thousandths = i32::try_from((part * 1000).floor()).unwrap_or(0);
        *left + (right - *left).scale(thousandths, 1000)
    }

    /// Where a line ends that stops before a moment: at a barline if one is
    /// there.
    fn x_before(&self, score: &Score<'_>, time: Fraction) -> Length {
        let barline = self.measures.clone().zip(&self.ends);
        let mut barline = barline.filter(|(measure, _)| score.context.starts[measure + 1] == time);
        barline
            .next()
            .map_or_else(|| self.x_of(time) - sp(30), |(_, &x)| x - sp(50))
    }

    /// The right edge of the notes that start at a moment.
    pub(crate) fn right_of(&self, staff: StaffId, time: Fraction) -> Length {
        let staff = self.staves.iter().find(|other| other.id == staff);
        let notes = staff
            .map(|staff| staff.notes.as_slice())
            .unwrap_or_default();
        let at = notes.iter().filter(|note| note.start == time);
        at.map(|note| note.x + note.chord.x + note.chord.head_width())
            .max()
            .unwrap_or_else(|| self.x_of(time) + sp(118))
    }
}

fn hairpin(
    score: &Score<'_>,
    system: &System<'_>,
    line: &Line,
    grows: bool,
    stretch: &Stretch,
    words: &[Item],
) -> Option<Item> {
    let engraving = score.context.engraving();
    let gap = sp(45);
    let mut left = if stretch.starts_here {
        system.x_of(stretch.start)
    } else {
        system.music_start - sp(60)
    };
    let mut right = match (stretch.ends_here, stretch.with_note) {
        (true, true) => system.right_of(stretch.staff, stretch.end),
        (true, false) => system.x_before(score, stretch.end),
        (false, _) => system.width - sp(30),
    };
    let element = Element::Line(line.id, stretch.segment());
    for item in words.iter().filter(|item| item.by_hand.is_none()) {
        // A dynamic at either end stands at the tip, not on it.
        if stretch.starts_here && item.start <= stretch.start && item.to + gap > left {
            left = item.to + gap;
        } else if item.start > stretch.start && item.from > left {
            right = right.min(item.from - gap);
        }
    }
    let ends = ends_by_hand(score, line, stretch);
    left += ends[0].x;
    right += ends[1].x;
    let right = right.max(left + sp(120));
    let full = engraving.hairpin_opening;
    // A hairpin that goes on in the next line does not close or open fully.
    let (mut narrow, mut wide) = (Length::ZERO, full);
    let begins = if grows {
        stretch.starts_here
    } else {
        stretch.ends_here
    };
    let finishes = if grows {
        stretch.ends_here
    } else {
        stretch.starts_here
    };
    if !begins {
        narrow = full.scale(2, 5);
    }
    if !finishes {
        wide = full.scale(3, 5);
    }
    let (at_left, at_right) = if grows {
        (narrow, wide)
    } else {
        (wide, narrow)
    };
    // Moved up or down, it leaves the row and is measured from its middle.
    let own = system.staves.iter();
    let own = own.enumerate().find(|(_, own)| own.id == stretch.staff);
    let own = own.filter(|_| ends.iter().any(|end| end.y != Length::ZERO));
    let by_hand = own.map(|(index, _)| {
        let above = stands_above(score, stretch.staff, line.placement);
        (Offset::default(), index, above)
    });
    let heights = by_hand.map_or([Length::ZERO; 2], |_| ends.map(|end| end.y + sp(50)));
    let mut ink = Ink::default();
    let element = Some(element);
    for sign in [-1, 1] {
        ink.line(
            element,
            Point {
                x: left,
                y: heights[0] + at_left / 2 * sign,
            },
            Point {
                x: right,
                y: heights[1] + at_right / 2 * sign,
            },
            engraving.hairpin,
        );
    }
    let parts = 6;
    let areas = (0..parts)
        .map(|part| {
            let at = |part: i32| left + (right - left).scale(part, parts);
            let half = |part: i32| (at_left + (at_right - at_left).scale(part, parts)) / 2;
            let half = half(part).max(half(part + 1)).max(sp(20));
            let middle = heights[0] + (heights[1] - heights[0]).scale(2 * part + 1, 2 * parts);
            Rect::new(at(part), middle - half, at(part + 1), middle + half)
        })
        .collect();
    Some(Item {
        from: left,
        to: right,
        start: stretch.start,
        ink,
        areas,
        by_hand,
    })
}

fn dynamic_symbols(dynamic: Dynamic) -> Vec<char> {
    use smufl::{DYNAMIC_FORTE as F, DYNAMIC_PIANO as P};
    // The font has ready-made pairs with the right space between the letters.
    match dynamic {
        Dynamic::Niente => vec![smufl::DYNAMIC_NIENTE],
        Dynamic::Pppppp => vec![P; 6],
        Dynamic::Ppppp => vec![P; 5],
        Dynamic::Pppp => vec![P; 4],
        Dynamic::Ppp => vec![smufl::DYNAMIC_PPP],
        Dynamic::Pp => vec![smufl::DYNAMIC_PP],
        Dynamic::P => vec![P],
        Dynamic::Mp => vec![smufl::DYNAMIC_MP],
        Dynamic::Mf => vec![smufl::DYNAMIC_MF],
        Dynamic::F => vec![F],
        Dynamic::Ff => vec![smufl::DYNAMIC_FF],
        Dynamic::Fff => vec![smufl::DYNAMIC_FFF],
        Dynamic::Ffff => vec![F; 4],
        Dynamic::Fffff => vec![F; 5],
        Dynamic::Ffffff => vec![F; 6],
        Dynamic::Fp => vec![smufl::DYNAMIC_FP],
        Dynamic::Fz => vec![smufl::DYNAMIC_FZ],
        Dynamic::Sf => vec![smufl::DYNAMIC_SF],
        Dynamic::Sfz => vec![smufl::DYNAMIC_SFZ],
        Dynamic::Sffz => vec![smufl::DYNAMIC_SFFZ],
        Dynamic::Sfp => vec![smufl::DYNAMIC_SFP],
        Dynamic::Sfpp => vec![smufl::DYNAMIC_SFPP],
        Dynamic::Rf => vec![smufl::DYNAMIC_RF],
        Dynamic::Rfz => vec![smufl::DYNAMIC_RFZ],
    }
}

fn draw_symbols(
    ink: &mut Ink,
    element: Option<Element>,
    symbols: &[char],
    mut x: Length,
    y: Length,
) -> Rect {
    let mut area: Option<Rect> = None;
    for &symbol in symbols {
        let own = ink.symbol(element, symbol, Point { x, y }, 100);
        area = Some(area.map_or(own, |area| area.union(own)));
        x += symbol_advance(symbol, 100);
    }
    area.unwrap_or(Rect::new(x, y, x, y))
}

/// Techniques and other texts that stand on their own.
/// A text that is drawn already, for lines that go on from it.
struct DrawnText {
    start: Fraction,
    above: bool,
    right: Length,
    baseline: Length,
}

/// A text beside a staff, with its look, its side and the lines around it.
type Found<'a> = (
    MarkId,
    Fraction,
    &'a Text,
    &'a TextLook,
    Placement,
    &'a [Stroke],
);

/// The area of a text and its lines, from where the text starts.
fn drawing_box(line: &[Run], strokes: &[Stroke]) -> Rect {
    let areas = strokes.iter().map(|stroke| {
        let (from, to, half) = (stroke.from, stroke.to, stroke.thickness / 2);
        Rect::new(
            from.x.min(to.x) - half,
            from.y.min(to.y) - half,
            from.x.max(to.x) + half,
            from.y.max(to.y) + half,
        )
    });
    let text = (!line.is_empty()).then(|| text_box(line));
    let areas = text.into_iter().chain(areas);
    areas.reduce(Rect::union).unwrap_or_else(|| text_box(line))
}

fn draw_strokes(ink: &mut Ink, element: Element, strokes: &[Stroke], at: Point) {
    let place = |offset: Offset| Point {
        x: at.x + offset.x,
        y: at.y + offset.y,
    };
    for stroke in strokes {
        let (from, to) = (place(stroke.from), place(stroke.to));
        ink.line(Some(element), from, to, stroke.thickness);
    }
}

fn draw_staff_texts(
    score: &Score<'_>,
    system: &mut System<'_>,
    index: usize,
    id: StaffId,
) -> Vec<DrawnText> {
    let mut drawn = Vec::new();
    let texts = &score.context.document.styles.texts;
    for measure in system.measures.clone() {
        let own = &score.context.piece.measures[measure];
        let start = score.context.starts[measure];
        let mut found: Vec<Found<'_>> = Vec::new();
        for expression in &own.expressions {
            let look_and_text = match &expression.kind {
                ExpressionKind::Technique(text) => Some((text, &texts.technique)),
                ExpressionKind::TempoChange(text) => Some((text, &texts.expressive)),
                _ => None,
            };
            if let Some((text, look)) = look_and_text
                && expression.scope == Scope::Staff(id)
                && !expression.hidden
                && score.shows(expression.id)
            {
                found.push((
                    expression.id,
                    expression.at,
                    text,
                    look,
                    expression.placement,
                    &[],
                ));
            }
        }
        for text in &own.texts {
            if text.scope == Scope::Staff(id) && score.shows(text.id) {
                found.push((
                    text.id,
                    text.at,
                    &text.text,
                    &texts.technique,
                    text.placement,
                    &text.strokes,
                ));
            }
        }
        for (id, at, text, look, placement, strokes) in found {
            let element = Element::Mark(id);
            let above = placement != Placement::Below;
            let line = words::line(text, look);
            let x = system.x_of(start + at);
            let own = drawing_box(&line, strokes).moved(x, Length::ZERO);
            let staff = &mut system.staves[index];
            let by = score.moved(id);
            let y = match by {
                Some(_) => line_by_hand(above),
                None => rest_on(staff, own, above, sp(50), sp(100)),
            };
            let at_text = Point { x, y };
            let area = staff.ink.text(Some(element), &line, at_text);
            draw_strokes(&mut staff.ink, element, strokes, at_text);
            let by = by.unwrap_or_default();
            staff.block(own.moved(by.x, y + by.y));
            drawn.push(DrawnText {
                start: start + at,
                above,
                right: area.right,
                baseline: y,
            });
        }
    }
    drawn
}

fn draw_octave_lines(score: &Score<'_>, system: &mut System<'_>, index: usize, id: StaffId) {
    let engraving = score.context.engraving();
    for placed in &score.context.lines {
        let line = placed.line;
        let LineKind::Octave(octaves) = line.kind else {
            continue;
        };
        let Some(stretch) = stretch(score, system, placed).filter(|stretch| stretch.staff == id)
        else {
            continue;
        };
        let above = octaves > 0;
        let symbol = match (octaves, stretch.starts_here) {
            (2.., true) => smufl::QUINDICESIMA_ALTA,
            (1, true) => smufl::OTTAVA_ALTA,
            (-1, true) => smufl::OTTAVA_BASSA,
            (..=-2, true) => smufl::QUINDICESIMA_BASSA,
            _ => smufl::OTTAVA,
        };
        let ends = ends_by_hand(score, line, &stretch);
        let is_moved = ends.iter().any(|end| end.y != Length::ZERO);
        let left = if stretch.starts_here {
            system.x_of(stretch.start)
        } else {
            system.music_start - sp(60)
        };
        let right = if !stretch.ends_here {
            system.width - sp(20)
        } else if stretch.with_note {
            system.right_of(id, stretch.end) + sp(20)
        } else if is_moved {
            system.x_of(stretch.end)
        } else {
            let before = system
                .columns
                .iter()
                .rev()
                .find(|(at, _)| *at < stretch.end);
            before.map_or(left, |&(at, _)| system.right_of(id, at) + sp(20))
        };
        let (left, right) = (left + ends[0].x, right + ends[1].x);
        let symbol_area = symbol_box(symbol, 100);
        let hook = sp(110);
        let own = Rect::new(
            left,
            symbol_area.top.min(-hook),
            right.max(left + symbol_area.right),
            symbol_area.bottom.max(Length::ZERO),
        );
        let staff = &mut system.staves[index];
        let y = if is_moved {
            let is_above = match line.placement {
                Placement::Above => true,
                Placement::Below => false,
                Placement::Auto => above,
            };
            line_by_hand(is_above) + ends[0].y
        } else {
            rest_on(staff, own, above, sp(70), sp(100))
        };
        let element = Some(Element::Line(line.id, stretch.segment()));
        staff.ink.symbol(element, symbol, Point { x: left, y }, 100);
        let level = if above { y + symbol_area.top / 2 } else { y };
        let ends = (left + symbol_area.right + sp(40), right);
        dashes(&mut staff.ink, element, ends, level, engraving.octave_line);
        if stretch.ends_here {
            let end = level + if above { hook } else { -hook };
            let x = right - engraving.octave_line / 2;
            let heights = (level.min(end), level.max(end));
            staff
                .ink
                .upright(element, x, heights, engraving.octave_line);
        }
        staff.block(own.moved(Length::ZERO, y));
    }
}

/// Draws trills with their wavy lines, and lines with words.
fn draw_long_marks(
    score: &Score<'_>,
    system: &mut System<'_>,
    index: usize,
    id: StaffId,
    texts: &[DrawnText],
) {
    let thin = score.context.engraving().octave_line;
    let look = &score.context.document.styles.texts.expressive;
    for placed in &score.context.lines {
        let line = placed.line;
        let (text, style, hook) = match &line.kind {
            LineKind::Trill => (None, LineStyle::Wavy, false),
            LineKind::Text { text, style, hook } => (text.as_ref(), *style, *hook),
            _ => continue,
        };
        let Some(stretch) = stretch(score, system, placed).filter(|stretch| stretch.staff == id)
        else {
            continue;
        };
        let above = line.placement != Placement::Below;
        // A line without words of its own goes on from those at its start.
        let mut before = texts.iter();
        let before = before
            .find(|own| own.start == stretch.start && own.above == above)
            .filter(|_| text.is_none() && line.kind != LineKind::Trill && stretch.starts_here);
        let left = if let Some(before) = before {
            before.right + sp(50)
        } else if stretch.starts_here {
            system.x_of(stretch.start)
        } else {
            system.music_start - sp(60)
        };
        let right = match (stretch.ends_here, stretch.with_note) {
            (true, true) => system.right_of(id, stretch.end),
            (true, false) => system.x_before(score, stretch.end),
            (false, _) => system.width - sp(20),
        };
        let ends = ends_by_hand(score, line, &stretch);
        let (left, right) = (left + ends[0].x, right + ends[1].x);
        let is_moved = ends.iter().any(|end| end.y != Length::ZERO);
        // First drawn at height zero, to see how much room it takes.
        let element = Some(Element::Line(line.id, stretch.segment()));
        let mut ink = Ink::default();
        let mut own = Rect::new(left, Length::ZERO, right.max(left), Length::ZERO);
        let mut start = left;
        // The height of the line itself.
        let mut level = Length::ZERO;
        if line.kind == LineKind::Trill {
            if stretch.starts_here {
                let at = Point {
                    x: left,
                    y: Length::ZERO,
                };
                own = own.union(ink.symbol(element, smufl::TRILL, at, 100));
                start = own.left.max(left) + symbol_advance(smufl::TRILL, 100) + sp(10);
            }
            let step = symbol_advance(smufl::WIGGLE_TRILL, 100);
            // The middle of the letters.
            let y = sp(-30);
            while start + step <= right {
                let area = ink.symbol(element, smufl::WIGGLE_TRILL, Point { x: start, y }, 100);
                own = own.union(area);
                start += step;
            }
        } else {
            if let Some(text) = text.filter(|_| stretch.starts_here) {
                let at = Point {
                    x: left,
                    y: Length::ZERO,
                };
                own = own.union(ink.text(element, &words::line(text, look), at));
                start = left + text_box(&words::line(text, look)).right + sp(50);
            }
            let y = if text.is_some() {
                sp(-40)
            } else {
                Length::ZERO
            };
            level = y;
            let slant = if is_moved {
                ends[1].y - ends[0].y
            } else {
                Length::ZERO
            };
            let to = Point {
                x: right,
                y: y + slant,
            };
            let ends = (Point { x: start, y }, to);
            let has_line = style != LineStyle::Hidden && right > start;
            match style {
                LineStyle::Hidden => {}
                _ if !has_line => {}
                LineStyle::Wavy => wave(&mut ink, element, ends.0, ends.1, sp(80)),
                LineStyle::Dashed | LineStyle::Dotted => {
                    dashes(&mut ink, element, (start, right), y, thin);
                }
                LineStyle::Solid => ink.line(element, ends.0, ends.1, thin),
            }
            if hook && has_line && stretch.ends_here {
                let end = to.y + if above { sp(100) } else { sp(-100) };
                let heights = (to.y.min(end), to.y.max(end));
                ink.upright(element, right - thin / 2, heights, thin);
                own = own.union(Rect::new(right - thin, heights.0, right, heights.1));
            }
        }
        let staff = &mut system.staves[index];
        let y = match before {
            _ if is_moved => line_by_hand(above) + ends[0].y - level,
            Some(before) => before.baseline - sp(40),
            None => rest_on(staff, own, above, sp(50), sp(80)),
        };
        staff.ink.append(ink, Length::ZERO, y);
        staff.block(own.moved(Length::ZERO, y));
    }
}

/// A dashed level line that starts and ends with a dash.
pub(crate) fn dashes(
    ink: &mut Ink,
    element: Option<Element>,
    (left, right): (Length, Length),
    y: Length,
    thickness: Length,
) {
    let width = right - left;
    if width < sp(60) {
        return;
    }
    let (dash, gap) = (sp(90), sp(65));
    let gaps = ((width - dash).units() / (dash + gap).units()).max(1);
    let step = (width - dash) / gaps;
    for number in 0..=gaps {
        let x = left + step * number;
        let to = if number == gaps { right } else { x + dash };
        let ends = (Point { x, y }, Point { x: to, y });
        ink.line(element, ends.0, ends.1, thickness);
    }
}

fn draw_pedals(score: &Score<'_>, system: &mut System<'_>, index: usize, id: StaffId) {
    let engraving = score.context.engraving();
    let mut found = Vec::new();
    for placed in &score.context.lines {
        let line = placed.line;
        if let LineKind::Pedal(style) = line.kind
            && let Some(stretch) = stretch(score, system, placed)
            && stretch.staff == id
        {
            found.push((line, style, stretch));
        }
    }
    // All pedal marks of a line stand at one height.
    let own = symbol_box(smufl::PEDAL, 100);
    let mut level = Length::ZERO;
    let mut places = Vec::new();
    for (_, _, stretch) in &found {
        let left = if stretch.starts_here {
            system.x_of(stretch.start) - sp(20)
        } else {
            system.music_start - sp(60)
        };
        let right = match (stretch.ends_here, stretch.with_note) {
            (true, true) => system.right_of(id, stretch.end),
            (true, false) => system.x_before(score, stretch.end),
            (false, _) => system.width,
        };
        let area = Rect::new(left, own.top, right.max(left + own.right), own.bottom);
        level = level.max(rest_on(&system.staves[index], area, false, sp(60), sp(150)));
        places.push((left, right, area));
    }
    for ((line, style, stretch), (left, right, area)) in found.into_iter().zip(places) {
        let element = Some(Element::Line(line.id, stretch.segment()));
        let staff = &mut system.staves[index];
        let mut start = left;
        if style != PedalStyle::Bracket && stretch.starts_here {
            let at = Point { x: left, y: level };
            start = staff.ink.symbol(element, smufl::PEDAL, at, 100).right + sp(40);
        }
        if style == PedalStyle::Symbols {
            if stretch.ends_here {
                let up = symbol_box(smufl::PEDAL_UP, 100);
                let x = (right - up.right).max(start);
                staff
                    .ink
                    .symbol(element, smufl::PEDAL_UP, Point { x, y: level }, 100);
            }
        } else {
            let thin = engraving.octave_line;
            let end = right.max(start + sp(60));
            let ends = (Point { x: start, y: level }, Point { x: end, y: level });
            staff.ink.line(element, ends.0, ends.1, thin);
            let heights = (level - sp(100), level + thin / 2);
            if style == PedalStyle::Bracket && stretch.starts_here {
                staff.ink.upright(element, start + thin / 2, heights, thin);
            }
            if stretch.ends_here {
                staff.ink.upright(element, end - thin / 2, heights, thin);
            }
        }
        staff.block(area.moved(Length::ZERO, level));
    }
}

/// Draws what stands above the first staff for all of them: endings, signs,
/// tempo and rehearsal marks.
pub(crate) fn draw_above_system(score: &Score<'_>, system: &mut System<'_>) {
    if system.staves.is_empty() {
        return;
    }
    draw_endings(score, system);
    let piece = score.context.piece;
    let texts = &score.context.document.styles.texts;
    for (place, measure) in system.measures.clone().enumerate() {
        let own = &piece.measures[measure];
        let left = place
            .checked_sub(1)
            .and_then(|before| system.ends.get(before))
            .copied()
            .unwrap_or(Length::ZERO);
        let right = system.ends[place];
        for navigation in &own.navigation {
            let element = Some(Element::Mark(navigation.id));
            let usual = usual_navigation(navigation.kind);
            let sign = match navigation.kind {
                NavigationKind::Segno => Some(smufl::SEGNO),
                NavigationKind::Coda => Some(smufl::CODA),
                _ => None,
            };
            let staff = &mut system.staves[0];
            if let (Some(sign), None) = (sign, &navigation.text) {
                let own = symbol_box(sign, 100);
                let x = left - own.left;
                let y = rest_on(staff, own.moved(x, Length::ZERO), true, sp(60), sp(120));
                let area = staff.ink.symbol(element, sign, Point { x, y }, 100);
                staff.block(area);
                continue;
            }
            let line = match &navigation.text {
                Some(text) => words::line(text, &texts.navigation),
                None => vec![words::plain(usual, &texts.navigation)],
            };
            let own = text_box(&line);
            let x = if sign.is_some() {
                left
            } else {
                right - own.right
            };
            let y = rest_on(staff, own.moved(x, Length::ZERO), true, sp(60), sp(120));
            let area = staff.ink.text(element, &line, Point { x, y });
            staff.block(area);
        }
        for expression in &own.expressions {
            let is_here = expression.scope == Scope::Piece || is_tempo(&expression.kind);
            if expression.hidden || !is_here || !score.shows(expression.id) {
                continue;
            }
            let Some(above) = staff_below(system, expression.scope) else {
                continue;
            };
            let element = Some(Element::Mark(expression.id));
            let time = score.context.starts[measure] + expression.at;
            let line = match &expression.kind {
                ExpressionKind::Tempo(tempo) => tempo_line(tempo, &texts.tempo),
                ExpressionKind::TempoChange(text) | ExpressionKind::Expressive(text) => {
                    words::line(text, &texts.expressive)
                }
                ExpressionKind::Technique(text) => words::line(text, &texts.technique),
                ExpressionKind::RehearsalMark(_) | ExpressionKind::Dynamic { .. } => continue,
            };
            let signature = system.times.iter().find(|(at, _)| *at == measure);
            let x = match signature {
                Some(&(_, x)) if expression.at == Fraction::ZERO => x,
                _ => system.x_of(time),
            };
            let area = text_box(&line).moved(x, Length::ZERO);
            let is_above =
                expression.scope == Scope::Piece || expression.placement != Placement::Below;
            let staff = &mut system.staves[above];
            let by = score.moved(expression.id);
            let y = match by {
                Some(_) => line_by_hand(is_above),
                None => rest_on(staff, area, true, sp(80), sp(170)),
            };
            let area = staff.ink.text(element, &line, Point { x, y });
            let by = by.unwrap_or_default();
            staff.block(area.moved(by.x, by.y));
        }
        for text in &own.texts {
            if text.scope != Scope::Piece || !score.shows(text.id) {
                continue;
            }
            let line = words::line(&text.text, &texts.technique);
            let x = system.x_of(score.context.starts[measure] + text.at);
            let area = drawing_box(&line, &text.strokes).moved(x, Length::ZERO);
            let staff = &mut system.staves[0];
            let by = score.moved(text.id);
            let y = match by {
                Some(_) => line_by_hand(true),
                None => rest_on(staff, area, true, sp(80), sp(150)),
            };
            let element = Element::Mark(text.id);
            staff.ink.text(Some(element), &line, Point { x, y });
            draw_strokes(&mut staff.ink, element, &text.strokes, Point { x, y });
            let by = by.unwrap_or_default();
            staff.block(area.moved(by.x, y + by.y));
        }
        draw_rehearsal_marks(score, system, measure, left);
    }
}

/// The staff that a tempo or rehearsal mark stands above: the first, or its own.
fn staff_below(system: &System<'_>, scope: Scope) -> Option<usize> {
    match scope {
        Scope::Piece => Some(0),
        Scope::Staff(id) => system.staves.iter().position(|staff| staff.id == id),
    }
}

const fn is_tempo(kind: &ExpressionKind) -> bool {
    matches!(kind, ExpressionKind::Tempo(_))
}

fn draw_rehearsal_marks(score: &Score<'_>, system: &mut System<'_>, measure: usize, left: Length) {
    let measures = &score.context.piece.measures;
    let marks = |index: usize| {
        let expressions = measures[index].expressions.iter();
        expressions.filter(|mark| matches!(mark.kind, ExpressionKind::RehearsalMark(None)))
    };
    for mark in &measures[measure].expressions {
        let ExpressionKind::RehearsalMark(text) = &mark.kind else {
            continue;
        };
        if mark.hidden || !score.shows(mark.id) {
            continue;
        }
        let Some(above) = staff_below(system, mark.scope) else {
            continue;
        };
        let look = &score.context.document.styles.texts.rehearsal_mark;
        let line = if let Some(text) = text {
            words::line(text, look)
        } else {
            let before = (0..measure)
                .map(|index| marks(index).count())
                .sum::<usize>();
            let letter = u32::try_from(before % 26).ok();
            let letter = letter.and_then(|index| char::from_u32('A' as u32 + index));
            let letter = letter.unwrap_or('A').to_string().repeat(before / 26 + 1);
            vec![words::plain(&letter, look)]
        };
        let inner = text_box(&line);
        let pad = sp(50);
        let own = Rect::new(
            inner.left - pad,
            inner.top - pad,
            inner.right + pad,
            inner.bottom + pad,
        );
        let x = left - own.left;
        let staff = &mut system.staves[above];
        let y = rest_on(staff, own.moved(x, Length::ZERO), true, sp(80), sp(150));
        let element = Some(Element::Mark(mark.id));
        staff.ink.text(element, &line, Point { x, y });
        let area = own.moved(x, y);
        frame(&mut staff.ink, element, area, sp(16));
        staff.block(area);
    }
}

/// Draws the four sides of a box.
fn frame(ink: &mut Ink, element: Option<Element>, area: Rect, thickness: Length) {
    let half = thickness / 2;
    for y in [area.top, area.bottom] {
        let from = Point {
            x: area.left - half,
            y,
        };
        let to = Point {
            x: area.right + half,
            y,
        };
        ink.line(element, from, to, thickness);
    }
    for x in [area.left, area.right] {
        ink.upright(element, x, (area.top, area.bottom), thickness);
    }
}

fn usual_navigation(kind: NavigationKind) -> &'static str {
    match kind {
        NavigationKind::Segno => "Segno",
        NavigationKind::Coda => "Coda",
        NavigationKind::ToCoda => "To Coda",
        NavigationKind::Fine => "Fine",
        NavigationKind::DaCapo(Until::End) => "D.C.",
        NavigationKind::DaCapo(Until::Fine) => "D.C. al Fine",
        NavigationKind::DaCapo(Until::Coda) => "D.C. al Coda",
        NavigationKind::DalSegno(Until::End) => "D.S.",
        NavigationKind::DalSegno(Until::Fine) => "D.S. al Fine",
        NavigationKind::DalSegno(Until::Coda) => "D.S. al Coda",
    }
}

fn tempo_line(tempo: &Tempo, look: &TextLook) -> Vec<Run> {
    let mut line = tempo
        .words
        .as_ref()
        .map(|words| words::line(words, look))
        .unwrap_or_default();
    let Some(metronome) = tempo.metronome.filter(|_| tempo.show_metronome) else {
        return line;
    };
    let light = TextLook {
        bold: false,
        ..look.clone()
    };
    let has_words = !line.is_empty();
    if has_words {
        line.push(words::plain(" (", &light));
    }
    line.push(metronome_note(metronome, look.size));
    let speed = f64::from(metronome.millibeats_per_minute) / 1000.0;
    let close = if has_words { ")" } else { "" };
    line.push(words::plain(&format!(" = {speed}{close}"), &light));
    line
}

fn metronome_note(metronome: Metronome, size: Length) -> Run {
    let note = match metronome.unit.value {
        NoteValue::Maxima | NoteValue::Longa | NoteValue::Breve | NoteValue::Whole => {
            smufl::MET_NOTE_WHOLE
        }
        NoteValue::Half => smufl::MET_NOTE_HALF,
        NoteValue::Quarter => smufl::MET_NOTE_QUARTER,
        NoteValue::Eighth => smufl::MET_NOTE_8TH,
        _ => smufl::MET_NOTE_16TH,
    };
    let dots = usize::from(metronome.unit.dots);
    let mut text = note.to_string();
    text.extend(std::iter::repeat_n(smufl::MET_AUGMENTATION_DOT, dots));
    Run {
        font: font_for(note),
        size: words::speed_size(&text, size),
        text,
    }
}

fn draw_endings(score: &Score<'_>, system: &mut System<'_>) {
    let engraving = score.context.engraving();
    let look = &score.context.document.styles.texts.ending;
    let measures = &score.context.piece.measures;
    let mut found = Vec::new();
    let hook = sp(180);
    let mut level = Length::ZERO;
    for (index, measure) in measures.iter().enumerate() {
        let Some(ending) = &measure.ending else {
            continue;
        };
        let end = index + usize::from(ending.measures.max(1));
        if index >= system.measures.end || end <= system.measures.start {
            continue;
        }
        let first = system.measures.start;
        let left = if index > first {
            system.ends[index - first - 1] + sp(20)
        } else {
            system.music_start - sp(100)
        };
        let ends_here = end <= system.measures.end;
        let right = if ends_here {
            system.closes[end - 1 - first]
        } else {
            system.width
        };
        let own = Rect::new(left, Length::ZERO, right, hook);
        let y = rest_on(&system.staves[0], own, true, sp(40), sp(100));
        level = level.min(y);
        found.push((ending, own, index >= first, ends_here));
    }
    for (ending, own, starts_here, ends_here) in found {
        let staff = &mut system.staves[0];
        let element = Some(Element::Mark(ending.id));
        let thin = engraving.ending_line;
        let from = Point {
            x: own.left,
            y: level,
        };
        let to = Point {
            x: own.right,
            y: level,
        };
        staff.ink.line(element, from, to, thin);
        let heights = (level - thin / 2, level + hook);
        if starts_here {
            staff
                .ink
                .upright(element, own.left + thin / 2, heights, thin);
            let line = if let Some(text) = &ending.text {
                words::line(text, look)
            } else {
                let passes: Vec<String> = ending
                    .passes
                    .iter()
                    .map(|pass| format!("{pass}."))
                    .collect();
                vec![words::plain(&passes.join(" "), look)]
            };
            let at = Point {
                x: own.left + sp(60),
                y: level + sp(165),
            };
            staff.ink.text(element, &line, at);
        }
        if ends_here && ending.closed {
            staff
                .ink
                .upright(element, own.right - thin / 2, heights, thin);
        }
        staff.block(own.moved(Length::ZERO, level));
    }
}

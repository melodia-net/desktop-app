//! Marks that belong to notes: ties, slurs, articulations and tuplets.

use std::collections::HashMap;

use melodia_model::{
    Anchor, Articulation, ArticulationKind, Element, Engraving, EntryId, FermataLength, Fraction,
    Length, LineKind, LineStyle, NoteId, Placement, Segment, Tuplet, TupletBracket, TupletNumber,
};
use melodia_text::smufl;

use crate::Point;
use crate::curve::{ByHand, Curve, CurvePart, slur_height};
use crate::ink::{Ink, Rect, sp, symbol_advance, symbol_box, text_box, y_of};
use crate::system::{Placed, Score, StaffDrawing, System};
use crate::{strokes, words};

/// Draws everything that belongs to notes, from the notes outwards.
pub(crate) fn draw(score: &Score<'_>, system: &mut System<'_>) {
    for index in 0..system.staves.len() {
        system.on_staff(index, |system| draw_at_notes(score, system, index));
    }
}

fn draw_at_notes(score: &Score<'_>, system: &mut System<'_>, index: usize) {
    strokes::draw_tremolos(&mut system.staves[index], score.context.engraving());
    strokes::draw_slides(score, system, index);
    draw_ties(score, system, index);
    let is_main =
        |system: &System<'_>, note: usize| !system.staves[index].notes[note].chord.is_extra;
    for note in 0..system.staves[index].notes.len() {
        if !is_main(system, note) {
            continue;
        }
        draw_near_marks(&mut system.staves[index], note);
    }
    draw_tuplets(score, &mut system.staves[index]);
    draw_slurs(score, system, index);
    let is_lowest = index > 0 && index + 1 == system.staves.len();
    for note in 0..system.staves[index].notes.len() {
        if !is_main(system, note) {
            continue;
        }
        draw_far_marks(score, &mut system.staves[index], note, is_lowest);
    }
}

/// Where the head of a note is.
#[derive(Clone, Copy)]
struct HeadPlace {
    left: Length,
    right: Length,
    position: i32,
}

fn draw_ties(score: &Score<'_>, system: &mut System<'_>, index: usize) {
    let engraving = score.context.engraving();
    let end = score.time_range(&system.measures).1;
    let is_excerpt = score.starts_excerpt(system);
    // Those to and from other staves wait until the staves have their places.
    let is_elsewhere = |note: NoteId| {
        let others = system.staves.iter().enumerate();
        let mut others = others.filter(|(other, _)| *other != index);
        others.any(|(_, staff)| head_on(staff, note).is_some())
    };
    let staff = &system.staves[index];
    let mut heads: HashMap<NoteId, HeadPlace> = HashMap::new();
    for note in &staff.notes {
        for head in &note.chord.heads {
            let left = note.x + note.chord.x + head.x;
            heads.insert(
                head.note.id,
                HeadPlace {
                    left,
                    right: left + note.chord.head_width(),
                    position: head.position,
                },
            );
        }
    }
    let mut curves = Vec::new();
    for note in &staff.notes {
        let count = note.chord.heads.len();
        for (number, head) in note.chord.heads.iter().enumerate() {
            let above = tie_side(note, number, count);
            let own = heads[&head.note.id];
            let is_outer = if above {
                number + 1 == count
            } else {
                number == 0
            };
            if let Some(tie) = head.note.tie {
                let above = match tie.placement {
                    Placement::Auto => above,
                    side => side == Placement::Above,
                };
                let target = score.context.ties.get(&head.note.id);
                let after = target.and_then(|target| heads.get(target));
                if after.is_none() && target.is_some_and(|&target| is_elsewhere(target)) {
                    continue;
                }
                let end = match after {
                    Some(target) => target.left,
                    None if tie.let_ring => own.right + sp(220),
                    // A tie to a note on another staff stays open.
                    None if target.is_some() && note.start + note.chord.length >= end => {
                        system.width
                    }
                    None => own.right + sp(220),
                };
                let place = (own.right, end);
                let curve = tie_curve(place, own.position, above, is_outer, after.is_some());
                curves.push((
                    Element::Tie(head.note.id, Segment(0)),
                    curve,
                    after.is_some(),
                ));
            }
            // The second half of a tie from the line before.
            if let Some(&source) = score.context.tied.get(&head.note.id)
                && !heads.contains_key(&source)
                && !is_elsewhere(source)
                && !is_excerpt
            {
                let left = (system.music_start - sp(120)).min(own.left - sp(120));
                let curve = tie_curve((left, own.left), own.position, above, is_outer, true);
                curves.push((Element::Tie(source, Segment(1)), curve, false));
            }
        }
    }
    let staff = &mut system.staves[index];
    for (element, mut curve, is_whole) in curves {
        let part = match element {
            Element::Tie(_, Segment(0)) if is_whole => CurvePart::Whole,
            Element::Tie(_, Segment(0)) => CurvePart::First,
            _ => CurvePart::Last,
        };
        curve.follow(&ByHand::new(&score.context, element, part));
        let outline = curve.outline(engraving.tie_middle, engraving.tie_end);
        staff.ink.fill(Some(element), outline);
        for area in curve.boxes() {
            staff.block(area);
        }
    }
}

/// Whether the tie of a note in a chord is above it: away from the stem for
/// single notes, and to the outside in chords.
pub(crate) fn tie_side(note: &Placed<'_>, number: usize, count: usize) -> bool {
    if let Some(side) = note.chord.side.filter(|_| note.chord.stem.is_some()) {
        return side;
    }
    match count {
        1 => !note.chord.is_up(),
        _ if number * 2 + 1 == count => !note.chord.is_up(),
        _ => number * 2 >= count,
    }
}

fn tie_curve(
    (from, to): (Length, Length),
    position: i32,
    above: bool,
    is_outer: bool,
    reaches: bool,
) -> Curve {
    let sign = if above { -1 } else { 1 };
    // Outer ties start above or below the head, inner ones beside it.
    let (inset, lift) = if is_outer {
        (-sp(15), sp(58))
    } else {
        (sp(12), sp(18))
    };
    let (from, to) = (from + inset, if reaches { to - inset } else { to - sp(20) });
    let to = to.max(from + sp(80));
    let y = y_of(position) + lift * sign;
    let width = to - from;
    let height = (sp(22) + width / 14).min(sp(85));
    let point = |x| Point { x, y };
    let inset = if width < sp(400) { 28 } else { 20 };
    Curve::new(point(from), point(to), height, above, inset)
}

/// Finds a note with its place in its chord.
pub(crate) fn head_on<'s, 'a>(
    staff: &'s StaffDrawing<'a>,
    note: NoteId,
) -> Option<(&'s Placed<'a>, usize)> {
    staff.notes.iter().find_map(|placed| {
        let mut heads = placed.chord.heads.iter();
        let number = heads.position(|head| head.note.id == note)?;
        Some((placed, number))
    })
}

/// The side of a mark that goes near the heads.
fn mark_side(note: &Placed<'_>, placement: Placement) -> bool {
    match placement {
        Placement::Above => true,
        Placement::Below => false,
        Placement::Auto => match note.chord.side {
            Some(side) if note.chord.stem.is_some() => side,
            _ => !note.chord.is_up(),
        },
    }
}

/// Symbols that stay close to the notehead, inside slurs: above and below.
const fn near_symbol(kind: &ArticulationKind) -> Option<(char, char)> {
    Some(match kind {
        ArticulationKind::Staccato => (smufl::STACCATO_ABOVE, smufl::STACCATO_BELOW),
        ArticulationKind::Tenuto => (smufl::TENUTO_ABOVE, smufl::TENUTO_BELOW),
        ArticulationKind::Portato => (smufl::PORTATO_ABOVE, smufl::PORTATO_BELOW),
        ArticulationKind::Staccatissimo => (smufl::STACCATISSIMO_ABOVE, smufl::STACCATISSIMO_BELOW),
        ArticulationKind::Accent => (smufl::ACCENT_ABOVE, smufl::ACCENT_BELOW),
        _ => return None,
    })
}

fn draw_near_marks(staff: &mut StaffDrawing<'_>, index: usize) {
    let note = &staff.notes[index];
    let mut marks: Vec<&Articulation> = note
        .chord
        .entry
        .articulations
        .iter()
        .filter(|mark| near_symbol(&mark.kind).is_some())
        .collect();
    // The dot is nearest, and accents are farthest from the note.
    marks.sort_by_key(|mark| match mark.kind {
        ArticulationKind::Staccato | ArticulationKind::Portato => 0,
        ArticulationKind::Tenuto => 1,
        _ => 2,
    });
    let mut edges = [note.edge(false), note.edge(true)];
    let middle = note.middle();
    let mut drawn = Vec::new();
    for mark in marks {
        let Some((over, under)) = near_symbol(&mark.kind) else {
            continue;
        };
        let above = mark_side(note, mark.placement);
        let sign = if above { -1 } else { 1 };
        let symbol = if above { over } else { under };
        let own = symbol_box(symbol, 100);
        let edge = &mut edges[usize::from(above)];
        let fits = matches!(
            mark.kind,
            ArticulationKind::Staccato | ArticulationKind::Tenuto
        );
        let half = (own.bottom - own.top) / 2;
        let mut centre = if fits {
            // Dots and lines go in the next free space of the staff.
            let mut centre = *edge + sp(50) * sign;
            let into = |y: Length| (y - sp(200)).units();
            let half_space = sp(50).units();
            if (into(centre)).abs() < sp(200).units() {
                // Rounds away from the note to the middle of a space.
                let steps = into(centre) * sign;
                let odd = (steps - half_space).div_euclid(half_space * 2);
                let exact = (steps - half_space).rem_euclid(half_space * 2) < half_space / 8;
                let odd = if exact { odd } else { odd + 1 };
                let steps = (odd * 2 + 1) * half_space * sign;
                centre = sp(200) + Length::from_units(steps);
            }
            centre
        } else {
            *edge + (sp(35) + half) * sign
        };
        if !fits {
            // Everything larger stays outside the staff.
            let outside = sp(200) + (sp(235) + half) * sign;
            centre = if above {
                centre.min(outside)
            } else {
                centre.max(outside)
            };
        }
        let at = Point {
            x: middle - own.width() / 2 - own.left,
            y: centre - (own.top + own.bottom) / 2,
        };
        *edge = centre + half * sign;
        drawn.push((Element::Mark(mark.id), symbol, at));
    }
    let bare = [note.edge(false), note.edge(true)];
    let reach = [0, 1].map(|side| Some(edges[side]).filter(|&edge| edge != bare[side]));
    staff.notes[index].reach = reach;
    for (element, symbol, at) in drawn {
        let area = staff.ink.symbol(Some(element), symbol, at, 100);
        staff.block(area);
    }
}

/// Symbols that stay outside slurs, usually above the staff.
fn far_symbol(kind: &ArticulationKind, above: bool) -> Option<char> {
    let pick = |over, under| Some(if above { over } else { under });
    match kind {
        ArticulationKind::Marcato => pick(smufl::MARCATO_ABOVE, smufl::MARCATO_BELOW),
        ArticulationKind::Fermata(length) => match length {
            FermataLength::Short => pick(smufl::FERMATA_SHORT_ABOVE, smufl::FERMATA_SHORT_BELOW),
            FermataLength::Normal => pick(smufl::FERMATA_ABOVE, smufl::FERMATA_BELOW),
            FermataLength::Long => pick(smufl::FERMATA_LONG_ABOVE, smufl::FERMATA_LONG_BELOW),
        },
        ArticulationKind::Trill => Some(smufl::TRILL),
        ArticulationKind::ShortTrill => Some(smufl::SHORT_TRILL),
        ArticulationKind::Mordent => Some(smufl::MORDENT),
        ArticulationKind::Turn => Some(smufl::TURN),
        ArticulationKind::InvertedTurn => Some(smufl::TURN_INVERTED),
        ArticulationKind::UpBow => Some(smufl::UP_BOW),
        ArticulationKind::DownBow => Some(smufl::DOWN_BOW),
        ArticulationKind::Harmonic => Some(smufl::HARMONIC),
        ArticulationKind::Plus => Some(smufl::PLUCKED_LEFT_HAND),
        ArticulationKind::Symbol(symbol) => Some(*symbol),
        _ => None,
    }
}

/// The order of the marks outside slurs, from the note outwards. Fingerings
/// have their place at [`FINGERINGS`].
const fn far_rank(kind: &ArticulationKind) -> u8 {
    match kind {
        ArticulationKind::Marcato => 0,
        ArticulationKind::Harmonic | ArticulationKind::Plus => 1,
        ArticulationKind::Trill
        | ArticulationKind::ShortTrill
        | ArticulationKind::Mordent
        | ArticulationKind::Turn
        | ArticulationKind::InvertedTurn => 2,
        ArticulationKind::UpBow | ArticulationKind::DownBow => 5,
        ArticulationKind::Fermata(_) => 6,
        _ => 4,
    }
}

const FINGERINGS: u8 = 3;

fn draw_far_mark(staff: &mut StaffDrawing<'_>, middle: Length, mark: &Articulation, above: bool) {
    let Some(symbol) = far_symbol(&mark.kind, above) else {
        return;
    };
    let own = symbol_box(symbol, 100);
    let x = middle - own.width() / 2 - own.left;
    let y = rest_on(staff, own.moved(x, Length::ZERO), above, sp(45), sp(60));
    let element = Some(Element::Mark(mark.id));
    let area = staff.ink.symbol(element, symbol, Point { x, y }, 100);
    staff.block(area);
}

fn draw_far_marks(score: &Score<'_>, staff: &mut StaffDrawing<'_>, index: usize, is_lowest: bool) {
    let entry = staff.notes[index].chord.entry;
    let middle = staff.notes[index].middle();
    let voice = staff.notes[index].chord.side;
    let has_stem = staff.notes[index].chord.stem.is_some();
    let side = |placement, usual| match placement {
        Placement::Above => true,
        Placement::Below => false,
        // The lower of two voices has its marks below.
        Placement::Auto => match voice {
            Some(side) if has_stem => side,
            _ => usual,
        },
    };
    let mut fingerings: Vec<(&Articulation, &String)> = Vec::new();
    let mut marks: Vec<(u8, &Articulation, bool)> = Vec::new();
    for mark in &entry.articulations {
        if let ArticulationKind::Fingering(text) = &mark.kind {
            fingerings.push((mark, text));
            continue;
        }
        let above = side(mark.placement, true);
        let element = Some(Element::Mark(mark.id));
        if matches!(
            mark.kind,
            ArticulationKind::BreathMark | ArticulationKind::Caesura
        ) {
            let symbol = if mark.kind == ArticulationKind::Caesura {
                smufl::CAESURA
            } else {
                smufl::BREATH_MARK
            };
            let next = staff.notes.get(index + 1).map(|next| next.x);
            let x = next.map_or(middle + sp(250), |next| {
                next - symbol_advance(symbol, 100) - sp(60)
            });
            let at = Point { x, y: sp(0) };
            let area = staff.ink.symbol(element, symbol, at, 100);
            staff.block(area);
            continue;
        }
        marks.push((far_rank(&mark.kind), mark, above));
    }
    marks.sort_by_key(|&(rank, ..)| rank);
    let (inner, outer) = marks.split_at(marks.partition_point(|&(rank, ..)| rank < FINGERINGS));
    for &(_, mark, above) in inner {
        draw_far_mark(staff, middle, mark, above);
    }
    // The first fingering of a chord is for its top note.
    let above_all = |(mark, _): &(&Articulation, &String)| side(mark.placement, !is_lowest);
    fingerings.sort_by_key(|item| !above_all(item));
    let split = fingerings.iter().filter(|item| above_all(item)).count();
    let (over, under) = fingerings.split_at(split);
    let order = over
        .iter()
        .rev()
        .map(|item| (item, true))
        .chain(under.iter().map(|item| (item, false)));
    for (&(mark, text), above) in order {
        let look = &score.context.document.styles.texts.fingering;
        let run = [words::plain(text, look)];
        let own = text_box(&run);
        let x = middle - (own.left + own.right) / 2;
        let y = rest_on(staff, own.moved(x, Length::ZERO), above, sp(30), sp(50));
        let at = Point { x, y };
        let area = staff.ink.text(Some(Element::Mark(mark.id)), &run, at);
        staff.block(area);
    }
    for &(_, mark, above) in outer {
        draw_far_mark(staff, middle, mark, above);
    }
}

/// The height that a box, given for height zero, needs to stand outside
/// everything on a staff.
pub(crate) fn rest_on(
    staff: &StaffDrawing<'_>,
    own: Rect,
    above: bool,
    gap: Length,
    from_staff: Length,
) -> Length {
    let near = staff
        .profile(above)
        .edge(own.left - sp(15), own.right + sp(15));
    if above {
        let edge = near.map_or(-from_staff, |near| (near - gap).min(-from_staff));
        edge - own.bottom
    } else {
        let limit = sp(400) + from_staff;
        let edge = near.map_or(limit, |near| (near + gap).max(limit));
        edge - own.top
    }
}

fn draw_tuplets(score: &Score<'_>, staff: &mut StaffDrawing<'_>) {
    for first in 0..staff.notes.len() {
        let note = &staff.notes[first];
        // A beam between staves has its own numbers.
        if note.chord.is_extra || (note.chord.beamed && note.chord.stem_waits) {
            continue;
        }
        let mut ratio = Fraction::WHOLE;
        let mut found: Vec<(Tuplet, usize, usize)> = Vec::new();
        for (number, tuplet) in note.chord.entry.tuplets.iter().enumerate() {
            let end = note.chord.at + tuplet.real_length() * ratio;
            ratio = ratio * tuplet.ratio();
            let member = |other: &Placed<'_>| {
                other.measure == note.measure
                    && other.chord.layer == note.chord.layer
                    && other.chord.at >= note.chord.at
                    && other.chord.at < end
            };
            let last = (first..staff.notes.len())
                .take_while(|&index| member(&staff.notes[index]))
                .last()
                .unwrap_or(first);
            found.push((*tuplet, number, last));
        }
        // Inner ones are nearer to the notes.
        for (tuplet, number, last) in found.into_iter().rev() {
            draw_tuplet(score, staff, (first, last), &tuplet, number);
        }
    }
}

fn draw_tuplet(
    score: &Score<'_>,
    staff: &mut StaffDrawing<'_>,
    (first, last): (usize, usize),
    tuplet: &Tuplet,
    number: usize,
) {
    let engraving = score.context.engraving();
    let notes = &staff.notes[first..=last];
    let beam = notes[0].beam;
    let beamed = beam.is_some() && notes.iter().all(|note| note.beam == beam);
    let shows_bracket = match tuplet.bracket {
        TupletBracket::Auto => !beamed,
        TupletBracket::Shown => true,
        TupletBracket::Hidden => false,
    };
    let above = match tuplet.placement {
        Placement::Above => true,
        Placement::Below => false,
        Placement::Auto => {
            // On the side of the stems, where the beam is.
            let sounding = || notes.iter().filter(|note| !note.chord.heads.is_empty());
            let ups = sounding().filter(|note| note.chord.is_up()).count();
            notes[0].chord.side.unwrap_or(ups * 2 >= sounding().count())
        }
    };
    let element = Element::Tuplet(notes[0].chord.entry.id, u8::try_from(number).unwrap_or(0));
    let symbols = tuplet_symbols(tuplet);
    let size = TUPLET_SIZE;
    let width: Length = symbols
        .iter()
        .map(|&symbol| symbol_advance(symbol, size))
        .sum();
    let height = symbol_box(smufl::nth(smufl::TUPLET_0, 3), size);
    let stem_x = |note: &Placed<'_>| {
        let stem = note.chord.stem.filter(|stem| stem.up == above);
        stem.map_or_else(|| note.middle(), |stem| note.x + note.chord.x + stem.x)
    };
    let (Some(start), Some(end)) = (notes.first(), notes.last()) else {
        return;
    };
    let sign = if above { -1 } else { 1 };
    if !shows_bracket {
        if symbols.is_empty() {
            return;
        }
        let middle = (stem_x(start) + stem_x(end)) / 2;
        let own = Rect::new(-width / 2, height.top, width / 2, height.bottom);
        let y = rest_on(
            staff,
            own.moved(middle, Length::ZERO),
            above,
            sp(30),
            sp(35),
        );
        draw_number(staff, element, &symbols, middle - width / 2, y, size);
        return;
    }
    let left = start.x + start.chord.x - sp(10);
    let right = end.x + end.chord.x + end.chord.head_width() + sp(10);
    // The bracket follows the notes, but only gently.
    let slant = (end.edge(above) - start.edge(above)).scale(1, 2);
    let most = (right - left) / 6;
    let slant = slant.min(most).max(-most);
    let gap = sp(45);
    let line = |x: Length| slant.scale((x - left).units(), (right - left).units().max(1));
    let mut base = if above { sp(-60) } else { sp(460) };
    let parts = 12;
    for part in 0..parts {
        let at = |part| left + (right - left).scale(part, parts);
        let (from, to) = (at(part), at(part + 1));
        if let Some(edge) = staff.profile(above).edge(from, to) {
            let needed = edge + gap * sign - line((from + to) / 2);
            base = if above {
                base.min(needed)
            } else {
                base.max(needed)
            };
        }
    }
    let hook = sp(70);
    // The hooks point towards the notes, and the line is beyond them.
    let level = base + (hook - gap) * sign;
    let point = |x: Length| Point {
        x,
        y: level + line(x),
    };
    let thickness = engraving.tuplet_bracket;
    let middle = (left + right) / 2;
    let hole = if symbols.is_empty() {
        Length::ZERO
    } else {
        width / 2 + sp(35)
    };
    for x in [left, right] {
        let end = point(x);
        let heights = (end.y - (hook * sign), end.y + thickness / 2 * sign);
        let heights = (heights.0.min(heights.1), heights.0.max(heights.1));
        let inside = if x == left {
            thickness / 2
        } else {
            -thickness / 2
        };
        staff
            .ink
            .upright(Some(element), x + inside, heights, thickness);
    }
    if right - left > hole * 2 + sp(40) {
        staff
            .ink
            .line(Some(element), point(left), point(middle - hole), thickness);
        staff
            .ink
            .line(Some(element), point(middle + hole), point(right), thickness);
    }
    let half = (height.bottom - height.top) / 2;
    let centre = point(middle).y;
    let y = centre + half - height.bottom;
    draw_number(staff, element, &symbols, middle - width / 2, y, size);
    let heights = [point(left).y, point(right).y];
    staff.block(Rect::new(
        left,
        heights[0].min(heights[1]) - thickness,
        right,
        heights[0].max(heights[1]) + thickness,
    ));
}

/// The size of the numbers of tuplets.
pub(crate) const TUPLET_SIZE: u16 = 78;

/// The digits that a tuplet shows.
pub(crate) fn tuplet_symbols(tuplet: &Tuplet) -> Vec<char> {
    let mut symbols: Vec<char> = Vec::new();
    let mut digits = |count: u16| {
        let text = count.to_string();
        let digits = text.chars().filter_map(|digit| digit.to_digit(10));
        symbols.extend(digits.map(|digit| smufl::nth(smufl::TUPLET_0, digit)));
    };
    match tuplet.number {
        TupletNumber::Hidden => {}
        TupletNumber::Count => digits(tuplet.count),
        TupletNumber::Ratio => {
            digits(tuplet.count);
            symbols.push(smufl::TUPLET_COLON);
            let text = tuplet.normal_count.to_string();
            let digits = text.chars().filter_map(|digit| digit.to_digit(10));
            symbols.extend(digits.map(|digit| smufl::nth(smufl::TUPLET_0, digit)));
        }
    }
    symbols
}

fn draw_number(
    staff: &mut StaffDrawing<'_>,
    element: Element,
    symbols: &[char],
    mut x: Length,
    y: Length,
    size: u16,
) {
    for &symbol in symbols {
        let area = staff
            .ink
            .symbol(Some(element), symbol, Point { x, y }, size);
        staff.block(area);
        x += symbol_advance(symbol, size);
    }
}

/// Where a slur meets a note.
#[derive(Clone, Copy)]
pub(crate) struct SlurEnd {
    pub(crate) note: usize,
    pub(crate) grace: Option<usize>,
}

fn draw_slurs(score: &Score<'_>, system: &mut System<'_>, index: usize) {
    let staff = &system.staves[index];
    let mut places: HashMap<EntryId, SlurEnd> = HashMap::new();
    for (note, placed) in staff.notes.iter().enumerate() {
        places.insert(placed.chord.entry.id, SlurEnd { note, grace: None });
        for (grace, chord) in placed.chord.graces.iter().enumerate() {
            let grace = Some(grace);
            places.insert(chord.entry.id, SlurEnd { note, grace });
        }
    }
    let range = score.time_range(&system.measures);
    let mut slurs = Vec::new();
    for placed in &score.context.lines {
        let line = placed.line;
        let LineKind::Slur(style) = line.kind else {
            continue;
        };
        let (Anchor::Entry(from), Anchor::Entry(to)) = (line.start, line.end) else {
            continue;
        };
        let (start, end) = (placed.start, placed.end);
        if start >= range.1 || end < range.0 {
            continue;
        }
        let shown = [from, to].map(|entry| score.context.shown.get(&entry).copied());
        let (first, last) = (
            shown[0].unwrap_or(placed.staff),
            shown[1].unwrap_or(placed.end_staff),
        );
        // A slur between two staves waits for their places, but the parts of
        // one that is split are on the staff of their end.
        let own = match (start >= range.0, end < range.1) {
            (true, true) if first != last => continue,
            (false, true) => last,
            _ => first,
        };
        if own != staff.id {
            continue;
        }
        let ends = (places.get(&from).copied(), places.get(&to).copied());
        // Without its notes, where only slashes are shown, a slur goes too.
        if (start >= range.0 && ends.0.is_none()) || (end < range.1 && ends.1.is_none()) {
            continue;
        }
        slurs.push((line, style, ends, end - start));
    }
    // Short slurs go inside long ones.
    slurs.sort_by_key(|&(_, _, _, length)| length);
    // How many slurs start or end at a note already, on one side.
    let mut met: HashMap<(EntryId, bool, bool), i32> = HashMap::new();
    for (line, style, ends, _) in slurs {
        let (from, to) = ends;
        let last = system.staves[index].notes.len().saturating_sub(1);
        let covered = from.map_or(0, |end| end.note)..=to.map_or(last, |end| end.note);
        let above = match line.placement {
            Placement::Above => true,
            Placement::Below => false,
            Placement::Auto => slur_side(&system.staves[index], covered, from),
        };
        let segment = u16::from(from.is_none());
        let element = Element::Line(line.id, Segment(segment));
        let nested =
            [(line.start, from, true), (line.end, to, false)].map(|(anchor, end, first)| {
                let (Anchor::Entry(entry), Some(_)) = (anchor, end) else {
                    return 0;
                };
                let count = met.entry((entry, first, above)).or_default();
                *count += 1;
                *count - 1
            });
        let look = (element, style);
        draw_slur(score, system, index, (from, to), above, nested, look);
    }
}

/// Slurs are on the side of the noteheads, and above when stems differ.
fn slur_side(
    staff: &StaffDrawing<'_>,
    covered: std::ops::RangeInclusive<usize>,
    from: Option<SlurEnd>,
) -> bool {
    if from.is_some_and(|from| from.grace.is_some()) {
        return false;
    }
    let layer = from.and_then(|from| staff.notes.get(from.note));
    let layer = layer.map(|note| note.chord.layer);
    let notes = || {
        let notes = staff.notes.get(covered.clone()).unwrap_or_default();
        notes.iter().filter(|note| {
            !note.chord.heads.is_empty() && layer.is_none_or(|layer| note.chord.layer == layer)
        })
    };
    let sides: Vec<bool> = notes().filter_map(|note| note.chord.side).collect();
    if let Some(&side) = sides.first()
        && sides.iter().all(|&other| other == side)
    {
        return side;
    }
    !notes().all(|note| note.chord.is_up())
}

fn draw_slur(
    score: &Score<'_>,
    system: &mut System<'_>,
    index: usize,
    (from, to): (Option<SlurEnd>, Option<SlurEnd>),
    above: bool,
    nested: [i32; 2],
    (element, style): (Element, LineStyle),
) {
    let engraving = score.context.engraving();
    let sign = if above { -1 } else { 1 };
    let staff = &system.staves[index];
    let meet = |end: SlurEnd, is_start: bool| {
        let mut point = slur_point(staff, end, is_start, above);
        // It leaves room for shorter ones that meet the same note.
        point.y += sp(45) * (nested[usize::from(!is_start)] * sign);
        point
    };
    let (mut start, mut end) = match (from, to) {
        (Some(from), Some(to)) => (meet(from, true), meet(to, false)),
        (Some(from), None) => {
            let start = meet(from, true);
            let x = system.width - sp(30);
            (start, open_end(staff, start, x, above))
        }
        (None, Some(to)) => {
            let end = meet(to, false);
            let x = (system.music_start - sp(130)).min(end.x - sp(200));
            (open_end(staff, end, x, above), end)
        }
        (None, None) => {
            let y = sp(200) + sp(350) * sign;
            let start = Point {
                x: system.music_start - sp(130),
                y,
            };
            let end = Point {
                x: system.width - sp(30),
                y,
            };
            (start, end)
        }
    };
    let part = match (from, to) {
        (Some(_), Some(_)) => CurvePart::Whole,
        (Some(_), None) => CurvePart::First,
        (None, None) => CurvePart::Middle,
        (None, Some(_)) => CurvePart::Last,
    };
    let by_hand = ByHand::new(&score.context, element, part);
    let width = (end.x - start.x).max(sp(100));
    // A steep slur looks torn off: bring the inner end outwards.
    let steepest = width.scale(3, 5) + sp(120);
    let fall = (end.y - start.y) * sign;
    if fall > steepest {
        start.y += (fall - steepest) * sign;
    } else if -fall > steepest {
        end.y += (-fall - steepest) * sign;
    }
    start = start.moved(by_hand.start.unwrap_or_default());
    end = end.moved(by_hand.end.unwrap_or_default());
    let width = (end.x - start.x).max(sp(100));
    let mut height = slur_height(width);
    if from.is_some_and(|end| end.grace.is_some()) {
        height = height.min(sp(80));
    }
    let inset = if width < sp(800) { 25 } else { 18 };
    let mut curve = Curve::new(start, end, height, above, inset);
    let most = sp(90) + width / 4;
    if by_hand.is_shaped() {
        curve.shape(&by_hand);
    } else {
        curve.clear(staff.profile(above), above, sp(25), most);
    }
    let staff = &mut system.staves[index];
    if style == LineStyle::Hidden {
        return;
    }
    ink_slur(&mut staff.ink, &curve, element, style, engraving);
    for area in curve.boxes() {
        staff.block(area);
    }
}

/// Draws the shape of a slur.
pub(crate) fn ink_slur(
    ink: &mut Ink,
    curve: &Curve,
    element: Element,
    style: LineStyle,
    engraving: &Engraving,
) {
    match style {
        LineStyle::Hidden => {}
        LineStyle::Solid | LineStyle::Wavy => {
            let outline = curve.outline(engraving.slur_middle, engraving.slur_end);
            ink.fill(Some(element), outline);
        }
        LineStyle::Dashed | LineStyle::Dotted => {
            for (from, to) in curve.dashes(style == LineStyle::Dotted) {
                ink.line(Some(element), from, to, engraving.slur_end * 2);
            }
        }
    }
}

fn open_end(staff: &StaffDrawing<'_>, known: Point, x: Length, above: bool) -> Point {
    let sign = if above { -1 } else { 1 };
    let near = staff.profile(above).edge(x - sp(100), x + sp(50));
    let y = known.y + sp(60) * sign;
    let y = near.map_or(y, |near| {
        let clear = near + sp(60) * sign;
        if above { y.min(clear) } else { y.max(clear) }
    });
    Point { x, y }
}

pub(crate) fn slur_point(
    staff: &StaffDrawing<'_>,
    end: SlurEnd,
    is_start: bool,
    above: bool,
) -> Point {
    let sign = if above { -1 } else { 1 };
    let note = &staff.notes[end.note];
    if let Some(grace) = end.grace.and_then(|grace| note.chord.graces.get(grace)) {
        let half = sp(50).scale(i32::from(grace.size), 100);
        let position = if above {
            grace.highest()
        } else {
            grace.lowest()
        };
        let y = if above {
            grace.stem.map_or(y_of(position) - half, |stem| stem.tip)
        } else {
            y_of(position) + half
        };
        return Point {
            x: note.x + grace.x + grace.head_width() / 2,
            y: y + sp(25) * sign,
        };
    }
    let stem = note.chord.stem.filter(|stem| stem.up == above);
    let head = note.head_edge(above);
    let mut x = note.middle();
    let mut y = head + sp(35) * sign;
    if let Some(stem) = stem {
        let stem_x = note.x + note.chord.x + stem.x;
        x = stem_x + if is_start { sp(10) } else { -sp(10) };
        y = stem.tip + sp(35) * sign;
        // Beside a free stem there is room lower down.
        if note.beam.is_none() && note.chord.entry.duration.value.flags() == 0 {
            y = stem.tip - (stem.tip - head).scale(1, 4);
            x = stem_x + if is_start { sp(35) } else { -sp(35) };
            return Point { x, y };
        }
    }
    if let Some(edge) = note.reach[usize::from(above)] {
        y = edge + sp(30) * sign;
    }
    Point { x, y }
}

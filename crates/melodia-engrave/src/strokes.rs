//! Strokes between and before notes: tremolos, rolled chords, slides and wavy
//! lines.

use melodia_model::{
    ArpeggioDirection, ArticulationKind, Element, Engraving, Fraction, Length, LineKind, LineStyle,
    MarkId, Segment, Tremolo,
};
use melodia_text::smufl;

use crate::bar::PlacedLine;
use crate::chord::Chord;
use crate::directions::dashes;
use crate::ink::{Ink, Rect, sp, symbol_box, y_of};
use crate::page::Size;
use crate::system::{Placed, Score, StaffDrawing, System};
use crate::{PathStep, Point};

const ROLL_GAP: Length = sp(30);
const ROLL_WIDTH: Length = sp(50);

/// The mark that rolls a chord, or that says not to.
#[derive(Clone, Copy)]
struct Roll {
    id: MarkId,
    /// None for all notes at once.
    direction: Option<ArpeggioDirection>,
    joins_below: bool,
}

fn roll(chord: &Chord<'_>) -> Option<Roll> {
    if chord.heads.is_empty() || chord.is_hidden {
        return None;
    }
    let mut marks = chord.entry.articulations.iter();
    marks.find_map(|mark| {
        let direction = match mark.kind {
            ArticulationKind::Arpeggio(direction) => Some(direction),
            ArticulationKind::NonArpeggio => None,
            _ => return None,
        };
        Some(Roll {
            id: mark.id,
            direction,
            joins_below: mark.joins_below,
        })
    })
}

/// The room for the wavy line of a rolled chord, before everything else in the
/// chord.
pub(crate) fn roll_box(chord: &Chord<'_>, others: &[Rect]) -> Option<Rect> {
    roll(chord)?;
    let left = others.iter().map(|other| other.left).min()?;
    let half = sp(75);
    let (top, bottom) = (y_of(chord.highest()) - half, y_of(chord.lowest()) + half);
    let right = left - ROLL_GAP;
    Some(Rect::new(right - ROLL_WIDTH, top, right, bottom))
}

/// Draws the lines of rolled chords. Each staff has its own, unless the roll
/// goes on over the staves of an instrument.
/// Only on staves of one size.
pub(crate) fn draw_rolls(score: &Score<'_>, system: &mut System<'_>, size: Size) {
    let engraving = score.context.engraving();
    let piece = score.context.piece;
    let mut found: Vec<(usize, &Placed<'_>, Roll, Rect)> = Vec::new();
    let own = |(_, staff): &(usize, &StaffDrawing<'_>)| staff.size() == size;
    for (index, staff) in system.staves.iter().enumerate().filter(own) {
        for note in &staff.notes {
            let boxes = note.chord.boxes(engraving);
            if let Some(mark) = roll(&note.chord)
                && let Some(left) = boxes.iter().map(|own| own.left).min()
            {
                // Its own room is the first of the boxes.
                let half = sp(75);
                let area = Rect::new(
                    note.x + left,
                    staff.top + y_of(note.chord.highest()) - half,
                    note.x + left + ROLL_WIDTH,
                    staff.top + y_of(note.chord.lowest()) + half,
                );
                found.push((index, note, mark, area));
            }
        }
    }
    found.sort_by_key(|(index, note, _, _)| (note.start, *index));
    let mut joined: Vec<(usize, Fraction, Roll, Rect)> = Vec::new();
    for (index, note, mark, area) in found {
        let instrument = |index: usize| {
            let own = piece.instrument_of(system.staves[index].id);
            own.map(|own| own.id)
        };
        if let Some((last, start, known, whole)) = joined.last_mut()
            && *start == note.start
            && known.joins_below
            && known.direction == mark.direction
            && instrument(*last) == instrument(index)
        {
            *whole = Rect::new(
                whole.left.min(area.left),
                whole.top.min(area.top),
                whole.left.min(area.left) + ROLL_WIDTH,
                whole.bottom.max(area.bottom),
            );
            (*last, *known) = (
                index,
                Roll {
                    id: known.id,
                    ..mark
                },
            );
            continue;
        }
        joined.push((index, note.start, mark, area));
    }
    for (_, _, Roll { id, direction, .. }, area) in joined {
        let element = Some(Element::Mark(id));
        let ink = &mut system.ink;
        let x = (area.left + area.right) / 2;
        let Some(direction) = direction else {
            // A bracket: all notes at once.
            let thin = engraving.stem;
            ink.upright(element, x, (area.top, area.bottom), thin);
            for y in [area.top + thin / 2, area.bottom - thin / 2] {
                let ends = (Point { x, y }, Point { x: area.right, y });
                ink.line(element, ends.0, ends.1, thin);
            }
            continue;
        };
        let (mut top, mut bottom) = (area.top, area.bottom);
        let head = match direction {
            ArpeggioDirection::Unmarked => None,
            ArpeggioDirection::Up => Some((smufl::ARROWHEAD_UP, top)),
            ArpeggioDirection::Down => Some((smufl::ARROWHEAD_DOWN, bottom)),
        };
        if let Some((symbol, y)) = head {
            let own = symbol_box(symbol, 80);
            let at = Point {
                x: x - (own.left + own.right) / 2,
                y: if direction == ArpeggioDirection::Up {
                    top = y + own.bottom - own.top - sp(10);
                    y - own.top
                } else {
                    bottom = y - (own.bottom - own.top) + sp(10);
                    y - own.bottom
                },
            };
            ink.symbol(element, symbol, at, 80);
        }
        wave(
            ink,
            element,
            Point { x, y: bottom },
            Point { x, y: top },
            sp(100),
        );
    }
}

/// Fills a wavy line whose waves have about this length.
pub(crate) fn wave(
    ink: &mut Ink,
    element: Option<Element>,
    from: Point,
    to: Point,
    period: Length,
) {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let square = |length: Length| i64::from(length.units()).pow(2).unsigned_abs();
    let length = (square(dx) + square(dy)).isqrt();
    let Ok(length) = i32::try_from(length) else {
        return;
    };
    if length == 0 {
        return;
    }
    // Every half wave goes from one side to the other.
    let halves = (length / (period / 2).units()).max(2);
    // A place along the line, in thousandths of a half wave, and beside it.
    let place = |along: i32, beside: Length| {
        let (total, across) = (halves * 1000, beside.units());
        Point {
            x: from.x + dx.scale(along, total) - dy.scale(across, length),
            y: from.y + dy.scale(along, total) + dx.scale(across, length),
        }
    };
    let height = period.scale(20, 100);
    let side = |half: i32| if half % 2 == 0 { height } else { -height };
    // The second edge is moved along the line and a little beside it, which
    // makes every other stroke thick, as if drawn with a broad pen.
    let (shift, thin) = (120, period.scale(12, 100));
    let mut steps = vec![PathStep::Move(place(0, side(0)))];
    for half in 0..halves {
        steps.push(PathStep::Curve(
            place(half * 1000 + 364, side(half)),
            place(half * 1000 + 636, side(half + 1)),
            place(half * 1000 + 1000, side(half + 1)),
        ));
    }
    steps.push(PathStep::Line(place(
        halves * 1000 + shift,
        side(halves) + thin,
    )));
    for half in (0..halves).rev() {
        steps.push(PathStep::Curve(
            place(half * 1000 + 636 + shift, side(half + 1) + thin),
            place(half * 1000 + 364 + shift, side(half) + thin),
            place(half * 1000 + shift, side(half) + thin),
        ));
    }
    ink.fill(element, steps);
}

/// Draws the beams of tremolos between two notes.
pub(crate) fn draw_tremolos(staff: &mut StaffDrawing<'_>, engraving: &Engraving) {
    let mut bars: Vec<(Element, Point, Point, i32)> = Vec::new();
    for (index, note) in staff.notes.iter().enumerate() {
        let Some(Tremolo::WithNext(count)) = note.chord.entry.tremolo else {
            continue;
        };
        let mut later = staff.notes[index + 1..].iter();
        let Some(next) =
            later.find(|other| other.chord.layer == note.chord.layer && other.start > note.start)
        else {
            continue;
        };
        let element = Element::Beam(note.chord.entry.id);
        let step = engraving.beam + engraving.beam_gap;
        let count = i32::from(count);
        let flags = i32::from(note.chord.entry.duration.value.flags());
        let (left, right, inwards, first) = match (note.chord.stem, next.chord.stem) {
            (Some(own), Some(other)) if own.up == other.up => {
                let end = |note: &Placed<'_>, stem: crate::chord::ChordStem, by: Length| Point {
                    x: note.x + note.chord.x + stem.x + by,
                    y: stem.tip,
                };
                let first = if note.beam.is_some() { flags } else { 0 };
                let gap = sp(35);
                let inwards = if own.up { 1 } else { -1 };
                (end(note, own, gap), end(next, other, -gap), inwards, first)
            }
            _ => {
                let middle = |note: &Placed<'_>| {
                    (y_of(note.chord.highest()) + y_of(note.chord.lowest())) / 2
                };
                let (from, to) = (middle(note), middle(next));
                let centre = (from + to) / 2;
                let slant = ((to - from) / 4).max(sp(-50)).min(sp(50));
                let up = step * count / 2;
                let width = note.chord.head_width();
                let left = Point {
                    x: note.x + note.chord.x + width + sp(50),
                    y: centre - slant - up,
                };
                let right = Point {
                    x: next.x + next.chord.x - sp(50),
                    y: centre + slant - up,
                };
                (left, right, 1, 0)
            }
        };
        for level in first..first + count {
            let down = step * level * inwards;
            let moved = |point: Point| Point {
                x: point.x,
                y: point.y + down,
            };
            bars.push((element, moved(left), moved(right), inwards));
        }
    }
    for (element, left, right, inwards) in bars {
        let thickness = engraving.beam * inwards;
        let corner = |point: Point, down: Length| Point {
            x: point.x,
            y: point.y + down,
        };
        staff.ink.fill(
            Some(element),
            vec![
                PathStep::Move(left),
                PathStep::Line(right),
                PathStep::Line(corner(right, thickness)),
                PathStep::Line(corner(left, thickness)),
            ],
        );
        let (top, bottom) = (left.y.min(right.y), left.y.max(right.y));
        staff.block(Rect::new(
            left.x,
            top.min(top + thickness),
            right.x,
            bottom.max(bottom + thickness),
        ));
    }
}

/// Draws the slides that start on a staff.
pub(crate) fn draw_slides(score: &Score<'_>, system: &mut System<'_>, index: usize) {
    let engraving = score.context.engraving();
    let id = system.staves[index].id;
    let (from, to) = score.time_range(&system.measures);
    for placed in &score.context.lines {
        let &PlacedLine {
            line, staff, start, ..
        } = placed;
        let LineKind::Glissando(style) = line.kind else {
            continue;
        };
        if staff != id || placed.end_staff != id || start < from || start >= to {
            continue;
        }
        let notes = &system.staves[index].notes;
        let find = |anchor| {
            let melodia_model::Anchor::Entry(entry) = anchor else {
                return None;
            };
            let note = notes.iter().find(|note| note.chord.entry.id == entry)?;
            let head = note.chord.heads.last()?;
            Some((note, y_of(head.position)))
        };
        let Some((first, y)) = find(line.start) else {
            continue;
        };
        let after = |note: &Placed<'_>| {
            let dots = note.chord.dots.iter().map(|dot| dot.at.x + sp(40)).max();
            let own = note.chord.head_width();
            note.x + note.chord.x + dots.unwrap_or(own).max(own) + sp(35)
        };
        let left = Point { x: after(first), y };
        let right = match find(line.end) {
            Some((second, y)) => {
                let boxes = second.chord.boxes(engraving);
                let edge = boxes.iter().map(|own| own.left).min();
                let x = second.x + edge.unwrap_or(Length::ZERO) - sp(35);
                Point { x, y }
            }
            None => Point {
                x: system.width - sp(20),
                y,
            },
        };
        if right.x <= left.x {
            continue;
        }
        let element = Some(Element::Line(line.id, Segment(0)));
        let ink = &mut system.staves[index].ink;
        match style {
            LineStyle::Hidden => {}
            LineStyle::Wavy => wave(ink, element, left, right, sp(80)),
            LineStyle::Dashed | LineStyle::Dotted if left.y == right.y => {
                dashes(
                    ink,
                    element,
                    (left.x, right.x),
                    left.y,
                    engraving.octave_line,
                );
            }
            _ => ink.line(element, left, right, engraving.octave_line),
        }
        system.staves[index].block(Rect::new(
            left.x,
            left.y.min(right.y),
            right.x,
            left.y.max(right.y),
        ));
    }
}

//! Beams and chords that reach from one staff to another.

use melodia_model::{
    Anchor, Element, Engraving, EntryId, Handle, Length, LineKind, Placement, Segment, StaffId,
};
use melodia_text::smufl;

use crate::Point;
use crate::bar::{Crossing, Member};
use crate::beam::{self, Slope};
use crate::chord::{Chord, ChordStem};
use crate::curve::{ByHand, Curve, CurvePart, slur_height};
use crate::ink::{Ink, Rect, sp, symbol_advance, symbol_box, y_of};
use crate::marks::{self, SlurEnd};
use crate::page::Size;
use crate::system::{Score, StaffDrawing, System, draw_bars};

/// The shortest stem to a beam between two staves.
const SHORTEST: Length = sp(275);

/// A chord, or a part of one, with its place in the system.
#[derive(Clone, Copy)]
struct Part {
    /// Its staff among those of the system, and its place there.
    staff: usize,
    note: usize,
    x: Length,
    top: Length,
    stem: ChordStem,
    stem_x: Length,
    /// The heights of the outer noteheads.
    highest: Length,
    lowest: Length,
}

impl Part {
    fn find(
        score: &Score<'_>,
        system: &System<'_>,
        measure: usize,
        member: Member,
    ) -> Option<Self> {
        let all = &score.context.staves;
        let id = *all.get(member.staff)?;
        let staff = system.staves.iter().position(|staff| staff.id == id)?;
        let own = &system.staves[staff];
        let first = own.notes.partition_point(|note| note.measure < measure);
        let note = own.notes.get(first + member.chord)?;
        let stem = note.chord.stem?;
        Some(Self {
            staff,
            note: first + member.chord,
            x: note.x,
            top: own.top,
            stem,
            stem_x: note.x + note.chord.x + stem.x,
            highest: own.top + y_of(note.chord.highest()),
            lowest: own.top + y_of(note.chord.lowest()),
        })
    }

    /// The height of the notehead at the free end of the stem.
    const fn near(&self) -> Length {
        if self.stem.up {
            self.highest
        } else {
            self.lowest
        }
    }
}

/// The parts of each chord, from the staff where the stem starts to the staff
/// where it ends. What is on a hidden staff is left out.
fn parts_of(
    score: &Score<'_>,
    system: &System<'_>,
    measure: usize,
    crossing: &Crossing,
) -> Vec<Vec<Part>> {
    let find = |&member: &Member| Part::find(score, system, measure, member);
    let parts = |members: &Vec<Member>| {
        let mut parts: Vec<Part> = members.iter().filter_map(find).collect();
        if parts.first().is_some_and(|part| part.stem.up) {
            parts.reverse();
        }
        parts
    };
    let chords = crossing.chords.iter().map(parts);
    chords.filter(|parts| !parts.is_empty()).collect()
}

/// The distance that beams between a staff and the one above need.
pub(crate) fn room(score: &Score<'_>, system: &System<'_>, index: usize) -> Length {
    let mut most = Length::ZERO;
    for measure in system.measures.clone() {
        for crossing in &score.bar(measure).crossings {
            let parts = parts_of(score, system, measure, crossing);
            let on = |staff: usize, up: bool| {
                let all = parts.iter().flatten();
                all.filter(move |part| part.staff == staff && part.stem.up == up)
                    .map(|part| part.near() - part.top)
            };
            let above = on(index - 1, false).max();
            let below = on(index, true).min();
            if let (Some(above), Some(below)) = (above, below)
                && crossing.is_beam
            {
                most = most.max(above - below + SHORTEST * 2);
            }
        }
    }
    most
}

/// Draws the stems and beams between staves, once those have their places.
/// Only those that start on staves of one size.
pub(crate) fn draw(score: &Score<'_>, system: &mut System<'_>, size: Size) {
    let engraving = score.context.engraving();
    for measure in system.measures.clone() {
        for crossing in &score.bar(measure).crossings {
            let parts = parts_of(score, system, measure, crossing);
            let first = parts.first().and_then(|chord| chord.first());
            if first.is_none_or(|part| system.staves[part.staff].size() != size) {
                continue;
            }
            let mut ink = Ink::default();
            if crossing.is_beam {
                draw_beam(score, system, &parts, &mut ink);
            }
            for chord in &parts {
                for pair in chord.windows(2) {
                    let (from, to) = (pair[0], pair[1]);
                    let entry = system.staves[from.staff].notes[from.note].chord.entry.id;
                    let at = |part: Part, y| Point {
                        x: part.stem_x,
                        y: part.top + y,
                    };
                    ink.line(
                        Some(Element::Stem(entry)),
                        at(from, from.stem.base),
                        at(to, to.stem.base),
                        engraving.stem,
                    );
                }
            }
            system.ink.append(ink, Length::ZERO, Length::ZERO);
        }
    }
    draw_slurs(score, system, size);
    draw_ties(score, system, size);
}

fn draw_beam(score: &Score<'_>, system: &mut System<'_>, parts: &[Vec<Part>], ink: &mut Ink) {
    let engraving = score.context.engraving();
    let tips: Vec<Part> = parts
        .iter()
        .filter_map(|chord| chord.last().copied())
        .collect();
    let chords: Vec<Chord<'_>> = tips
        .iter()
        .map(|tip| system.staves[tip.staff].notes[tip.note].chord.clone())
        .collect();
    let size = chords.first().map_or(100, |chord| chord.size);
    let stems: Vec<beam::Stem> = tips
        .iter()
        .zip(&chords)
        .map(|(tip, chord)| beam::Stem {
            x: tip.stem_x,
            note: tip.near(),
            beams: chord.entry.duration.value.flags(),
        })
        .collect();
    let up = tips.iter().any(|tip| tip.stem.up);
    let is_between = up && tips.iter().any(|tip| !tip.stem.up);
    let stack = |beams: u8| {
        let more = i32::from(beams.saturating_sub(1));
        engraving.beam + (engraving.beam + engraving.beam_gap) * more
    };
    let mut slope = if is_between {
        let most = stems.iter().map(|stem| stem.beams).max().unwrap_or(1);
        between(&stems, &tips, stack(most), engraving)
    } else {
        beam::place_on(&stems, up, (size, false), engraving)
    };
    if let Some(first) = chords.first() {
        let element = Element::Beam(first.entry.id);
        slope.follow(|handle| score.context.by_hand(element, handle));
    }
    let entries: Vec<&Chord<'_>> = chords.iter().collect();
    let areas = if stems.len() > 1 {
        draw_bars(&stems, &entries, (slope, up), engraving, ink)
    } else {
        Vec::new()
    };
    for ((tip, stem), mut chord) in tips.iter().zip(&stems).zip(chords.iter().cloned()) {
        let mut end = slope.at(stem.x);
        if tip.stem.up != up {
            // It comes from the other side and goes through all its beams.
            end += stack(stem.beams);
        }
        let own = ChordStem {
            tip: end - tip.top,
            ..tip.stem
        };
        chord.stem = Some(own);
        let end = score
            .context
            .by_hand(Element::Stem(chord.entry.id), Handle::End);
        if let (Some(stem), Some(by)) = (&mut chord.stem, end) {
            stem.tip += by.y;
        }
        let mut stem_ink = Ink::default();
        chord.draw_late_stem(engraving, tip.x, &mut stem_ink);
        ink.append(stem_ink, Length::ZERO, tip.top);
        let note = &mut system.staves[tip.staff].notes[tip.note];
        note.chord.stem = Some(own);
    }
    draw_tuplets(&tips, &chords, &areas, up, ink);
    for part in &tips {
        let staff = &mut system.staves[part.staff];
        for area in &areas {
            staff.block(area.moved(Length::ZERO, -staff.top));
        }
    }
}

/// Draws the numbers of tuplets on the outer side of a beam.
fn draw_tuplets(tips: &[Part], chords: &[Chord<'_>], areas: &[Rect], up: bool, ink: &mut Ink) {
    for (first, chord) in chords.iter().enumerate() {
        for (number, tuplet) in chord.entry.tuplets.iter().enumerate() {
            let end = chord.at + tuplet.real_length();
            let last = chords.partition_point(|other| other.at < end) - 1;
            let symbols = marks::tuplet_symbols(tuplet);
            let widths = symbols
                .iter()
                .map(|&symbol| symbol_advance(symbol, marks::TUPLET_SIZE));
            let width: Length = widths.sum();
            let middle = (tips[first].stem_x + tips[last].stem_x) / 2;
            let near = areas
                .iter()
                .filter(|area| area.left <= middle + width / 2 && area.right >= middle - width / 2);
            let digit = symbol_box(smufl::nth(smufl::TUPLET_0, 3), marks::TUPLET_SIZE);
            let y = if up {
                near.map(|area| area.top).min().unwrap_or_default() - sp(40) - digit.bottom
            } else {
                near.map(|area| area.bottom).max().unwrap_or_default() + sp(40) - digit.top
            };
            let number = u8::try_from(number).unwrap_or(0);
            let element = Some(Element::Tuplet(chord.entry.id, number));
            let mut x = middle - width / 2;
            for symbol in symbols {
                ink.symbol(element, symbol, Point { x, y }, marks::TUPLET_SIZE);
                x += symbol_advance(symbol, marks::TUPLET_SIZE);
            }
        }
    }
}

/// Draws the slurs that start on one staff and end on another.
fn draw_slurs(score: &Score<'_>, system: &mut System<'_>, size: Size) {
    let context = &score.context;
    let engraving = context.engraving();
    let range = score.time_range(&system.measures);
    for placed in &context.lines {
        let line = placed.line;
        let (LineKind::Slur(style), Anchor::Entry(from), Anchor::Entry(to)) =
            (line.kind.clone(), line.start, line.end)
        else {
            continue;
        };
        let first = context.shown.get(&from).unwrap_or(&placed.staff);
        let last = context.shown.get(&to).unwrap_or(&placed.end_staff);
        if first == last || placed.start < range.0 || placed.end >= range.1 {
            continue;
        }
        let find = |staff: StaffId, entry: EntryId| {
            let staff = system.staves.iter().find(|own| own.id == staff)?;
            staff.notes.iter().enumerate().find_map(|(note, own)| {
                let graces = &own.chord.graces;
                let grace = graces.iter().position(|grace| grace.entry.id == entry);
                let found = grace.is_some() || own.chord.entry.id == entry;
                found.then_some((staff, SlurEnd { note, grace }))
            })
        };
        let (Some(start), Some(end)) = (find(*first, from), find(*last, to)) else {
            continue;
        };
        if start.0.size() != size {
            continue;
        }
        let above = match line.placement {
            Placement::Above => true,
            Placement::Below => false,
            Placement::Auto => !end.0.notes[end.1.note].chord.is_up(),
        };
        let point = |(staff, end): (&StaffDrawing<'_>, SlurEnd), is_start: bool| {
            let point = marks::slur_point(staff, end, is_start, above);
            Point {
                y: point.y + staff.top,
                ..point
            }
        };
        let element = Element::Line(line.id, Segment(0));
        let by_hand = ByHand::new(context, element, CurvePart::Whole);
        let start = point(start, true).moved(by_hand.start.unwrap_or_default());
        let end = point(end, false).moved(by_hand.end.unwrap_or_default());
        let height = slur_height((end.x - start.x).max(sp(100)));
        let mut curve = Curve::new(start, end, height, above, 25);
        curve.shape(&by_hand);
        marks::ink_slur(&mut system.ink, &curve, element, style, engraving);
    }
}

/// Draws the ties from one staff to another.
fn draw_ties(score: &Score<'_>, system: &mut System<'_>, size: Size) {
    let engraving = score.context.engraving();
    let mut curves = Vec::new();
    for (index, staff) in system.staves.iter().enumerate() {
        for note in staff.notes.iter().filter(|_| staff.size() == size) {
            for (number, head) in note.chord.heads.iter().enumerate() {
                let target = score.context.ties.get(&head.note.id);
                let (Some(tie), Some(&target)) = (head.note.tie, target) else {
                    continue;
                };
                if marks::head_on(staff, target).is_some() {
                    continue;
                }
                let others = system.staves.iter().enumerate();
                let mut others = others.filter(|(other, _)| *other != index);
                let found = others.find_map(|(_, other)| {
                    let (place, number) = marks::head_on(other, target)?;
                    Some((other, place, place.chord.heads.get(number)?))
                });
                let Some((other, after, last)) = found else {
                    continue;
                };
                let above = match tie.placement {
                    Placement::Auto => marks::tie_side(note, number, note.chord.heads.len()),
                    side => side == Placement::Above,
                };
                let gap = sp(20);
                let start = Point {
                    x: note.x + note.chord.x + head.x + note.chord.head_width() + gap,
                    y: staff.top + y_of(head.position),
                };
                let end = Point {
                    x: after.x + after.chord.x + last.x - gap,
                    y: other.top + y_of(last.position),
                };
                let height = slur_height((end.x - start.x).max(sp(100))) * 2 / 3;
                let element = Element::Tie(head.note.id, Segment(0));
                let mut curve = Curve::new(start, end, height, above, 25);
                curve.follow(&ByHand::new(&score.context, element, CurvePart::Whole));
                curves.push((element, curve));
            }
        }
    }
    for (element, curve) in curves {
        let outline = curve.outline(engraving.tie_middle, engraving.tie_end);
        system.ink.fill(Some(element), outline);
    }
}

/// The place of a beam that has stems from both sides, half-way between the
/// notes.
fn between(stems: &[beam::Stem], tips: &[Part], stack: Length, engraving: &Engraving) -> Slope {
    let (Some(first), Some(last)) = (stems.first(), stems.last()) else {
        return Slope {
            left: Length::ZERO,
            right: Length::ZERO,
            from: Length::ZERO,
            to: Length::ZERO,
        };
    };
    // Notes that go once from one staff to the other take the beam along.
    let turns = tips
        .windows(2)
        .filter(|pair| pair[0].stem.up != pair[1].stem.up)
        .count();
    let step = sp(25);
    let rise = if turns == 1 {
        let most = engraving.beam_max_rise.min((last.x - first.x) / 4);
        ((last.note - first.note) / 8).max(-most).min(most)
    } else {
        Length::ZERO
    };
    let quarters = rise.units() / step.units();
    let place = |slant: Length| {
        let mut slope = Slope {
            left: Length::ZERO,
            right: slant,
            from: first.x,
            to: last.x,
        };
        // How far down notes from above and how far up notes from below let it.
        let side = |up: bool| {
            let own = stems
                .iter()
                .zip(tips)
                .filter(move |(_, tip)| tip.stem.up == up);
            own.map(move |(stem, _)| stem.note - slope.at(stem.x))
        };
        let above = side(false).max().unwrap_or_default();
        let below = side(true).min().unwrap_or_default();
        let middle = (above + below - stack) / 2;
        slope.left += middle;
        slope.right += middle;
        (below - above, slope)
    };
    for quarter in (0..=quarters.abs()).rev() {
        let (room, slope) = place(step * quarter * quarters.signum());
        if quarter == 0 || room >= SHORTEST * 2 {
            return slope;
        }
    }
    place(Length::ZERO).1
}

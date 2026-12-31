//! Finds what was moved by hand in the score or a part.

use std::collections::BTreeSet;

use melodia_model::{Document, Element, Fraction, LayoutId, MarkId, Scope, StaffId};

use crate::{Region, find, region::Span};

/// Where something is in the music: its piece, its measure, the moment there,
/// and its staff if it belongs to one.
type Home = (usize, usize, Fraction, Option<StaffId>);

/// Everything that was moved in a layout itself: in a region, or anywhere.
/// What a part takes over from the score is not among it.
#[must_use]
pub fn moved(document: &Document, layout: LayoutId, region: Option<&Region>) -> BTreeSet<Element> {
    let Some(layout) = document.layout(layout) else {
        return BTreeSet::new();
    };
    let all = layout.adjustments.iter().map(|(element, ..)| element);
    let Some(region) = region else {
        return all.collect();
    };
    let Ok(span) = region.find(document) else {
        return BTreeSet::new();
    };
    // Several handles of one thing count once.
    let all: BTreeSet<Element> = all.collect();
    let is_in = |element: &Element| home(document, *element).is_some_and(|home| holds(&span, home));
    all.into_iter().filter(is_in).collect()
}

fn holds(span: &Span, (piece, measure, at, staff): Home) -> bool {
    piece == span.piece
        && staff.is_none_or(|staff| span.staves.contains(&staff))
        && span.from <= (measure, at)
        && (measure, at) < span.to
}

fn home(document: &Document, element: Element) -> Option<Home> {
    let of_entry = |id| {
        let place = find::place_of(document, id).ok()?;
        let (piece, measure) = find::measure(document, place.measure).ok()?;
        Some((piece, measure, place.at, Some(place.staff)))
    };
    match element {
        Element::Entry(id)
        | Element::Stem(id)
        | Element::Beam(id)
        | Element::Tuplet(id, _)
        | Element::Lyric(id, _) => of_entry(id),
        Element::Note(id) | Element::Accidental(id) | Element::Dots(id) | Element::Tie(id, _) => {
            of_entry(find::entry_of(document, id)?)
        }
        Element::Mark(id) => {
            mark(document, id).or_else(|| of_entry(find::entry_with(document, id)?))
        }
        Element::Line(id, _) => {
            let mut pieces = document.pieces.iter().enumerate();
            pieces.find_map(|(index, piece)| {
                let line = piece.lines.iter().find(|line| line.id == id)?;
                let (staff, (measure, at)) = find::anchor(piece, &line.start)?;
                Some((index, measure, at, Some(staff)))
            })
        }
        Element::Signature(staff, id) => {
            let (piece, measure) = find::measure(document, id).ok()?;
            Some((piece, measure, Fraction::ZERO, Some(staff)))
        }
        Element::MeasureNumber(id) => {
            let (piece, measure) = find::measure(document, id).ok()?;
            Some((piece, measure, Fraction::ZERO, None))
        }
        Element::InstrumentName(_) | Element::Group(_) => None,
    }
}

/// A mark that a measure holds.
fn mark(document: &Document, id: MarkId) -> Option<Home> {
    let staff_of = |scope| match scope {
        Scope::Staff(staff) => Some(staff),
        _ => None,
    };
    document.pieces.iter().enumerate().find_map(|(piece, own)| {
        own.measures
            .iter()
            .enumerate()
            .find_map(|(index, measure)| {
                let marks = measure.expressions.iter();
                let marks = marks.map(|own| (own.id, own.at, staff_of(own.scope)));
                let chords = measure.chords.iter();
                let chords = chords.map(|own| (own.id, own.at, Some(own.staff)));
                let texts = measure.texts.iter();
                let texts = texts.map(|own| (own.id, own.at, staff_of(own.scope)));
                let signs = measure.navigation.iter().map(|own| own.id);
                let signs = signs.chain(measure.ending.as_ref().map(|own| own.id));
                let signs = signs.map(|id| (id, Fraction::ZERO, None));
                let mut all = marks.chain(chords).chain(texts).chain(signs);
                let (_, at, staff) = all.find(|own| own.0 == id)?;
                Some((piece, index, at, staff))
            })
    })
}

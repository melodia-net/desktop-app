//! Which part of a score goes into a file: pages, lines of music or the measures
//! that are selected.

use egui::Ui;
use melodia_edit::Region;
use melodia_engrave::{Cropped, Excerpt, Page, excerpt, lines_of, stacked};
use melodia_model::{Document, Fraction, LayoutId, Length, MeasureId, PieceId, StaffId};
use serde::{Deserialize, Serialize};

use crate::{choice::Choice, recipe::lay_out, text::Text};

/// White around lines of music.
const MARGIN: Length = Length::from_mm(1);
/// White between the lines of one picture, besides the margins.
const GAP: Length = Length::from_mm(4);

/// A part of a score. It stays what it is while a file is made of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Part {
    /// All pages, however many there are.
    Whole,
    /// Pages, counted from 0.
    Pages(Vec<usize>),
    /// Each line of music by itself, without the texts of the pages.
    Lines,
    Measures(Measures),
}

/// Whole measures, and what to show at their edges. Like an [`Excerpt`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Measures {
    piece: PieceId,
    first: MeasureId,
    last: MeasureId,
    /// None for all that the layout shows.
    staves: Vec<StaffId>,
    time: bool,
    barline: bool,
    names: bool,
    numbers: bool,
}

impl Measures {
    /// Whether they are still in the score.
    pub(crate) fn are_in(&self, document: &Document) -> bool {
        let piece = document.piece(self.piece);
        piece.is_some_and(|piece| {
            piece.measure_index(self.first).is_some() && piece.measure_index(self.last).is_some()
        })
    }

    fn excerpt(&self) -> Excerpt {
        Excerpt {
            piece: self.piece,
            first: self.first,
            last: self.last,
            staves: self.staves.clone(),
            time: self.time,
            barline: self.barline,
            names: self.names,
            numbers: self.numbers,
        }
    }
}

impl Part {
    /// The lines of music, unless it is made of pages.
    pub(crate) fn lines(&self, document: &Document, layout: LayoutId) -> Option<Vec<Cropped>> {
        let layout = document.layout(layout)?;
        match self {
            Self::Whole | Self::Pages(_) => None,
            Self::Lines => Some(lines_of(document, layout, MARGIN)),
            Self::Measures(asked) => Some(excerpt(document, layout, &asked.excerpt(), MARGIN)),
        }
    }

    /// The pages, each with its place among all, or the lines as one page.
    pub(crate) fn pages(&self, document: &Document, layout: LayoutId) -> Vec<(usize, Page)> {
        if matches!(self, Self::Lines | Self::Measures(_)) {
            let lines = self.lines(document, layout).unwrap_or_default();
            return stacked(lines, GAP)
                .map(|page| (0, page))
                .into_iter()
                .collect();
        }
        let pages = lay_out(document, layout).into_iter().enumerate();
        let is_chosen = |index: &usize| match self {
            Self::Pages(chosen) => chosen.contains(index),
            _ => true,
        };
        pages.filter(|(index, _)| is_chosen(index)).collect()
    }

    /// What tells a file with this part from one of the whole score, such as
    /// "m5-8".
    pub(crate) fn mark(&self, document: &Document) -> Option<String> {
        let Self::Measures(measures) = self else {
            return None;
        };
        let piece = document.piece(measures.piece)?;
        let numbers = piece.measure_numbers();
        let number = |id| *numbers.get(piece.measure_index(id)?)?;
        let first = number(measures.first);
        let last = number(measures.last);
        Some(match (first.or(last)?, last.or(first)?) {
            (first, last) if first == last => format!("m{first}"),
            (first, last) => format!("m{first}-{last}"),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Pages,
    Lines,
    Measures,
}

/// The place in a dialog where someone chooses a part. It keeps the choice for
/// the next time.
#[derive(Clone, Debug, Default)]
pub(crate) struct PartChoice {
    kind: Kind,
    pages: Choice,
    time: bool,
    barline: bool,
    names: bool,
    numbers: bool,
}

impl PartChoice {
    pub(crate) fn lines() -> Self {
        Self {
            kind: Kind::Lines,
            ..Self::default()
        }
    }

    /// Shows the choices, with single lines only where `lines` is set.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        text: &Text,
        count: usize,
        selected: Option<&Measures>,
        lines: bool,
    ) {
        if self.kind == Kind::Measures && selected.is_none() {
            self.kind = Kind::Pages;
        }
        ui.radio_value(&mut self.kind, Kind::Pages, text.get("part-pages"));
        if self.kind == Kind::Pages {
            ui.indent("part-pages", |ui| self.pages.show(ui, text, count));
        }
        if lines {
            ui.radio_value(&mut self.kind, Kind::Lines, text.get("part-lines"));
        }
        ui.add_enabled_ui(selected.is_some(), |ui| {
            ui.radio_value(&mut self.kind, Kind::Measures, text.get("part-measures"))
                .on_disabled_hover_text(text.get("part-measures-hint"));
        });
        if self.kind == Kind::Measures {
            ui.indent("part-measures", |ui| {
                ui.checkbox(&mut self.time, text.get("part-time"));
                ui.checkbox(&mut self.barline, text.get("part-barline"));
                ui.checkbox(&mut self.names, text.get("part-names"));
                ui.checkbox(&mut self.numbers, text.get("part-numbers"));
            });
        }
    }

    /// The chosen part. Nothing if someone typed pages that are not there.
    pub(crate) fn part(
        &self,
        current: usize,
        count: usize,
        selected: Option<Measures>,
    ) -> Option<Part> {
        Some(match self.kind {
            Kind::Pages if self.pages.is_all() => Part::Whole,
            Kind::Pages => Part::Pages(self.pages.pages(current, count)?),
            Kind::Lines => Part::Lines,
            Kind::Measures => Part::Measures(Measures {
                time: self.time,
                barline: self.barline,
                names: self.names,
                numbers: self.numbers,
                ..selected?
            }),
        })
    }
}

/// The measures of a region, with nothing extra at their edges. Whoever
/// selected only a part of a measure gets all of it.
pub(crate) fn measures_of(document: &Document, region: &Region) -> Option<Measures> {
    let (first, _) = region.from;
    let (last, until) = region.to;
    let mut pieces = document.pieces.iter();
    let piece = pieces.find(|piece| piece.measure_index(first).is_some())?;
    let (from, to) = (piece.measure_index(first)?, piece.measure_index(last)?);
    // A region can end where the next measure starts.
    let to = if until == Fraction::ZERO && to > from {
        to - 1
    } else {
        to
    };
    let is_all = region.staves.len() == piece.staves.len();
    Some(Measures {
        piece: piece.id,
        first,
        last: piece.measures.get(to)?.id,
        // All staves are those that the layout shows.
        staves: if is_all {
            Vec::new()
        } else {
            region.staves.clone()
        },
        time: false,
        barline: false,
        names: false,
        numbers: false,
    })
}

#[cfg(test)]
mod tests {
    use melodia_model::Clef;

    use super::*;

    #[test]
    fn a_region_becomes_whole_measures() {
        let document = Document::with_instrument("", &[Clef::TREBLE, Clef::BASS], 9);
        let piece = &document.pieces[0];
        let staves: Vec<_> = piece.staves.iter().map(|staff| staff.id).collect();
        let id = |index: usize| piece.measures[index].id;
        let marked = |staves: &[_], from, to| {
            let staves = staves.to_vec();
            let excerpt = measures_of(&document, &Region { staves, from, to }).unwrap();
            let count = excerpt.staves.len();
            (Part::Measures(excerpt).mark(&document).unwrap(), count)
        };
        let half = Fraction::new(1, 2);
        let whole = marked(&staves, (id(4), Fraction::ZERO), (id(8), Fraction::ZERO));
        assert_eq!(whole, ("m5-8".to_owned(), 0));
        let part = marked(&staves[1..], (id(4), half), (id(4), Fraction::WHOLE));
        assert_eq!(part, ("m5".to_owned(), 1));
    }
}

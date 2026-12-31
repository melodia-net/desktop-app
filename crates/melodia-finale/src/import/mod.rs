//! Turns what the helper program found into a Melodia document.

mod marks;
mod measures;
mod music;
mod options;
mod pages;
mod staves;
mod symbols;
mod text;

use std::collections::HashMap;

use melodia_model::{
    Adjustments, Clef, Document, EntryId, Fraction, Ids, Layout, Length, MarkId, MeasureId, Offset,
    Piece, StaffId, Styles, Surroundings,
};

use crate::exchange::{self, Score};
use crate::{Import, Loss, Report, Version};

/// Finale counts note values in 1/4096 of a whole note.
const EDU_PER_WHOLE: i64 = 4096;

/// What all steps of an import share.
struct Importer<'a> {
    score: &'a Score,
    ids: Ids,
    report: Report,
    /// What was moved by hand in the score.
    adjustments: Adjustments,
    /// What was moved by hand in a linked part, by Finale's number of the part.
    in_parts: HashMap<i64, Adjustments>,
    clefs: Vec<ImportedClef>,
    /// Finale's number of each measure, with its place in the piece.
    places: HashMap<i64, usize>,
    measures: Vec<MeasurePlace>,
    staves: HashMap<i64, StaffId>,
    entries: HashMap<i64, EntryId>,
    only_in_score: Vec<MarkId>,
    only_in_parts: Vec<MarkId>,
    /// Marks that single layouts hide, by Finale's number of the layout.
    hidden_in: HashMap<i64, Vec<MarkId>>,
    usual: music::Usual,
}

#[derive(Clone, Copy)]
struct ImportedClef {
    clef: Clef,
    /// Finale has clefs that count but are not drawn.
    blank: bool,
}

struct MeasurePlace {
    id: MeasureId,
    /// Empty time at its start that is left out.
    skipped: Fraction,
}

pub(crate) fn import(score: &Score) -> Import {
    let [major, minor] = score.source.modified.version;
    let mut ids = Ids::default();
    let layout = ids.next();
    let mut piece = Piece::new(ids.next());
    let mut importer = Importer {
        score,
        report: Report {
            saved_by: (major > 0).then_some(Version { major, minor }),
            losses: std::collections::BTreeMap::default(),
            problems: score
                .messages
                .iter()
                .map(|message| message.text.clone())
                .collect(),
        },
        adjustments: Adjustments::default(),
        in_parts: HashMap::new(),
        clefs: Vec::new(),
        places: HashMap::new(),
        measures: Vec::new(),
        staves: HashMap::new(),
        entries: HashMap::new(),
        only_in_score: Vec::new(),
        only_in_parts: Vec::new(),
        hidden_in: HashMap::new(),
        usual: music::Usual::new(score),
        ids,
    };
    let mut styles = Styles::default();
    if let Some(font) = text::smufl_font(&score.options.music_font) {
        font.clone_into(&mut styles.music_font);
    }
    options::apply(&score.options, &score.number_regions, &mut styles);

    importer.clefs();
    importer.measures(&mut piece);
    importer.staves(&mut piece);
    importer.music(&mut piece);
    importer.staff_styles(&mut piece, &mut styles);
    importer.marks(&mut piece);
    importer.lines(&mut piece);
    let left_out = &score.left_out;
    for (loss, count) in [
        (Loss::Adjustment, left_out.adjustments),
        (Loss::Picture, left_out.pictures),
        (Loss::Ossia, left_out.ossias),
    ] {
        if count > 0 {
            importer.report.losses.insert(loss, count);
        }
    }
    piece.info = importer.info();
    let layouts = importer.layouts(&mut piece, Layout::new(layout, "Score"));

    Import {
        document: Document {
            ids: importer.ids,
            pieces: vec![piece],
            styles,
            layouts,
            surroundings: Surroundings::default(),
        },
        report: importer.report,
    }
}

impl Importer<'_> {
    fn lose(&mut self, loss: Loss) {
        self.report.lose(loss);
    }

    /// A moment in a measure, by Finale's number for it. Times before the start
    /// become the start.
    fn moment(&self, measure: i64, at: exchange::Time) -> Option<(usize, Fraction)> {
        let index = *self.places.get(&measure)?;
        let skipped = self.measures[index].skipped;
        Some((index, (at.0 - skipped).max(Fraction::ZERO)))
    }

    fn info(&self) -> melodia_model::PieceInfo {
        let info = &self.score.info;
        melodia_model::PieceInfo {
            title: info.title.clone(),
            subtitle: info.subtitle.clone(),
            composer: info.composer.clone(),
            arranger: info.arranger.clone(),
            lyricist: info.lyricist.clone(),
            copyright: info.copyright.clone(),
            description: info.description.clone(),
        }
    }
}

/// A length from 1/64 EVPU. Damaged files can hold absurd numbers, so it stops
/// at the size of the largest poster.
fn units(units: i64) -> Length {
    const LIMIT: i64 = 1 << 24;
    Length::from_units(small(units.clamp(-LIMIT, LIMIT)))
}

fn evpu(evpu: i64) -> Length {
    units(evpu.saturating_mul(64))
}

/// Finale counts upwards, and Melodia counts downwards.
fn offset([x, y]: exchange::Offset) -> Offset {
    Offset {
        x: evpu(x),
        y: evpu(y.saturating_neg()),
    }
}

/// Fits a number from a file into a smaller type, at its limit if need be.
fn small<T: TryFrom<i64> + Limits>(number: i64) -> T {
    T::try_from(number).unwrap_or(if number < 0 { T::LOWEST } else { T::HIGHEST })
}

trait Limits {
    const LOWEST: Self;
    const HIGHEST: Self;
}

macro_rules! limits {
    ($($kind:ty)*) => {$(
        impl Limits for $kind {
            const LOWEST: Self = <$kind>::MIN;
            const HIGHEST: Self = <$kind>::MAX;
        }
    )*};
}

limits!(i8 u8 u16 i32 u32);

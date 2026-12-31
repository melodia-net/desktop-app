//! The document's own thicknesses, distances and fonts.

use melodia_model::{Engraving, Length, Spacing, Styles, TextLook, TextStyles};

use super::text::points;
use super::{small, units};
use crate::exchange::{self, Lines, NumberRegion, Options, TextLooks};

/// What the file does not say, or what makes no sense, stays as Melodia has it.
pub(super) fn apply(options: &Options, regions: &[NumberRegion], styles: &mut Styles) {
    engraving(&options.lines, &mut styles.engraving);
    spacing(&options.lines, &mut styles.spacing);
    texts(&options.texts, &mut styles.texts);
    if let Some(region) = regions.iter().find(|region| !region.hidden) {
        let look = exchange::TextLook {
            font: region.font.clone(),
            size: region.size,
            bold: region.bold,
            italic: region.italic,
            absolute: region.absolute,
        };
        text(Some(&look), &mut styles.texts.measure_number);
    }
}

fn engraving(lines: &Lines, to: &mut Engraving) {
    // The beams of a file whose gap is not known keep their usual gap.
    let step = if lines.beam > 0 { lines.beam_step } else { 0 };
    // Around a slur whose ends have no thickness, Finale draws a thin line. On its
    // pages that is 1.5 EVPU, on staves that are mostly smaller than usual.
    let slur_pen = if lines.slur_edges > 0 && lines.slur_end == 0 {
        2 * 64
    } else {
        0
    };
    for (value, field) in [
        (lines.staff_line, &mut to.staff_line),
        (lines.ledger_line, &mut to.ledger_line),
        (lines.ledger_extension, &mut to.ledger_extension),
        (lines.stem, &mut to.stem),
        (lines.stem_length, &mut to.stem_length),
        (lines.beam, &mut to.beam),
        (step.saturating_sub(lines.beam), &mut to.beam_gap),
        (lines.beam_max_rise, &mut to.beam_max_rise),
        (lines.thin_barline, &mut to.thin_barline),
        (lines.thick_barline, &mut to.thick_barline),
        (lines.barline_gap, &mut to.barline_gap),
        (lines.repeat_dot_gap, &mut to.repeat_dot_gap),
        (lines.ending_line, &mut to.ending_line),
        (
            match slur_pen {
                0 => middle(lines.slur_edges, lines.slur_end),
                pen => middle(lines.slur_edges, 0) + pen,
            },
            &mut to.slur_middle,
        ),
        (lines.slur_end + slur_pen, &mut to.slur_end),
        (middle(lines.tie_edges, lines.tie_end), &mut to.tie_middle),
        (lines.tie_end, &mut to.tie_end),
        (lines.hairpin, &mut to.hairpin),
        (lines.hairpin_opening, &mut to.hairpin_opening),
        (lines.shape_line, &mut to.octave_line),
        (lines.tuplet_bracket, &mut to.tuplet_bracket),
        (lines.accidental_gap, &mut to.accidental_gap),
        (lines.dot_gap, &mut to.dot_gap),
    ] {
        length(value, field);
    }
    percent(lines.grace_percent, 20, &mut to.grace_size);
    percent(lines.small_clef_percent, 20, &mut to.small_clef_size);
}

/// How thick a curve is in the middle. Three quarters of the distance between
/// the control points of its edges show there, and a quarter of that at its ends.
const fn middle(edges: i64, end: i64) -> i64 {
    if edges <= end {
        return 0;
    }
    end.saturating_add(edges.saturating_sub(end) / 4 * 3)
}

fn spacing(lines: &Lines, to: &mut Spacing) {
    length(lines.note_gap, &mut to.note_gap);
    length(lines.after_barline, &mut to.after_barline);
    length(lines.before_barline, &mut to.before_barline);
    // Nearly every file counts from the quarter note, as Melodia does.
    if lines.reference_edu == 1024 && (101..=200).contains(&lines.spacing_percent) {
        length(lines.reference_width, &mut to.quarter);
        percent(lines.spacing_percent, 101, &mut to.ratio);
    }
}

fn texts(looks: &TextLooks, to: &mut TextStyles) {
    for (look, field) in [
        (&looks.chord, &mut to.chord_symbol),
        (&looks.ending, &mut to.ending),
        (&looks.repeat, &mut to.navigation),
        (&looks.staff_name, &mut to.instrument_name),
        (&looks.lyric, &mut to.lyrics),
        (&looks.tempo, &mut to.tempo),
        (&looks.expressive, &mut to.expressive),
        (&looks.technique, &mut to.technique),
        (&looks.rehearsal, &mut to.rehearsal_mark),
    ] {
        text(look.as_ref(), field);
    }
}

fn text(look: Option<&exchange::TextLook>, to: &mut TextLook) {
    let Some(look) = look else { return };
    if !look.font.is_empty() {
        to.family = Some(look.font.clone());
    }
    if (1..=1000).contains(&look.size) {
        to.size = points(look.size);
        to.fixed_size = look.absolute;
        (to.bold, to.italic) = (look.bold, look.italic);
    }
}

fn length(value: i64, to: &mut Length) {
    // Nothing of this kind is larger than an inch.
    if (1..=64 * 288).contains(&value) {
        *to = units(value);
    }
}

fn percent(value: i64, least: i64, to: &mut u16) {
    if (least..=200).contains(&value) {
        *to = small(value);
    }
}

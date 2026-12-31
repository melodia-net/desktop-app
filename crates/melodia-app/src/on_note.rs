//! What the Articulation tool can put on a note, and the dialog to choose it.

use egui::{Context, Ui, Vec2, vec2};
use fluent_bundle::FluentArgs;
use melodia_edit::{Command, Editor, EntryEdit, NewEntry, Place};
use melodia_engrave::Page;
use melodia_model::{
    Alteration, ArpeggioDirection, ArticulationKind as Kind, Barline, Clef, Document, EntryId,
    FermataLength, Fraction, MarkId, NoteValue, Pitch, Placement, Step, Tremolo,
};
use melodia_text::smufl;
use serde::{Deserialize, Serialize};

use crate::{
    dialog::{self, Button},
    signing::cell,
    text::Text,
};

/// Something on a note.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum OnNote {
    /// One mark, or a few that belong together.
    Marks(Vec<Kind>),
    /// So many strokes through the stem.
    Tremolo(u8),
}

impl OnNote {
    /// The command that puts it on notes.
    pub(crate) fn on(&self, entries: Vec<EntryId>, placement: Placement) -> Command {
        match self {
            Self::Marks(marks) => Command::Articulate {
                entries,
                marks: marks.clone(),
                placement,
            },
            Self::Tremolo(strokes) => Command::EditEntries {
                entries,
                edit: EntryEdit::Tremolo(Some(Tremolo::Repeated(*strokes))),
            },
        }
    }
}

fn one(kind: Kind) -> OnNote {
    OnNote::Marks(vec![kind])
}

/// What is on a key before someone assigns it: the same as in Finale, as far as
/// it is a mark here.
pub(crate) fn usual(key: char) -> Option<OnNote> {
    Some(match key {
        'S' => one(Kind::Staccato),
        'E' => one(Kind::Tenuto),
        'W' => one(Kind::Portato),
        'A' => one(Kind::Accent),
        'Z' => OnNote::Marks(vec![Kind::Accent, Kind::Staccato]),
        'Q' => OnNote::Marks(vec![Kind::Accent, Kind::Tenuto]),
        'X' | 'V' => one(Kind::Marcato),
        'G' => OnNote::Marks(vec![Kind::Marcato, Kind::Staccato]),
        'M' => one(Kind::ShortTrill),
        'K' => one(Kind::Mordent),
        'J' => one(Kind::Turn),
        'T' => one(Kind::Trill),
        '1'..='5' => one(Kind::Fingering(key.to_string())),
        'O' | 'H' => one(Kind::Harmonic),
        'U' => one(Kind::UpBow),
        'D' => one(Kind::DownBow),
        'F' => one(Kind::Fermata(FermataLength::Normal)),
        '6' => OnNote::Tremolo(1),
        '7' => OnNote::Tremolo(2),
        '8' => OnNote::Tremolo(3),
        'C' => one(Kind::Caesura),
        'B' => one(Kind::BreathMark),
        'P' => one(Kind::Symbol(smufl::PEDAL)),
        'L' => one(Kind::Symbol(smufl::PEDAL_UP)),
        'R' => one(Kind::Arpeggio(ArpeggioDirection::Unmarked)),
        _ => return None,
    })
}

/// What the dialog offers, with the keys of the names.
fn catalogue() -> Vec<(OnNote, &'static str)> {
    let both = |one, other| OnNote::Marks(vec![one, other]);
    let mut all = vec![
        (one(Kind::Staccato), "mark-staccato"),
        (one(Kind::Staccatissimo), "mark-staccatissimo"),
        (one(Kind::Tenuto), "mark-tenuto"),
        (one(Kind::Portato), "mark-portato"),
        (one(Kind::Accent), "mark-accent"),
        (one(Kind::Marcato), "mark-marcato"),
        (both(Kind::Accent, Kind::Staccato), "mark-accent-staccato"),
        (both(Kind::Accent, Kind::Tenuto), "mark-accent-tenuto"),
        (both(Kind::Marcato, Kind::Staccato), "mark-marcato-staccato"),
        (both(Kind::Marcato, Kind::Tenuto), "mark-marcato-tenuto"),
        (one(Kind::Fermata(FermataLength::Normal)), "mark-fermata"),
        (
            one(Kind::Fermata(FermataLength::Short)),
            "mark-fermata-short",
        ),
        (one(Kind::Fermata(FermataLength::Long)), "mark-fermata-long"),
        (one(Kind::Trill), "mark-trill"),
        (one(Kind::ShortTrill), "mark-short-trill"),
        (one(Kind::Mordent), "mark-mordent"),
        (one(Kind::Turn), "mark-turn"),
        (one(Kind::InvertedTurn), "mark-inverted-turn"),
        (
            one(Kind::Arpeggio(ArpeggioDirection::Unmarked)),
            "mark-rolled",
        ),
        (one(Kind::Arpeggio(ArpeggioDirection::Up)), "mark-rolled-up"),
        (
            one(Kind::Arpeggio(ArpeggioDirection::Down)),
            "mark-rolled-down",
        ),
        (one(Kind::NonArpeggio), "mark-not-rolled"),
        (one(Kind::UpBow), "mark-up-bow"),
        (one(Kind::DownBow), "mark-down-bow"),
        (one(Kind::Harmonic), "mark-harmonic"),
        (one(Kind::Plus), "mark-plus"),
        (one(Kind::BreathMark), "mark-breath"),
        (one(Kind::Caesura), "mark-caesura"),
    ];
    let fingers = (1..=5).map(|finger: u8| one(Kind::Fingering(finger.to_string())));
    let names = [
        "mark-finger-1",
        "mark-finger-2",
        "mark-finger-3",
        "mark-finger-4",
        "mark-finger-5",
    ];
    all.extend(fingers.zip(names));
    all.extend([
        (one(Kind::Symbol(smufl::PEDAL)), "mark-pedal"),
        (one(Kind::Symbol(smufl::PEDAL_UP)), "mark-pedal-up"),
        (OnNote::Tremolo(1), "mark-tremolo-1"),
        (OnNote::Tremolo(2), "mark-tremolo-2"),
        (OnNote::Tremolo(3), "mark-tremolo-3"),
    ]);
    all
}

/// A note that has it, laid out like the score itself.
fn preview(what: &OnNote) -> Option<Vec<Page>> {
    let mut document = Document::with_instrument("", &[Clef::TREBLE], 1);
    let piece = document.pieces.first_mut()?;
    let staff = piece.staves.first_mut()?;
    let looks = &mut staff.attributes;
    (looks.clefs, looks.time_signatures, looks.barlines) = (false, false, false);
    (looks.rests, looks.key_signatures) = (false, false);
    let measure = piece.measures.first_mut()?;
    measure.barline = Barline::Normal;
    let place = Place::new(staff.id, measure.id, Fraction::ZERO);
    let is_chord = matches!(what, OnNote::Marks(marks)
        if matches!(marks.as_slice(), [Kind::Arpeggio(_) | Kind::NonArpeggio]));
    let steps: &[Step] = if is_chord {
        &[Step::F, Step::A, Step::C]
    } else {
        &[Step::A]
    };
    let pitches: Vec<_> = steps
        .iter()
        .map(|step| Pitch::new(*step, Alteration::NATURAL, 4 + i8::from(*step == Step::C)))
        .collect();
    let mut editor = Editor::new(document);
    let entry = NewEntry::notes(NoteValue::Quarter, &pitches);
    let done = editor.run(&Command::Enter { place, entry }).ok()?;
    editor
        .run(&what.on(vec![done.entry?], Placement::Auto))
        .ok()?;
    Some(melodia_engrave::strips(editor.document()))
}

/// What the dialog is for.
#[derive(Clone, Debug)]
pub(crate) enum Purpose {
    Write(Vec<EntryId>),
    Change(Vec<MarkId>),
    Assign(char),
}

/// The dialog while it is open.
pub(crate) struct Chooser {
    pub(crate) purpose: Purpose,
    pub(crate) chosen: OnNote,
    pub(crate) placement: Placement,
    all: Vec<(OnNote, &'static str, Vec<Page>)>,
}

impl Chooser {
    pub(crate) fn new(purpose: Purpose, chosen: OnNote, placement: Placement) -> Self {
        // One mark that is there already can only become another one.
        let fits = |what: &OnNote| match (&purpose, what) {
            (Purpose::Change(_), OnNote::Marks(marks)) => marks.len() == 1,
            (Purpose::Change(_), OnNote::Tremolo(_)) => false,
            _ => true,
        };
        let all = catalogue().into_iter().filter(|(what, _)| fits(what));
        let all = all.map(|(what, name)| {
            let pages = preview(&what).unwrap_or_default();
            (what, name, pages)
        });
        Self {
            all: all.collect(),
            purpose,
            chosen,
            placement,
        }
    }

    /// Shows the dialog. Returns whether to keep what was chosen, once someone
    /// decided.
    pub(crate) fn show(&mut self, ctx: &Context, text: &Text) -> Option<bool> {
        const COLUMNS: usize = 8;
        let mut is_sure = false;
        let pressed = dialog::show(ctx, text, "articulation", 508.0, |ui| {
            if let Purpose::Assign(key) = self.purpose {
                let mut values = FluentArgs::new();
                values.set("key", key.to_string());
                ui.label(text.get_with("mark-assign", &values));
                ui.add_space(6.0);
            }
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                for row in self.all.chunks(COLUMNS) {
                    ui.horizontal(|ui| {
                        for (what, name, pages) in row {
                            let is_on = *what == self.chosen;
                            let name = text.get(name);
                            // Most marks are above the staff.
                            let button =
                                cell(ui, vec2(60.0, 70.0), is_on, &name, (pages, vec2(6.0, 8.0)));
                            if button.clicked() {
                                self.chosen = what.clone();
                            }
                            is_sure |= button.double_clicked();
                        }
                    });
                }
            });
            let name = self.all.iter().find(|(what, ..)| *what == self.chosen);
            ui.label(name.map_or(String::new(), |(_, name, _)| text.get(name)));
            if matches!(self.chosen, OnNote::Marks(_))
                && !matches!(self.purpose, Purpose::Assign(_))
            {
                ui.separator();
                choose_side(ui, text, &mut self.placement);
            }
        });
        if is_sure {
            return Some(true);
        }
        Some(pressed? == Button::Ok)
    }
}

/// Asks for the side of the staff.
pub(crate) fn choose_side(ui: &mut Ui, text: &Text, placement: &mut Placement) {
    ui.horizontal(|ui| {
        ui.label(text.get("mark-side"));
        for (side, name) in [
            (Placement::Auto, "mark-side-auto"),
            (Placement::Above, "mark-side-above"),
            (Placement::Below, "mark-side-below"),
        ] {
            ui.radio_value(placement, side, text.get(name));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_a_name_and_a_picture() {
        let all = catalogue();
        for text in [Text::new(&["en".to_owned()]), Text::new(&["fr".to_owned()])] {
            for (_, name) in &all {
                assert_ne!(text.get(name), *name);
            }
        }
        for (what, name) in &all {
            assert!(
                preview(what).is_some_and(|pages| !pages.is_empty()),
                "{name}"
            );
        }
        let keys = ('A'..='Z').chain('0'..='9').filter_map(usual);
        for what in keys {
            assert!(all.iter().any(|(own, _)| *own == what), "{what:?}");
        }
    }
}

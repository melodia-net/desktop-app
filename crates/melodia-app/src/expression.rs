//! What the Expression tool writes, and the dialog to choose it.

use egui::{Context, Ui, vec2};
use fluent_bundle::FluentArgs;
use melodia_edit::{Command, Corner, Editor, NewExpression};
use melodia_engrave::Page;
use melodia_model::{
    Clef, Document, Duration, Dynamic, ExpressionKind, Fraction, MarkId, Metronome, NoteValue,
    Placement, Tempo, Text as Words,
};

use crate::{
    dialog::{self, Button},
    on_note::choose_side,
    signing::paint,
    text::Text,
};

/// Finale's categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Category {
    Dynamics,
    TempoMarks,
    TempoAlterations,
    ExpressiveText,
    TechniqueText,
    RehearsalMarks,
}

const CATEGORIES: [(Category, &str); 6] = [
    (Category::Dynamics, "expression-dynamics"),
    (Category::TempoMarks, "expression-tempo-marks"),
    (Category::TempoAlterations, "expression-tempo-alterations"),
    (Category::ExpressiveText, "expression-expressive"),
    (Category::TechniqueText, "expression-technique"),
    (Category::RehearsalMarks, "expression-rehearsal-marks"),
];

/// The dynamics with what is written, which is also how people name them.
const DYNAMICS: [(Dynamic, &str); 24] = [
    (Dynamic::Pppppp, "pppppp"),
    (Dynamic::Ppppp, "ppppp"),
    (Dynamic::Pppp, "pppp"),
    (Dynamic::Ppp, "ppp"),
    (Dynamic::Pp, "pp"),
    (Dynamic::P, "p"),
    (Dynamic::Mp, "mp"),
    (Dynamic::Mf, "mf"),
    (Dynamic::F, "f"),
    (Dynamic::Ff, "ff"),
    (Dynamic::Fff, "fff"),
    (Dynamic::Ffff, "ffff"),
    (Dynamic::Fffff, "fffff"),
    (Dynamic::Ffffff, "ffffff"),
    (Dynamic::Niente, "n"),
    (Dynamic::Fp, "fp"),
    (Dynamic::Fz, "fz"),
    (Dynamic::Sf, "sf"),
    (Dynamic::Sfz, "sfz"),
    (Dynamic::Sffz, "sffz"),
    (Dynamic::Sfp, "sfp"),
    (Dynamic::Sfpp, "sfpp"),
    (Dynamic::Rf, "rf"),
    (Dynamic::Rfz, "rfz"),
];

/// Words that musicians use in every language.
const TEMPO_MARKS: &[&str] = &[
    "Grave",
    "Largo",
    "Larghetto",
    "Lento",
    "Adagio",
    "Andante",
    "Andantino",
    "Moderato",
    "Allegretto",
    "Allegro moderato",
    "Allegro",
    "Allegro vivace",
    "Vivace",
    "Presto",
    "Prestissimo",
];
const TEMPO_ALTERATIONS: &[&str] = &[
    "rit.",
    "rall.",
    "ritardando",
    "rallentando",
    "allargando",
    "accel.",
    "accelerando",
    "stringendo",
    "meno mosso",
    "più mosso",
    "rubato",
    "a tempo",
    "Tempo I",
];
const EXPRESSIVE: &[&str] = &[
    "cresc.",
    "dim.",
    "decresc.",
    "dolce",
    "espressivo",
    "cantabile",
    "legato",
    "leggiero",
    "marcato",
    "agitato",
    "con brio",
    "con fuoco",
    "con moto",
    "grazioso",
    "maestoso",
    "misterioso",
    "morendo",
    "semplice",
    "sostenuto",
    "tranquillo",
];
const TECHNIQUE: &[&str] = &[
    "arco",
    "pizz.",
    "col legno",
    "sul ponticello",
    "sul tasto",
    "ord.",
    "con sordino",
    "senza sordino",
    "tremolo",
    "div.",
    "unis.",
    "solo",
    "tutti",
    "a 2",
    "open",
    "stopped",
    "l.v.",
    "simile",
];

const UNITS: [(NoteValue, u8, &str); 5] = [
    (NoteValue::Half, 0, "note-half"),
    (NoteValue::Quarter, 1, "note-dotted-quarter"),
    (NoteValue::Quarter, 0, "note-quarter"),
    (NoteValue::Eighth, 1, "note-dotted-eighth"),
    (NoteValue::Eighth, 0, "note-eighth"),
];

fn dynamic(dynamic: Dynamic) -> ExpressionKind {
    ExpressionKind::Dynamic {
        dynamic,
        words: None,
    }
}

/// What is on a key before someone assigns it: the same as in Finale, but for
/// two that only move the sound by an octave.
pub(crate) fn usual(key: char) -> Option<ExpressionKind> {
    let slower = |words: &str| ExpressionKind::TempoChange(words.into());
    let expressive = |words: &str| ExpressionKind::Expressive(words.into());
    Some(match key {
        '1' => dynamic(Dynamic::Ffff),
        '2' => dynamic(Dynamic::Fff),
        '3' => dynamic(Dynamic::Ff),
        '4' => dynamic(Dynamic::F),
        '5' => dynamic(Dynamic::Mf),
        '6' => dynamic(Dynamic::Mp),
        '7' => dynamic(Dynamic::P),
        '8' => dynamic(Dynamic::Pp),
        '9' => dynamic(Dynamic::Ppp),
        '0' => dynamic(Dynamic::Pppp),
        'F' => dynamic(Dynamic::Fp),
        'G' => dynamic(Dynamic::Fz),
        'H' | 'S' => dynamic(Dynamic::Sf),
        'Z' => dynamic(Dynamic::Sfz),
        'T' => slower("a tempo"),
        'E' => slower("accel."),
        'R' => slower("rit."),
        'C' => expressive("cresc."),
        'D' => expressive("dim."),
        'O' => ExpressionKind::Technique("arco".into()),
        'P' => ExpressionKind::Technique("pizz.".into()),
        'M' => ExpressionKind::RehearsalMark(None),
        _ => return None,
    })
}

/// What the dialog is for.
#[derive(Clone, Debug)]
pub(crate) enum Purpose {
    /// The clicked place, and the same moment on all staves.
    Write(Corner, Vec<Corner>),
    Change(MarkId),
    Assign(char),
}

/// The dialog while it is open.
pub(crate) struct Chooser {
    pub(crate) purpose: Purpose,
    category: Category,
    dynamic: Dynamic,
    words: String,
    /// What the words were at first, with their own fonts.
    styled: Option<Words>,
    has_metronome: bool,
    /// Whether the number is printed, and not only played.
    shows_metronome: bool,
    unit: usize,
    per_minute: f64,
    placement: Placement,
    hidden: bool,
    on_all_staves: bool,
    preview: Option<(NewExpression, Vec<Page>)>,
}

impl Chooser {
    pub(crate) fn new(purpose: Purpose, now: &NewExpression) -> Self {
        let mut new = Self {
            purpose,
            category: Category::Dynamics,
            dynamic: Dynamic::Mf,
            words: String::new(),
            styled: None,
            has_metronome: false,
            shows_metronome: true,
            unit: 2,
            per_minute: 120.0,
            placement: now.placement,
            hidden: now.hidden,
            on_all_staves: false,
            preview: None,
        };
        let (category, words) = match &now.kind {
            ExpressionKind::Dynamic { dynamic, words } => {
                new.dynamic = *dynamic;
                (Category::Dynamics, words.as_ref())
            }
            ExpressionKind::Tempo(tempo) => {
                if let Some(metronome) = tempo.metronome {
                    new.has_metronome = true;
                    new.shows_metronome = tempo.show_metronome;
                    new.per_minute = f64::from(metronome.millibeats_per_minute) / 1000.0;
                    let own = metronome.unit;
                    let place = UNITS
                        .iter()
                        .position(|(value, dots, _)| (*value, *dots) == (own.value, own.dots));
                    new.unit = place.unwrap_or(2);
                }
                (Category::TempoMarks, tempo.words.as_ref())
            }
            ExpressionKind::TempoChange(words) => (Category::TempoAlterations, Some(words)),
            ExpressionKind::Expressive(words) => (Category::ExpressiveText, Some(words)),
            ExpressionKind::Technique(words) => (Category::TechniqueText, Some(words)),
            ExpressionKind::RehearsalMark(words) => (Category::RehearsalMarks, words.as_ref()),
        };
        new.category = category;
        if let Some(words) = words {
            new.words = words.to_plain();
            new.styled = Some(words.clone());
        }
        new
    }

    /// What was chosen, if it says anything.
    pub(crate) fn chosen(&self) -> Option<NewExpression> {
        let typed = self.words.trim();
        let kept = self.styled.clone();
        let words = (!typed.is_empty()).then(|| {
            let kept = kept.filter(|kept| kept.to_plain() == self.words);
            kept.unwrap_or_else(|| Words::plain(typed))
        });
        let kind = match self.category {
            Category::Dynamics => ExpressionKind::Dynamic {
                dynamic: self.dynamic,
                words,
            },
            Category::TempoMarks => {
                let (value, dots, _) = UNITS[self.unit];
                let metronome = self.has_metronome.then(|| Metronome {
                    unit: Duration::dotted(value, dots),
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "the field keeps it between 10 and 500"
                    )]
                    millibeats_per_minute: (self.per_minute * 1000.0).round() as u32,
                });
                if words.is_none() && metronome.is_none() {
                    return None;
                }
                ExpressionKind::Tempo(Tempo {
                    words,
                    metronome,
                    show_metronome: self.has_metronome && self.shows_metronome,
                })
            }
            Category::TempoAlterations => ExpressionKind::TempoChange(words?),
            Category::ExpressiveText => ExpressionKind::Expressive(words?),
            Category::TechniqueText => ExpressionKind::Technique(words?),
            Category::RehearsalMarks => ExpressionKind::RehearsalMark(words),
        };
        Some(NewExpression {
            kind,
            placement: self.placement,
            hidden: self.hidden,
        })
    }

    /// Where it goes.
    pub(crate) fn places(&self) -> Vec<Corner> {
        match &self.purpose {
            Purpose::Write(_, all) if self.on_all_staves && self.is_for_a_staff() => all.clone(),
            Purpose::Write(at, _) => vec![*at],
            _ => Vec::new(),
        }
    }

    fn is_for_a_staff(&self) -> bool {
        matches!(
            self.category,
            Category::Dynamics | Category::ExpressiveText | Category::TechniqueText
        )
    }

    /// Shows the dialog. Returns whether to keep what was chosen, once someone
    /// decided.
    pub(crate) fn show(&mut self, ctx: &Context, text: &Text) -> Option<bool> {
        let mut is_sure = false;
        let pressed = dialog::show(ctx, text, "expression", 560.0, |ui| {
            if let Purpose::Assign(key) = self.purpose {
                let mut values = FluentArgs::new();
                values.set("key", key.to_string());
                ui.label(text.get_with("mark-assign", &values));
                ui.add_space(6.0);
            }
            self.show_preview(ui);
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    for (category, name) in CATEGORIES {
                        let is_on = category == self.category;
                        if ui.selectable_label(is_on, text.get(name)).clicked() && !is_on {
                            self.category = category;
                            self.words.clear();
                        }
                    }
                });
                ui.vertical(|ui| {
                    ui.set_width(360.0);
                    ui.set_min_height(230.0);
                    is_sure = self.show_choices(ui, text);
                });
            });
            ui.separator();
            let is_new = matches!(&self.purpose, Purpose::Write(_, all) if all.len() > 1);
            if is_new && self.is_for_a_staff() {
                ui.horizontal(|ui| {
                    for (all, name) in [(false, "expression-staff"), (true, "expression-staves")] {
                        ui.radio_value(&mut self.on_all_staves, all, text.get(name));
                    }
                });
            }
            if self.is_for_a_staff() {
                choose_side(ui, text, &mut self.placement);
            }
            ui.checkbox(&mut self.hidden, text.get("expression-hidden"));
        });
        let keeps = is_sure || pressed? == Button::Ok;
        // What says nothing cannot be written.
        (!keeps || self.chosen().is_some()).then_some(keeps)
    }

    /// Returns whether someone double-clicked something, and so wants just that.
    fn show_choices(&mut self, ui: &mut Ui, text: &Text) -> bool {
        let mut is_sure = false;
        let words = match self.category {
            Category::Dynamics => {
                ui.horizontal_wrapped(|ui| {
                    for (dynamic, name) in DYNAMICS {
                        let button = ui.selectable_label(dynamic == self.dynamic, name);
                        if button.clicked() {
                            self.dynamic = dynamic;
                        }
                        is_sure |= button.double_clicked();
                    }
                });
                &[]
            }
            Category::TempoMarks => TEMPO_MARKS,
            Category::TempoAlterations => TEMPO_ALTERATIONS,
            Category::ExpressiveText => EXPRESSIVE,
            Category::TechniqueText => TECHNIQUE,
            Category::RehearsalMarks => {
                ui.label(text.get("expression-rehearsal-help"));
                &[]
            }
        };
        ui.horizontal_wrapped(|ui| {
            for word in words {
                let button = ui.selectable_label(self.words == *word, *word);
                if button.clicked() {
                    (*word).clone_into(&mut self.words);
                }
                is_sure |= button.double_clicked();
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let label = ui.label(text.get(match self.category {
                Category::Dynamics => "expression-words-after",
                Category::RehearsalMarks => "expression-own-text",
                _ => "expression-words",
            }));
            let field = egui::TextEdit::singleline(&mut self.words).desired_width(200.0);
            ui.add(field).labelled_by(label.id);
        });
        if self.category == Category::TempoMarks {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.has_metronome, text.get("expression-metronome"));
                let name = |unit: usize| text.get(UNITS[unit].2);
                let choice = egui::ComboBox::from_id_salt("metronome")
                    .selected_text(name(self.unit))
                    .show_ui(ui, |ui| {
                        for unit in 0..UNITS.len() {
                            ui.selectable_value(&mut self.unit, unit, name(unit));
                        }
                    });
                let label = text.get("expression-unit");
                choice.response.widget_info(|| {
                    let label = format!("{label}: {}", name(self.unit));
                    egui::WidgetInfo::labeled(egui::Role::ComboBox, true, label)
                });
                let field = egui::DragValue::new(&mut self.per_minute)
                    .range(10.0..=500.0)
                    .max_decimals(1);
                let field = ui.add(field);
                let label = text.get("expression-per-minute");
                field.widget_info(|| {
                    let label = format!("{label} {}", self.per_minute);
                    egui::WidgetInfo::labeled(egui::Role::SpinButton, true, label)
                });
                if field.changed() {
                    self.has_metronome = true;
                }
                ui.checkbox(&mut self.shows_metronome, text.get("expression-show"));
            });
        }
        is_sure
    }

    fn show_preview(&mut self, ui: &mut Ui) {
        let size = vec2(ui.available_width(), 112.0);
        let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let ground = ui.visuals().extreme_bg_color;
        ui.painter().rect_filled(area, 4.0, ground);
        let Some(mut chosen) = self.chosen() else {
            return;
        };
        // What is not printed can still be looked at here.
        chosen.hidden = false;
        if self.preview.as_ref().is_none_or(|(old, _)| *old != chosen) {
            let pages = preview(&chosen).unwrap_or_default();
            self.preview = Some((chosen, pages));
        }
        if let Some((_, pages)) = &self.preview {
            let color = ui.visuals().text_color();
            // Longer texts are above the staff.
            paint(ui, area.shrink(4.0), vec2(4.0, 8.0), (pages, 1.1), color);
        }
    }
}

/// An empty measure with it, laid out like the score itself.
fn preview(chosen: &NewExpression) -> Option<Vec<Page>> {
    let mut document = Document::with_instrument("", &[Clef::TREBLE], 1);
    let piece = document.pieces.first_mut()?;
    let staff = piece.staves.first_mut()?;
    (staff.attributes.rests, staff.attributes.barlines) = (false, false);
    let at = Corner {
        staff: staff.id,
        measure: piece.measures.first()?.id,
        at: Fraction::ZERO,
    };
    let mut editor = Editor::new(document);
    let command = Command::Express {
        places: vec![at],
        expression: chosen.clone(),
    };
    editor.run(&command).ok()?;
    Some(melodia_engrave::strips(editor.document()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_opened_comes_out_the_same() {
        let tempo = ExpressionKind::Tempo(Tempo {
            words: Some("Allegro".into()),
            metronome: Some(Metronome {
                unit: Duration::dotted(NoteValue::Quarter, 1),
                millibeats_per_minute: 92_500,
            }),
            show_metronome: true,
        });
        let words = ExpressionKind::Dynamic {
            dynamic: Dynamic::P,
            words: Some("dolce".into()),
        };
        let usual = ('A'..='Z').chain('0'..='9').filter_map(usual);
        for kind in usual.chain([tempo, words]) {
            let new = NewExpression {
                placement: Placement::Below,
                hidden: true,
                kind,
            };
            assert!(preview(&new).is_some_and(|pages| !pages.is_empty()));
            let chooser = Chooser::new(Purpose::Assign('A'), &new);
            assert_eq!(chooser.chosen(), Some(new));
        }
        let mut empty = Chooser::new(Purpose::Assign('A'), &dynamic(Dynamic::P).into());
        for (category, _) in CATEGORIES {
            empty.category = category;
            let says_nothing = !matches!(category, Category::Dynamics | Category::RehearsalMarks);
            assert_eq!(empty.chosen().is_none(), says_nothing, "{category:?}");
        }
    }
}

//! The Utilities menu, and what the Edit and Document menus do with measures.

use egui::{ComboBox, Context, DragValue, Key, Modifiers, Ui};
use fluent_bundle::FluentArgs;
use melodia_edit::{Command, MeasureEdit, Region, Shift, Spelling};
use melodia_model::{Barline, Fraction, Interval, LAYERS, Measure, MeasureId};

use crate::{
    App,
    action::Action,
    canvas::{Gesture, Touch},
    dialog::{self, Button},
    prompt::{Prompt, Question},
    text::Text,
    tool::Tool,
};

/// Intervals by the key of their name, with lines and spaces and semitones.
const INTERVALS: [(&str, i32, i32); 17] = [
    ("interval-unison", 0, 0),
    ("interval-half-step", 0, 1),
    ("interval-minor-second", 1, 1),
    ("interval-major-second", 1, 2),
    ("interval-augmented-second", 1, 3),
    ("interval-minor-third", 2, 3),
    ("interval-major-third", 2, 4),
    ("interval-perfect-fourth", 3, 5),
    ("interval-augmented-fourth", 3, 6),
    ("interval-diminished-fifth", 4, 6),
    ("interval-perfect-fifth", 4, 7),
    ("interval-augmented-fifth", 4, 8),
    ("interval-minor-sixth", 5, 8),
    ("interval-major-sixth", 5, 9),
    ("interval-minor-seventh", 6, 10),
    ("interval-major-seventh", 6, 11),
    ("interval-octave", 7, 12),
];

/// The same without their size in semitones. The number is the lines and
/// spaces.
const STEPS: [&str; 8] = [
    "interval-unison",
    "interval-second",
    "interval-third",
    "interval-fourth",
    "interval-fifth",
    "interval-sixth",
    "interval-seventh",
    "interval-octave",
];

const BARLINES: [(Barline, &str); 9] = [
    (Barline::Normal, "barline-normal"),
    (Barline::Double, "barline-double"),
    (Barline::Final, "barline-final"),
    (Barline::Heavy, "barline-heavy"),
    (Barline::Dashed, "barline-dashed"),
    (Barline::Dotted, "barline-dotted"),
    (Barline::Tick, "barline-tick"),
    (Barline::Short, "barline-short"),
    (Barline::Hidden, "barline-hidden"),
];

/// The usual pickups, in sixteenths.
const PICKUPS: [(i64, &str); 7] = [
    (1, "note-sixteenth"),
    (2, "note-eighth"),
    (3, "note-dotted-eighth"),
    (4, "note-quarter"),
    (6, "note-dotted-quarter"),
    (8, "note-half"),
    (12, "note-dotted-half"),
];

/// What the Transpose dialog says. It opens the way it was left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Transposing {
    up: bool,
    /// Whether the notes stay in the key.
    in_key: bool,
    steps: usize,
    interval: usize,
    octaves: i32,
    keep: bool,
}

impl Default for Transposing {
    fn default() -> Self {
        Self {
            up: true,
            in_key: false,
            steps: 1,
            interval: 3,
            octaves: 0,
            keep: false,
        }
    }
}

impl Transposing {
    fn shift(self) -> Shift {
        let sign = if self.up { 1 } else { -1 };
        if self.in_key {
            let steps = i32::try_from(self.steps).unwrap_or(0);
            return Shift::Steps(sign * (steps + 7 * self.octaves));
        }
        let (_, steps, semitones) = INTERVALS[self.interval];
        Shift::Interval(Interval {
            steps: sign * (steps + 7 * self.octaves),
            semitones: sign * (semitones + 12 * self.octaves),
        })
    }

    fn show(&mut self, ui: &mut Ui, text: &Text) {
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.up, true, text.get("transpose-up"));
            ui.radio_value(&mut self.up, false, text.get("transpose-down"));
        });
        ui.separator();
        ui.radio_value(&mut self.in_key, false, text.get("transpose-chromatic"));
        ui.radio_value(&mut self.in_key, true, text.get("transpose-diatonic"));
        ui.horizontal(|ui| {
            let label = ui.label(text.get("transpose-interval"));
            let names: Vec<_> = if self.in_key {
                STEPS.iter().map(|name| text.get(name)).collect()
            } else {
                let names = INTERVALS.iter().map(|(name, ..)| text.get(name));
                names.collect()
            };
            let now = if self.in_key {
                &mut self.steps
            } else {
                &mut self.interval
            };
            let list = ComboBox::from_id_salt("transpose-interval")
                .width(180.0)
                .height(420.0)
                .selected_text(&names[*now]);
            let list = list.show_ui(ui, |ui| {
                for (index, name) in names.iter().enumerate() {
                    ui.selectable_value(now, index, name);
                }
            });
            list.response.labelled_by(label.id);
        });
        ui.horizontal(|ui| {
            let label = ui.label(text.get("transpose-octaves"));
            ui.add(DragValue::new(&mut self.octaves).range(0..=6))
                .labelled_by(label.id);
        });
        ui.separator();
        ui.checkbox(&mut self.keep, text.get("transpose-keep"));
    }
}

/// What the dialog about measures says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Attributes {
    barline: Barline,
    is_numbered: bool,
    repeat_start: bool,
    repeat_end: Option<u8>,
}

impl Attributes {
    fn of(measure: &Measure) -> Self {
        Self {
            barline: measure.barline,
            is_numbered: !measure.unnumbered,
            repeat_start: measure.repeat_start,
            repeat_end: measure.repeat_end,
        }
    }

    fn show(&mut self, ui: &mut Ui, text: &Text) {
        ui.label(text.get("measure-barline"));
        egui::Grid::new("barlines").num_columns(3).show(ui, |ui| {
            for row in BARLINES.chunks(3) {
                for (barline, name) in row {
                    ui.radio_value(&mut self.barline, *barline, text.get(name));
                }
                ui.end_row();
            }
        });
        ui.separator();
        ui.checkbox(&mut self.repeat_start, text.get("measure-repeat-start"));
        ui.horizontal(|ui| {
            let mut ends = self.repeat_end.is_some();
            if ui
                .checkbox(&mut ends, text.get("measure-repeat-end"))
                .changed()
            {
                self.repeat_end = ends.then_some(2);
            }
            if let Some(times) = &mut self.repeat_end {
                let label = ui.label(text.get("measure-repeat-times"));
                ui.add(DragValue::new(times).range(2..=99))
                    .labelled_by(label.id);
            }
        });
        ui.separator();
        ui.checkbox(&mut self.is_numbered, text.get("measure-numbered"));
    }

    /// What someone changed. Other measures keep what is not in it.
    fn changes(self, old: Self) -> Vec<MeasureEdit> {
        let mut all = Vec::new();
        if self.barline != old.barline {
            all.push(MeasureEdit::Barline(self.barline));
        }
        if self.is_numbered != old.is_numbered {
            all.push(MeasureEdit::Numbered(self.is_numbered));
        }
        if self.repeat_start != old.repeat_start {
            all.push(MeasureEdit::RepeatStart(self.repeat_start));
        }
        if self.repeat_end != old.repeat_end {
            all.push(MeasureEdit::RepeatEnd(self.repeat_end));
        }
        all
    }
}

/// What the dialog about layers says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sending {
    to: [Option<usize>; LAYERS],
    copies: bool,
}

impl Sending {
    fn show(&mut self, ui: &mut Ui, text: &Text) {
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.copies, false, text.get("layers-move"));
            ui.radio_value(&mut self.copies, true, text.get("layers-copy"));
        });
        ui.separator();
        let named = |name: &str, layer: usize| {
            let mut values = FluentArgs::new();
            values.set("number", layer + 1);
            text.get_with(name, &values)
        };
        egui::Grid::new("layers").num_columns(2).show(ui, |ui| {
            for layer in 0..LAYERS {
                let label = ui.label(named("layers-from", layer));
                let shown = |to: Option<usize>| match to {
                    None => text.get("layers-stay"),
                    Some(to) => named("layers-to", to),
                };
                let list = ComboBox::from_id_salt(("layer", layer))
                    .width(160.0)
                    .selected_text(shown(self.to[layer]));
                let list = list.show_ui(ui, |ui| {
                    let others = (0..LAYERS).filter(|to| *to != layer).map(Some);
                    for to in std::iter::once(None).chain(others) {
                        if ui
                            .selectable_label(self.to[layer] == to, shown(to))
                            .clicked()
                        {
                            // Only one can go to each.
                            for other in self.to.iter_mut().filter(|other| **other == to) {
                                *other = None;
                            }
                            self.to[layer] = to;
                        }
                    }
                });
                list.response.labelled_by(label.id);
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        ui.weak(text.get("layers-hint"));
    }
}

/// The dialog that is open.
pub(crate) enum Utility {
    Transpose(Region),
    Layers(Region, Sending),
    Attributes {
        measures: Vec<MeasureId>,
        before: Attributes,
        now: Attributes,
    },
    /// The first measure, how long it would be without a pickup, and the
    /// chosen length in sixteenths.
    Pickup(MeasureId, Fraction, Option<i64>),
}

impl App {
    /// Whether the Measure tool is in hand.
    pub(crate) fn is_measuring(&self) -> bool {
        self.tool == Tool::Measure && self.proof.is_none()
    }

    fn region(&self) -> Option<Region> {
        let region = self.selecting.region(&self.editor);
        region.filter(|_| self.is_selecting())
    }

    pub(crate) fn can_use(&self, action: Action) -> bool {
        match action {
            Action::AddMeasures | Action::Pickup => {
                self.proof.is_none() && !self.editor.document().pieces.is_empty()
            }
            _ => self.region().is_some(),
        }
    }

    pub(crate) fn use_utility(&mut self, action: Action) {
        if !self.can_use(action) {
            return;
        }
        match action {
            Action::AddMeasures => self.prompt = Some(Prompt::new(Question::AddMeasures, 1, 1000)),
            Action::InsertMeasures => {
                self.prompt = Some(Prompt::new(Question::InsertMeasures, 1, 1000));
            }
            Action::Pickup => self.open_pickup(),
            Action::MeasureAttributes => self.open_attributes(),
            Action::Transpose => self.utility = self.region().map(Utility::Transpose),
            Action::SendLayers => {
                let sending = Sending::default();
                self.utility = self.region().map(|region| Utility::Layers(region, sending));
            }
            Action::RespellInKey => self.respell(Spelling::Key),
            Action::RespellSharps => self.respell(Spelling::Sharps),
            Action::RespellFlats => self.respell(Spelling::Flats),
            _ => {}
        }
    }

    fn respell(&mut self, how: Spelling) {
        if let Some(region) = self.region() {
            self.edit(&Command::Respell(region, how));
        }
    }

    /// Adds measures at the end of the piece that is selected, or of the first.
    pub(crate) fn add_measures(&mut self, count: usize) {
        let first = self.editor.document().pieces.first();
        let first = first.and_then(|piece| Some(piece.measures.first()?.id));
        let own = self.region().map(|region| region.from.0);
        if let Some(piece_of) = own.or(first) {
            self.edit(&Command::AddMeasures { piece_of, count });
        }
    }

    pub(crate) fn insert_measures(&mut self, count: usize) {
        if let Some(region) = self.region() {
            let before = region.from.0;
            self.edit(&Command::InsertMeasures { before, count });
        }
    }

    fn open_pickup(&mut self) {
        let own = self.region().map(|region| region.from.0);
        let document = self.editor.document();
        let piece = match own {
            Some(measure) => self.piece_with(measure),
            None => document.pieces.first(),
        };
        let Some((piece, first)) = piece.and_then(|piece| Some((piece, piece.measures.first()?)))
        else {
            return;
        };
        let usual = first.time.as_ref();
        let usual = usual.map_or(Fraction::WHOLE, melodia_model::TimeSignature::length);
        let length = first.length.map(|length| length * 16);
        let chosen = length.map(|length| length.numerator() / length.denominator());
        let chosen = chosen.filter(|_| piece.measure_length(0) < usual);
        self.utility = Some(Utility::Pickup(first.id, usual, chosen));
    }

    fn open_attributes(&mut self) {
        let Some(region) = self.region() else {
            return;
        };
        let measures = region.measures(self.editor.document());
        let first = measures.first().and_then(|id| {
            let piece = self.piece_with(*id)?;
            piece.measures.get(piece.measure_index(*id)?)
        });
        if let Some(before) = first.map(Attributes::of) {
            self.utility = Some(Utility::Attributes {
                measures,
                before,
                now: before,
            });
        }
    }

    /// Enter opens the dialog of the Measure tool.
    pub(crate) fn press_measures(&mut self, ctx: &Context) {
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
            self.open_attributes();
        }
    }

    pub(crate) fn touch_measures(&mut self, touch: Touch) {
        if touch.gesture == Gesture::DoubleClick {
            self.select_clicked(touch);
            self.open_attributes();
        } else {
            self.touch_selection(touch);
        }
    }

    pub(crate) fn show_utility(&mut self, ctx: &Context) {
        let Some(mut utility) = self.utility.take() else {
            return;
        };
        let text = &self.text;
        let transposing = &mut self.transposing;
        let pressed = match &mut utility {
            Utility::Transpose(_) => dialog::show(ctx, text, "transpose", 320.0, |ui| {
                transposing.show(ui, text);
            }),
            Utility::Layers(_, sending) => dialog::show(ctx, text, "layers", 340.0, |ui| {
                sending.show(ui, text);
            }),
            Utility::Attributes { now, .. } => {
                dialog::show(ctx, text, "measure-attributes", 420.0, |ui| {
                    now.show(ui, text);
                })
            }
            Utility::Pickup(_, usual, chosen) => dialog::show(ctx, text, "pickup", 280.0, |ui| {
                show_pickup(ui, text, *usual, chosen);
            }),
        };
        match pressed {
            None => self.utility = Some(utility),
            Some(Button::Ok) => self.keep_utility(utility),
            Some(_) => {}
        }
    }

    fn keep_utility(&mut self, utility: Utility) {
        match utility {
            Utility::Transpose(region) => {
                let (by, keep) = (self.transposing.shift(), self.transposing.keep);
                self.edit(&Command::Transpose { region, by, keep });
            }
            Utility::Layers(region, Sending { to, copies }) => {
                if to.iter().any(Option::is_some) {
                    self.edit(&Command::SendLayers { region, to, copies });
                }
            }
            Utility::Attributes {
                measures,
                before,
                now,
            } => {
                let changes = now.changes(before).into_iter();
                let commands = changes.map(|edit| Command::EditMeasures {
                    measures: measures.clone(),
                    edit,
                });
                let commands: Vec<_> = commands.collect();
                if !commands.is_empty() {
                    self.edit_all(&commands);
                }
            }
            Utility::Pickup(measure, _, chosen) => {
                let length = chosen.map(|sixteenths| Fraction::new(sixteenths, 16));
                self.edit(&Command::SetPickup { measure, length });
            }
        }
    }
}

fn show_pickup(ui: &mut Ui, text: &Text, usual: Fraction, chosen: &mut Option<i64>) {
    ui.radio_value(chosen, None, text.get("pickup-none"));
    for (sixteenths, name) in PICKUPS {
        if Fraction::new(sixteenths, 16) < usual {
            ui.radio_value(chosen, Some(sixteenths), text.get(name));
        }
    }
    let is_other = chosen.is_some_and(|own| PICKUPS.iter().all(|(usual, _)| *usual != own));
    if let Some(sixteenths) = chosen.filter(|_| is_other) {
        let mut values = FluentArgs::new();
        values.set("count", sixteenths);
        ui.radio_value(
            chosen,
            Some(sixteenths),
            text.get_with("pickup-other", &values),
        );
    }
}

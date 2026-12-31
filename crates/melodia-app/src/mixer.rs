//! The mixer: how loud each instrument is, and where it stands.

use std::ops::RangeInclusive;

use egui::emath::Numeric;
use egui::{Align2, Context, DragValue, Role, Slider, Ui, Vec2, WidgetInfo};
use fluent_bundle::FluentArgs;
use melodia_edit::Command;
use melodia_model::{InstrumentId, Mix, Piece};

use crate::text::Text;

const SLIDER: f32 = 90.0;
/// The space below the window when it opens, for the status bar and a little
/// more.
const BELOW: f32 = 60.0;

/// The window with a row for each instrument.
#[derive(Debug, Default)]
pub(crate) struct Mixer {
    pub(crate) is_open: bool,
    /// What someone is still dragging. It is heard at once, but the score only
    /// takes it once the slider is let go, so that one undo brings it back.
    held: Option<(InstrumentId, Mix)>,
}

/// What came of one row.
struct Row {
    mix: Mix,
    is_held: bool,
}

impl Mixer {
    /// The mix of an instrument, with what is being dragged.
    pub(crate) fn mix(&self, id: InstrumentId, saved: Mix) -> Mix {
        self.held
            .filter(|(held, _)| *held == id)
            .map_or(saved, |(_, mix)| mix)
    }

    /// Shows the window. Returns what to change in the score, and whether
    /// something sounds different already.
    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        text: &Text,
        piece: &Piece,
    ) -> (Vec<Command>, bool) {
        let before = self.held;
        let mut commands = Vec::new();
        let mut is_open = self.is_open;
        let place = ctx.content_rect().center_bottom() - Vec2::new(0.0, BELOW);
        egui::Window::new(text.get("mixer"))
            .open(&mut is_open)
            .resizable(false)
            .pivot(Align2::CENTER_BOTTOM)
            .default_pos(place)
            .show(ctx, |ui| commands = self.content(ui, text, piece));
        self.is_open = is_open;
        if !is_open {
            self.held = None;
        }
        let is_different = commands.is_empty() && self.held != before;
        (commands, is_different)
    }

    fn content(&mut self, ui: &mut Ui, text: &Text, piece: &Piece) -> Vec<Command> {
        let mut commands = Vec::new();
        let mut held = None;
        let rows = egui::ScrollArea::vertical().max_height(400.0);
        rows.show(ui, |ui| {
            egui::Grid::new("mixer").striped(true).show(ui, |ui| {
                ui.label("");
                for column in [
                    "mixer-mute",
                    "mixer-solo",
                    "mixer-volume",
                    "mixer-pan",
                    "mixer-reverb",
                ] {
                    ui.weak(text.get(column));
                }
                ui.end_row();
                for (number, instrument) in (1..).zip(&piece.instruments) {
                    let id = instrument.id;
                    let name = name(text, number, &instrument.name.to_plain());
                    let row = row(ui, text, &name, self.mix(id, instrument.mix));
                    ui.end_row();
                    if row.is_held {
                        held = Some((id, row.mix));
                    } else if row.mix != instrument.mix {
                        commands.push(Command::Mix {
                            instrument: id,
                            mix: row.mix,
                        });
                    }
                }
            });
        });
        self.held = held;
        ui.separator();
        let is_changed = piece
            .instruments
            .iter()
            .any(|one| one.mix != Mix::default());
        let reset = egui::Button::new(text.get("mixer-reset"));
        if ui.add_enabled(is_changed, reset).clicked() {
            let usual = piece.instruments.iter().map(|one| Command::Mix {
                instrument: one.id,
                mix: Mix::default(),
            });
            commands = usual.collect();
        }
        commands
    }
}

fn row(ui: &mut Ui, text: &Text, name: &str, mut mix: Mix) -> Row {
    ui.label(name);
    let named = |key: &str| {
        let mut values = FluentArgs::new();
        values.set("name", name);
        text.get_with(key, &values)
    };
    toggle(
        ui,
        &mut mix.muted,
        &text.get("mixer-mute-short"),
        &named("mixer-mute-name"),
    );
    toggle(
        ui,
        &mut mix.solo,
        &text.get("mixer-solo-short"),
        &named("mixer-solo-name"),
    );
    let usual = Mix::default();
    let held = [
        value(
            ui,
            &mut mix.volume,
            0..=100,
            usual.volume,
            &named("mixer-volume-name"),
        ),
        value(
            ui,
            &mut mix.pan,
            -100..=100,
            usual.pan,
            &named("mixer-pan-name"),
        ),
        value(
            ui,
            &mut mix.reverb,
            0..=100,
            usual.reverb,
            &named("mixer-reverb-name"),
        ),
    ];
    Row {
        mix,
        is_held: held.contains(&true),
    }
}

/// A slider with its number. Returns whether someone still drags one of them.
fn value<T: Numeric>(
    ui: &mut Ui,
    value: &mut T,
    range: RangeInclusive<T>,
    usual: T,
    name: &str,
) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = SLIDER;
        let slider = Slider::new(value, range.clone()).step_by(1.0);
        let slider = ui.add(slider.show_value(false));
        let field = DragValue::new(value).range(range).speed(1.0);
        let field = ui.add(field.update_while_editing(false));
        for control in [&slider, &field] {
            ui.ctx()
                .accesskit_node_builder(control.id, |node| node.set_label(name));
        }
        if slider.double_clicked() {
            *value = usual;
        }
        slider.is_pointer_button_down_on() || field.dragged()
    })
    .inner
}

fn toggle(ui: &mut Ui, is_on: &mut bool, short: &str, name: &str) {
    let button = ui.add(egui::Button::new(short).selected(*is_on));
    if button.clicked() {
        *is_on = !*is_on;
    }
    let is_on = *is_on;
    button.widget_info(|| WidgetInfo::selected(Role::Button, true, is_on, name));
    button.on_hover_text(name);
}

/// The name of an instrument, or its number if it has none.
fn name(text: &Text, number: usize, name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        let mut values = FluentArgs::new();
        values.set("number", number);
        text.get_with("play-instrument", &values)
    } else {
        name.to_owned()
    }
}

//! The Document Options dialog.
//!
//! Its settings do not reach a score yet, so only the interface proof opens it.

use egui::{Grid, Id, Key, Modal, Role, ScrollArea, TextEdit, Ui, UiBuilder, Vec2};
use melodia_model::Length;

use crate::{measure::Unit, text::Text};

const LIST_WIDTH: f32 = 176.0;
const NUMBER_WIDTH: f32 = 72.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Category {
    Beams,
    Fonts,
    MusicSpacing,
}

impl Category {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Beams, "options-beams"),
        (Self::Fonts, "options-fonts"),
        (Self::MusicSpacing, "options-spacing"),
    ];
}

/// The settings, each with the key of its name in the translation files.
#[derive(Clone, Debug, PartialEq)]
struct Settings {
    beam_style: usize,
    beam_sizes: [(&'static str, Length); 6],
    beam_rules: [(&'static str, bool); 8],
    fonts: Vec<(&'static str, String, u32)>,
    spacing_lengths: [(&'static str, Length); 6],
    spacing_ratio: u32,
    spacing_avoid: [(&'static str, bool); 12],
    spacing_manual: usize,
}

const BEAM_STYLES: [&str; 4] = [
    "beams-style-end",
    "beams-style-standard",
    "beams-style-extreme",
    "beams-style-flat",
];
const SPACING_MANUAL: [&str; 3] = [
    "spacing-manual-clear",
    "spacing-manual-ignore",
    "spacing-manual-keep",
];

impl Default for Settings {
    fn default() -> Self {
        let evpu = Length::from_evpu;
        let font = |name: &'static str, size| (name, "Finale Maestro".to_owned(), size);
        Self {
            beam_style: 0,
            beam_sizes: [
                ("beams-thickness", evpu(12)),
                ("beams-separation", evpu(18)),
                ("beams-slope", evpu(30)),
                ("beams-broken", evpu(24)),
                ("beams-middle-distance", evpu(12)),
                ("beams-stem-extension", evpu(0)),
            ],
            beam_rules: [
                ("beams-eighths-four-four", true),
                ("beams-rests", false),
                ("beams-over-rests", false),
                ("beams-half-stems", false),
                ("beams-within-space", false),
                ("beams-grace-notes", true),
                ("beams-split-secondary", true),
                ("beams-across-barlines", false),
            ],
            fonts: vec![
                font("fonts-music", 24),
                font("fonts-key", 24),
                font("fonts-clef", 24),
                font("fonts-time", 24),
                font("fonts-chord", 12),
                font("fonts-lyrics", 12),
                font("fonts-staff-names", 12),
                font("fonts-measure-numbers", 10),
                font("fonts-tuplet", 9),
                font("fonts-text", 12),
            ],
            spacing_lengths: [
                ("spacing-min-measure", evpu(140)),
                ("spacing-max-measure", evpu(1440)),
                ("spacing-min-notes", evpu(4)),
                ("spacing-min-ties", evpu(24)),
                ("spacing-before", evpu(24)),
                ("spacing-after", evpu(24)),
            ],
            spacing_ratio: 162,
            spacing_avoid: [
                ("spacing-accidentals", true),
                ("spacing-articulations", true),
                ("spacing-chords", true),
                ("spacing-clefs", true),
                ("spacing-expressions", false),
                ("spacing-hidden", false),
                ("spacing-ledger-lines", true),
                ("spacing-lyrics", true),
                ("spacing-notes", true),
                ("spacing-seconds", true),
                ("spacing-stems", false),
                ("spacing-unisons", true),
            ],
            spacing_manual: 0,
        }
    }
}

/// The dialog while it is open. It works on a copy until OK or Apply.
pub(crate) struct OptionsDialog {
    settings: Settings,
    draft: Settings,
    category: Category,
    unit: Unit,
    open: bool,
}

impl OptionsDialog {
    pub(crate) fn new() -> Self {
        Self {
            settings: Settings::default(),
            draft: Settings::default(),
            category: Category::Beams,
            unit: Unit::Evpu,
            open: false,
        }
    }

    pub(crate) fn open(&mut self) {
        self.draft = self.settings.clone();
        self.open = true;
    }

    pub(crate) fn show(&mut self, ctx: &egui::Context, text: &Text) {
        if !self.open {
            return;
        }
        // Enter means OK, unless it presses the button that has the focus.
        let enter = ctx.input(|input| input.key_pressed(Key::Enter))
            && (ctx.text_edit_focused() || ctx.memory(|memory| memory.focused().is_none()))
            && !egui::Popup::is_any_open(ctx);

        let id = Id::unique("document-options");
        let title = text.get("document-options-title");
        let area = Modal::default_area(id)
            .role(Role::Dialog)
            .accessible_name(title.clone());
        let margin = 16.0;
        let window = ctx.content_rect().size() - Vec2::splat(2.0 * margin + 16.0);
        let size = Vec2::new(740.0, 480.0).min(window);
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(margin);
        let dialog = Modal::new(id).area(area).frame(frame).show(ctx, |ui| {
            ui.set_width(size.x);
            ui.heading(title);
            ui.separator();
            let height = size.y - 90.0;
            ui.allocate_ui(Vec2::new(size.x, height), |ui| {
                ui.horizontal_top(|ui| {
                    self.categories(ui, text, height);
                    ui.add(egui::Separator::default().vertical());
                    let width = size.x - LIST_WIDTH - 44.0;
                    let layout = egui::Layout::top_down(egui::Align::Min);
                    ui.allocate_ui_with_layout(Vec2::new(width, height), layout, |ui| {
                        ui.set_width(width);
                        ScrollArea::vertical()
                            .id_salt(self.category_name())
                            .auto_shrink(false)
                            .max_height(height)
                            .show(ui, |ui| {
                                ui.set_width(width - 12.0);
                                self.page(ui, text);
                            });
                    });
                })
            });
            ui.separator();
            self.buttons(ui, text)
        });

        match dialog.inner {
            Some(Button::Ok) => self.close(true),
            Some(Button::Cancel) => self.close(false),
            Some(Button::Apply) => self.settings = self.draft.clone(),
            None if enter => self.close(true),
            // A click beside the dialog must not throw work away.
            None if dialog.should_close() && !dialog.backdrop_response.clicked() => {
                self.close(false);
            }
            None => {}
        }
    }

    fn close(&mut self, keep: bool) {
        if keep {
            self.settings = self.draft.clone();
        }
        self.open = false;
    }

    fn category_name(&self) -> &'static str {
        let found = Category::ALL
            .iter()
            .find(|(category, _)| *category == self.category);
        found.map_or("", |(_, name)| *name)
    }

    fn categories(&mut self, ui: &mut Ui, text: &Text, height: f32) {
        let builder = UiBuilder::new()
            .accessibility_role(Role::Group)
            .accessibility_label(text.get("options-categories"));
        ui.scope_builder(builder, |ui| {
            ui.set_width(LIST_WIDTH);
            ui.set_height(height);
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                for (category, name) in Category::ALL {
                    ui.selectable_value(&mut self.category, category, text.get(name));
                }
            });
        });
    }

    fn buttons(&mut self, ui: &mut Ui, text: &Text) -> Option<Button> {
        let mut pressed = None;
        ui.horizontal(|ui| {
            let label = ui.label(text.get("options-units"));
            egui::ComboBox::from_id_salt("units")
                .selected_text(text.get(self.unit.name()))
                .show_ui(ui, |ui| {
                    for unit in Unit::ALL {
                        ui.selectable_value(&mut self.unit, unit, text.get(unit.name()));
                    }
                })
                .response
                .labelled_by(label.id);
            if ui.button(text.get("options-reset")).clicked() {
                self.draft = Settings::default();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Right to left, so that Windows' usual order comes out.
                for (button, name) in [
                    (Button::Apply, "dialog-apply"),
                    (Button::Cancel, "dialog-cancel"),
                    (Button::Ok, "dialog-ok"),
                ] {
                    let widget = egui::Button::new(text.get(name)).min_size(Vec2::new(80.0, 0.0));
                    if ui.add(widget).clicked() {
                        pressed = Some(button);
                    }
                }
            });
        });
        pressed
    }

    fn page(&mut self, ui: &mut Ui, text: &Text) {
        let (draft, unit) = (&mut self.draft, self.unit);
        match self.category {
            Category::Beams => {
                choice(ui, text, "beams-style", &BEAM_STYLES, &mut draft.beam_style);
                lengths(ui, text, unit, "beams-sizes", &mut draft.beam_sizes);
                checks(ui, text, "beams-rules", &mut draft.beam_rules);
            }
            Category::Fonts => fonts(ui, text, &mut draft.fonts),
            Category::MusicSpacing => {
                lengths(
                    ui,
                    text,
                    unit,
                    "spacing-lengths",
                    &mut draft.spacing_lengths,
                );
                ui.horizontal(|ui| {
                    let label = ui.label(text.get("spacing-ratio"));
                    ui.add(
                        egui::DragValue::new(&mut draft.spacing_ratio)
                            .range(100..=300)
                            .suffix(" %"),
                    )
                    .labelled_by(label.id);
                });
                checks(ui, text, "spacing-avoid", &mut draft.spacing_avoid);
                choice(
                    ui,
                    text,
                    "spacing-manual",
                    &SPACING_MANUAL,
                    &mut draft.spacing_manual,
                );
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Button {
    Ok,
    Cancel,
    Apply,
}

/// A titled group of controls.
fn section<R>(ui: &mut Ui, text: &Text, name: &str, content: impl FnOnce(&mut Ui) -> R) {
    let title = text.get(name);
    let builder = UiBuilder::new()
        .id_salt(name)
        .accessibility_role(Role::Group)
        .accessibility_label(title.clone());
    ui.scope_builder(builder, |ui| {
        ui.strong(title);
        content(ui);
        ui.add_space(8.0);
    });
}

fn choice(ui: &mut Ui, text: &Text, name: &str, options: &[&str], picked: &mut usize) {
    section(ui, text, name, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (index, option) in options.iter().enumerate() {
                ui.radio_value(picked, index, text.get(option));
            }
        });
    });
}

fn checks(ui: &mut Ui, text: &Text, name: &str, items: &mut [(&'static str, bool)]) {
    section(ui, text, name, |ui| {
        Grid::new(name).num_columns(2).show(ui, |ui| {
            for row in items.chunks_mut(2) {
                for (name, on) in row {
                    ui.checkbox(on, text.get(name));
                }
                ui.end_row();
            }
        });
    });
}

fn lengths(ui: &mut Ui, text: &Text, unit: Unit, name: &str, items: &mut [(&'static str, Length)]) {
    section(ui, text, name, |ui| {
        Grid::new(name).num_columns(4).show(ui, |ui| {
            for row in items.chunks_mut(2) {
                for (name, length) in row {
                    let label = ui.label(text.get(name));
                    length_field(ui, text, unit, length).labelled_by(label.id);
                }
                ui.end_row();
            }
        });
    });
}

/// A field for a length, in any unit.
fn length_field(ui: &mut Ui, text: &Text, unit: Unit, length: &mut Length) -> egui::Response {
    let id = ui.next_auto_id();
    let typed = ui.data(|data| data.get_temp::<String>(id));
    let mut value = typed.unwrap_or_else(|| unit.format(*length, text.decimal()));
    let wrong = unit.parse(&value).is_none();
    let field = ui
        .scope(|ui| {
            if wrong {
                let color = ui.visuals().error_fg_color;
                ui.visuals_mut().selection.stroke.color = color;
            }
            ui.add(
                TextEdit::singleline(&mut value)
                    .id(id)
                    .min_size(Vec2::new(NUMBER_WIDTH, 0.0))
                    .desired_width(NUMBER_WIDTH)
                    .align(egui::Align2::LEFT_CENTER),
            )
        })
        .inner;
    if field.changed()
        && let Some(new) = unit.parse(&value)
    {
        *length = new;
    }
    // While someone types, show their text, not our way of writing it.
    let typing = field.has_focus();
    ui.data_mut(|data| {
        if typing {
            data.insert_temp(id, value);
        } else {
            data.remove::<String>(id);
        }
    });
    field
}

fn fonts(ui: &mut Ui, text: &Text, fonts: &mut [(&'static str, String, u32)]) {
    section(ui, text, "fonts-elements", |ui| {
        Grid::new("fonts")
            .num_columns(3)
            .striped(true)
            .show(ui, |ui| {
                for (name, family, size) in fonts {
                    let element = text.get(name);
                    ui.label(&element);
                    let mut values = fluent_bundle::FluentArgs::new();
                    values.set("element", element);
                    ui.add(TextEdit::singleline(family).desired_width(220.0))
                        .accessible_name(text.get_with("fonts-family", &values));
                    ui.add(egui::DragValue::new(size).range(1..=999).suffix(" pt"))
                        .accessible_name(text.get_with("fonts-size", &values));
                    ui.end_row();
                }
            });
    });
}

//! The dialog for page numbers.

use egui::{ComboBox, Context, DragValue, Grid};
use melodia_edit::{Command, LayoutEdit, NumberPlace, Numbering, numbering};
use melodia_model::{LayoutId, NumberStyle, PageSide};

use crate::{
    App,
    dialog::{self, Button},
};

const STYLES: [(NumberStyle, &str); 3] = [
    (NumberStyle::Arabic, "1, 2, 3"),
    (NumberStyle::Roman, "i, ii, iii"),
    (NumberStyle::LargeRoman, "I, II, III"),
];

/// The places to choose from: at which side, and whether at the bottom.
const PLACES: [(PageSide, bool, &str); 4] = [
    (PageSide::Outside, false, "numbers-outside-top"),
    (PageSide::Outside, true, "numbers-outside-bottom"),
    (PageSide::Centre, false, "numbers-centre-top"),
    (PageSide::Centre, true, "numbers-centre-bottom"),
];

/// No pages are left out beyond this.
const MOST_WITHOUT: u32 = 999;

/// The page numbers while someone changes them.
pub(crate) struct NumbersDialog {
    layout: LayoutId,
    numbering: Numbering,
    /// How they were, so that a place that is not in the list can stay.
    before: NumberPlace,
    without: u32,
}

const fn name(place: NumberPlace) -> &'static str {
    if let NumberPlace::None = place {
        return "numbers-none";
    }
    let NumberPlace::At { side, bottom, .. } = place else {
        return "numbers-kept";
    };
    match (side, bottom) {
        (PageSide::Outside, false) => PLACES[0].2,
        (PageSide::Outside, true) => PLACES[1].2,
        (PageSide::Centre, false) => PLACES[2].2,
        (PageSide::Centre, true) => PLACES[3].2,
        _ => "numbers-kept",
    }
}

impl App {
    pub(crate) fn open_numbers_dialog(&mut self) {
        let Some(layout) = self.open_layout() else {
            return;
        };
        let numbering = numbering(layout);
        let without = match numbering.place {
            NumberPlace::At { without, .. } => without,
            // The title page has none in most music.
            _ => 1,
        };
        self.numbers = Some(NumbersDialog {
            layout: layout.id,
            numbering,
            before: numbering.place,
            without,
        });
    }

    pub(crate) fn show_numbers_dialog(&mut self, ctx: &Context) {
        let Some(own) = &mut self.numbers else {
            return;
        };
        let text = &self.text;
        let pressed = dialog::show(ctx, text, "numbers", 400.0, |ui| {
            Grid::new("numbers").num_columns(2).show(ui, |ui| {
                let label = ui.label(text.get("numbers-first"));
                ui.add(DragValue::new(&mut own.numbering.first).range(-9_999..=9_999))
                    .labelled_by(label.id);
                ui.end_row();

                let label = ui.label(text.get("numbers-style"));
                let style = &mut own.numbering.style;
                let shown = STYLES.iter().find(|(other, _)| other == style);
                ComboBox::from_id_salt("numbers-style")
                    .width(200.0)
                    .selected_text(shown.map_or("", |(_, name)| name))
                    .show_ui(ui, |ui| {
                        for (value, name) in STYLES {
                            ui.selectable_value(style, value, name);
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();

                let label = ui.label(text.get("numbers-place"));
                let mut places = vec![NumberPlace::None];
                places.extend(PLACES.map(|(side, bottom, _)| NumberPlace::At {
                    side,
                    bottom,
                    without: own.without,
                }));
                if name(own.before) == "numbers-kept" {
                    places.insert(0, own.before);
                }
                let place = &mut own.numbering.place;
                ComboBox::from_id_salt("numbers-place")
                    .width(200.0)
                    .selected_text(text.get(name(*place)))
                    .show_ui(ui, |ui| {
                        for value in places {
                            ui.selectable_value(place, value, text.get(name(value)));
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();

                if let NumberPlace::At { without, .. } = place {
                    let label = ui.label(text.get("numbers-without"));
                    ui.add(DragValue::new(&mut own.without).range(0..=MOST_WITHOUT))
                        .labelled_by(label.id);
                    ui.end_row();
                    *without = own.without;
                }
            });
            ui.weak(text.get("numbers-hint"));
        });
        if pressed.is_none() {
            return;
        }
        let (layout, numbering) = (own.layout, own.numbering);
        self.numbers = None;
        if pressed != Some(Button::Cancel) {
            let edit = LayoutEdit::Numbering(numbering);
            self.edit(&Command::EditLayout { layout, edit });
        }
    }
}

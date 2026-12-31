//! The Page Format dialog: paper, margins and size of the score and its parts.

use egui::{Context, DragValue, Grid, Ui};
use melodia_edit::Command;
use melodia_model::{LayoutId, Length, PageFormat};

use crate::{
    App,
    dialog::{self, Button},
    feature::{Feature, OwnAction},
    measure::Unit,
    options::length_field,
    text::Text,
};

/// Names and sizes of paper, upright.
const PAPERS: [(&str, Length, Length); 8] = [
    ("A3", Length::from_mm(297), Length::from_mm(420)),
    ("A4", Length::from_mm(210), Length::from_mm(297)),
    ("A5", Length::from_mm(148), Length::from_mm(210)),
    ("B4", Length::from_mm(250), Length::from_mm(353)),
    ("B5", Length::from_mm(176), Length::from_mm(250)),
    ("Letter", Length::from_evpu(2448), Length::from_evpu(3168)),
    ("Legal", Length::from_evpu(2448), Length::from_evpu(4032)),
    ("Tabloid", Length::from_evpu(3168), Length::from_evpu(4896)),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    /// The score or the part that is open.
    Open,
    Parts,
    All,
}

impl Scope {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Open, "page-format-open"),
        (Self::Parts, "page-format-parts"),
        (Self::All, "page-format-all"),
    ];
}

pub(crate) struct PageDialog {
    page: PageFormat,
    unit: Unit,
    scope: Scope,
    /// The last try was refused.
    is_wrong: bool,
}

/// The paper of a size, and whether it lies on its side.
fn paper(page: &PageFormat) -> Option<&'static str> {
    // Finale rounds, and so do people.
    let near = |one: Length, other: Length| (one - other).abs() <= Length::from_mm(1);
    let papers = PAPERS.iter();
    let mut same = papers.filter(|(_, width, height)| {
        near(page.width.min(page.height), *width) && near(page.width.max(page.height), *height)
    });
    same.next().map(|(name, ..)| *name)
}

impl PageDialog {
    fn show(&mut self, ctx: &Context, text: &Text, has_parts: bool) -> Option<Button> {
        dialog::show(ctx, text, "page-format", 480.0, |ui| {
            self.paper(ui, text);
            ui.separator();
            self.margins(ui, text);
            ui.separator();
            Grid::new("music").num_columns(2).show(ui, |ui| {
                let label = ui.label(text.get("page-size"));
                let sizes = DragValue::new(&mut self.page.size).range(10..=400);
                ui.add(sizes.suffix(" %")).labelled_by(label.id);
                ui.end_row();
                let label = ui.label(text.get("page-indent"));
                length_field(ui, text, self.unit, &mut self.page.first_indent)
                    .labelled_by(label.id);
                ui.end_row();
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
                ui.end_row();
                if has_parts {
                    let label = ui.label(text.get("page-format-for"));
                    let named = Scope::ALL.iter().find(|(scope, _)| *scope == self.scope);
                    egui::ComboBox::from_id_salt("scope")
                        .width(220.0)
                        .selected_text(named.map_or(String::new(), |(_, name)| text.get(name)))
                        .show_ui(ui, |ui| {
                            for (scope, name) in Scope::ALL {
                                ui.selectable_value(&mut self.scope, scope, text.get(name));
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    ui.end_row();
                }
            });
            if self.is_wrong {
                let wrong = text.get("page-format-wrong");
                ui.colored_label(ui.visuals().error_fg_color, wrong);
            }
        })
    }

    fn paper(&mut self, ui: &mut Ui, text: &Text) {
        let page = &mut self.page;
        let is_wide = page.width > page.height;
        Grid::new("paper").num_columns(4).show(ui, |ui| {
            let label = ui.label(text.get("page-paper"));
            let own = paper(page);
            egui::ComboBox::from_id_salt("paper")
                .width(110.0)
                .selected_text(own.map_or_else(|| text.get("page-custom"), str::to_owned))
                .show_ui(ui, |ui| {
                    for (name, width, height) in PAPERS {
                        if ui.selectable_label(own == Some(name), name).clicked() {
                            (page.width, page.height) = (width, height);
                            if is_wide {
                                (page.width, page.height) = (height, width);
                            }
                        }
                    }
                })
                .response
                .labelled_by(label.id);
            for (name, wide) in [("page-portrait", false), ("page-landscape", true)] {
                if ui.radio(is_wide == wide, text.get(name)).clicked() && is_wide != wide {
                    std::mem::swap(&mut page.width, &mut page.height);
                }
            }
            ui.end_row();
            for (name, length) in [
                ("page-width", &mut page.width),
                ("page-height", &mut page.height),
            ] {
                let label = ui.label(text.get(name));
                length_field(ui, text, self.unit, length).labelled_by(label.id);
            }
            ui.end_row();
        });
    }

    fn margins(&mut self, ui: &mut Ui, text: &Text) {
        let (page, unit) = (&mut self.page, self.unit);
        let right = page.margins;
        let mut differs = page.left_pages.is_some();
        let table = |ui: &mut Ui, title: &str, own: &mut melodia_model::Margins| {
            let title = text.get(title);
            ui.label(&title);
            Grid::new(&title).num_columns(4).show(ui, |ui| {
                let all = [
                    ("margin-top", &mut own.top),
                    ("margin-bottom", &mut own.bottom),
                    ("margin-left", &mut own.left),
                    ("margin-right", &mut own.right),
                ];
                for (index, (name, length)) in all.into_iter().enumerate() {
                    let name = text.get(name);
                    ui.label(&name);
                    // Two tables may show at once.
                    length_field(ui, text, unit, length).accessible_name(format!("{title} {name}"));
                    if index % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        };
        let title = if differs {
            "margins-right-pages"
        } else {
            "margins"
        };
        table(ui, title, &mut page.margins);
        if ui
            .checkbox(&mut differs, text.get("margins-differ"))
            .changed()
        {
            // The inner margin stays the inner one.
            page.left_pages = differs.then_some(melodia_model::Margins {
                left: right.right,
                right: right.left,
                ..right
            });
        }
        if let Some(left) = &mut page.left_pages {
            table(ui, "margins-left-pages", left);
        }
        let mut has_top = page.first_page_top.is_some();
        ui.horizontal(|ui| {
            let label = ui.checkbox(&mut has_top, text.get("margins-first"));
            if label.changed() {
                page.first_page_top = has_top.then_some(page.margins.top);
            }
            if let Some(top) = &mut page.first_page_top {
                length_field(ui, text, unit, top).labelled_by(label.id);
            }
        });
    }
}

pub(crate) const PAGE_FORMAT: OwnAction = OwnAction::new("page-format", |app, _| {
    if app.proof.is_none() {
        app.open_page_dialog();
    }
});

pub(crate) const FEATURE: Feature = Feature {
    actions: &[&PAGE_FORMAT],
    show: |app, ui| app.show_page_dialog(ui.ctx()),
    forget: |app| app.page_dialog = None,
    ..Feature::NONE
};

impl App {
    pub(crate) fn open_page_dialog(&mut self) {
        let Some(layout) = self.open_layout() else {
            return;
        };
        self.page_dialog = Some(PageDialog {
            page: layout.page,
            unit: self.unit,
            scope: Scope::Open,
            is_wrong: false,
        });
    }

    fn show_page_dialog(&mut self, ctx: &Context) {
        let has_parts = self.has_parts();
        let Some(dialog) = &mut self.page_dialog else {
            return;
        };
        let Some(pressed) = dialog.show(ctx, &self.text, has_parts) else {
            return;
        };
        let (page, scope) = (dialog.page, dialog.scope);
        self.unit = dialog.unit;
        if pressed == Button::Cancel {
            self.page_dialog = None;
            return;
        }
        let layouts = self.editor.document().layouts.iter().map(|own| own.id);
        let pages: Vec<(LayoutId, PageFormat)> = match scope {
            Scope::Open => vec![(self.layout, page)],
            Scope::Parts => layouts.skip(1).map(|id| (id, page)).collect(),
            Scope::All => layouts.map(|id| (id, page)).collect(),
        };
        if self.edit(&Command::SetPages(pages)) {
            self.page_dialog = None;
        } else {
            self.refusal = None;
            if let Some(dialog) = &mut self.page_dialog {
                dialog.is_wrong = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_paper_in_both_directions() {
        let mut page = PageFormat::default();
        assert_eq!(paper(&page), Some("A4"));
        std::mem::swap(&mut page.width, &mut page.height);
        assert_eq!(paper(&page), Some("A4"));
        page.width = Length::from_mm(100);
        assert_eq!(paper(&page), None);
    }
}

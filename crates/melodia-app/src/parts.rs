//! Linked parts: which one is open, and the dialog that manages them.

use std::collections::BTreeSet;

use egui::{Context, Grid, ScrollArea, Ui};
use fluent_bundle::FluentArgs;
use melodia_edit::{Changed, Command, LayoutEdit, NewPart, PartEdit, missing_parts, parts};
use melodia_model::{Document, Element, Layout, LayoutId, PieceId, StaffId, Text as Words};

use crate::{
    App,
    dialog::{self, Button},
    feature::{Feature, OwnAction},
    file::Pages,
    text::Text,
};

/// The name of the score or of a part, as people see it.
pub(crate) fn name(text: &Text, document: &Document, layout: &Layout) -> String {
    name_in(
        document,
        layout,
        &text.get("part-score"),
        &text.get("part-unnamed"),
    )
}

/// The same, with what to call the score and a part without a name.
pub(crate) fn name_in(document: &Document, layout: &Layout, score: &str, unnamed: &str) -> String {
    let name = layout.name.to_plain();
    let is_score = document.score().is_some_and(|score| score.id == layout.id);
    // The model calls it so until someone gives it another name.
    if is_score && (name.trim().is_empty() || name == "Score") {
        score.to_owned()
    } else if name.trim().is_empty() {
        unnamed.to_owned()
    } else {
        name
    }
}

/// The score and the parts while someone changes the list of parts.
pub(crate) struct PartsDialog {
    parts: Vec<Draft>,
    chosen: usize,
}

struct Draft {
    edit: PartEdit,
    /// The name as it is typed.
    name: String,
}

impl Draft {
    fn new(edit: PartEdit) -> Self {
        let name = edit.part.name.to_plain();
        Self { edit, name }
    }

    fn is_empty(&self) -> bool {
        self.edit
            .part
            .staves
            .iter()
            .all(|(_, staves)| staves.is_empty())
    }

    fn finish(self) -> PartEdit {
        let mut edit = self.edit;
        // A name keeps its fonts unless it is typed anew.
        if edit.part.name.to_plain() != self.name {
            edit.part.name = Words::from(self.name.trim());
        }
        edit.part.staves.retain(|(_, staves)| !staves.is_empty());
        edit
    }
}

impl PartsDialog {
    fn new(document: &Document, open: LayoutId) -> Self {
        let parts: Vec<Draft> = parts(document).into_iter().map(Draft::new).collect();
        let is_open = |part: &Draft| part.edit.layout == Some(open);
        let chosen = parts.iter().position(is_open).unwrap_or(0);
        Self { parts, chosen }
    }

    fn show(&mut self, ctx: &Context, text: &Text, document: &Document) -> Option<Button> {
        dialog::show(ctx, text, "parts", 560.0, |ui| {
            ui.columns(2, |sides| {
                let [left, right] = sides else {
                    return;
                };
                self.list(left, text, document);
                self.details(right, text, document);
            });
            if self.parts.iter().any(Draft::is_empty) {
                let wrong = text.get("parts-without-staves");
                ui.colored_label(ui.visuals().error_fg_color, wrong);
            }
        })
    }

    fn list(&mut self, ui: &mut Ui, text: &Text, document: &Document) {
        ui.label(text.get("parts-list"));
        ScrollArea::vertical()
            .id_salt("parts")
            .auto_shrink([false, false])
            .max_height(260.0)
            .show(ui, |ui| {
                if self.parts.is_empty() {
                    ui.add(egui::Label::new(text.get("parts-none")).wrap());
                }
                for (index, part) in self.parts.iter().enumerate() {
                    let name = if part.name.trim().is_empty() {
                        text.get("part-unnamed")
                    } else {
                        part.name.clone()
                    };
                    let item =
                        ui.push_id(index, |ui| ui.selectable_label(index == self.chosen, name));
                    if item.inner.clicked() {
                        self.chosen = index;
                    }
                }
            });
        let count = self.parts.len();
        let missing = missing(document, &self.parts);
        ui.horizontal_wrapped(|ui| {
            let button = |ui: &mut Ui, name, on: bool| {
                let button = egui::Button::new(text.get(name));
                ui.add_enabled(on, button).clicked()
            };
            if button(ui, "parts-generate", !missing.is_empty()) {
                self.chosen = count;
                let new = missing.into_iter();
                let new = new.map(|part| Draft::new(PartEdit { layout: None, part }));
                self.parts.extend(new);
            }
            if button(ui, "parts-new", true) {
                self.chosen = count;
                self.parts.push(Draft {
                    edit: PartEdit {
                        layout: None,
                        part: NewPart {
                            name: Words::default(),
                            staves: Vec::new(),
                        },
                    },
                    name: String::new(),
                });
            }
            let chosen = self.chosen;
            if button(ui, "parts-delete", chosen < count) {
                self.parts.remove(chosen);
                self.chosen = chosen.min(self.parts.len().saturating_sub(1));
            }
            if button(ui, "parts-up", chosen > 0 && chosen < count) {
                self.parts.swap(chosen, chosen - 1);
                self.chosen -= 1;
            }
            if button(ui, "parts-down", chosen + 1 < count) {
                self.parts.swap(chosen, chosen + 1);
                self.chosen += 1;
            }
        });
    }

    fn details(&mut self, ui: &mut Ui, text: &Text, document: &Document) {
        let Some(part) = self.parts.get_mut(self.chosen) else {
            return;
        };
        Grid::new("part").num_columns(2).show(ui, |ui| {
            let label = ui.label(text.get("parts-name"));
            let field = egui::TextEdit::singleline(&mut part.name)
                .id_salt("part-name")
                .desired_width(180.0);
            ui.add(field).labelled_by(label.id);
            ui.end_row();
        });
        ui.label(text.get("parts-staves"));
        ScrollArea::vertical()
            .id_salt("staves")
            .auto_shrink([false, false])
            .max_height(260.0)
            .show(ui, |ui| {
                for (number, piece) in document.pieces.iter().enumerate() {
                    if document.pieces.len() > 1 {
                        let title = piece.info.title.trim();
                        let mut values = FluentArgs::new();
                        values.set("number", number + 1);
                        ui.strong(if title.is_empty() {
                            text.get_with("parts-piece", &values)
                        } else {
                            title.to_owned()
                        });
                    }
                    let order: Vec<StaffId> = piece.staves.iter().map(|staff| staff.id).collect();
                    for (place, &staff) in order.iter().enumerate() {
                        let staves = &mut part.edit.part.staves;
                        let mut is_shown = staves
                            .iter()
                            .any(|(id, own)| *id == piece.id && own.contains(&staff));
                        let name = staff_name(text, document, piece.id, staff, place);
                        let click = ui.push_id(staff, |ui| ui.checkbox(&mut is_shown, name));
                        if click.inner.changed() {
                            set(staves, piece.id, staff, is_shown, &order);
                        }
                    }
                }
            });
    }

    /// The parts as they were left, unless one of them shows nothing.
    fn finish(&mut self) -> Option<Vec<PartEdit>> {
        if let Some(empty) = self.parts.iter().position(Draft::is_empty) {
            self.chosen = empty;
            return None;
        }
        let parts = std::mem::take(&mut self.parts).into_iter();
        Some(parts.map(Draft::finish).collect())
    }
}

/// A part for every instrument that has none in the list either.
fn missing(document: &Document, list: &[Draft]) -> Vec<NewPart> {
    let there = list.iter().map(|part| NewPart {
        name: Words::from(part.name.trim()),
        staves: part.edit.part.staves.clone(),
    });
    missing_parts(document, &there.collect::<Vec<_>>())
}

/// Adds a staff to a part, at its place in the score, or takes it out.
fn set(
    staves: &mut Vec<(PieceId, Vec<StaffId>)>,
    piece: PieceId,
    staff: StaffId,
    is_shown: bool,
    order: &[StaffId],
) {
    let index = staves.iter().position(|(id, _)| *id == piece);
    let index = index.unwrap_or_else(|| {
        staves.push((piece, Vec::new()));
        staves.len() - 1
    });
    let own = &mut staves[index].1;
    if is_shown {
        let place = |id: &StaffId| order.iter().position(|other| other == id);
        let after = own.iter().position(|other| place(other) > place(&staff));
        own.insert(after.unwrap_or(own.len()), staff);
    } else {
        own.retain(|other| *other != staff);
    }
}

/// The name of the instrument, with a number if it has more than one staff.
fn staff_name(
    text: &Text,
    document: &Document,
    piece: PieceId,
    staff: StaffId,
    place: usize,
) -> String {
    let instrument = document
        .piece(piece)
        .and_then(|piece| piece.instrument_of(staff));
    let name = instrument
        .map(|own| own.name.to_plain())
        .unwrap_or_default();
    let mut values = FluentArgs::new();
    if name.trim().is_empty() {
        values.set("number", place + 1);
        return text.get_with("parts-staff", &values);
    }
    let staves = instrument
        .map(|own| own.staves.as_slice())
        .unwrap_or_default();
    if staves.len() < 2 {
        return name;
    }
    let number = staves.iter().position(|other| *other == staff).unwrap_or(0) + 1;
    values.set("name", name);
    values.set("number", number);
    text.get_with("parts-staff-of", &values)
}

pub(crate) const MANAGE_PARTS: OwnAction = OwnAction::new("parts-manage", |app, _| {
    if app.proof.is_none() {
        app.open_parts_dialog();
    }
});
pub(crate) const LINK_AGAIN: OwnAction = OwnAction {
    is_possible: |app| !app.moved_in_part().is_empty(),
    ..OwnAction::new("part-link-again", |app, _| app.link_again())
};

pub(crate) const FEATURE: Feature = Feature {
    actions: &[&MANAGE_PARTS, &LINK_AGAIN],
    show: |app, ui| app.show_parts_dialog(ui.ctx()),
    forget: |app| (app.last_layout, app.parts_dialog) = (None, None),
    ..Feature::NONE
};

impl App {
    /// The score, or the part that is open.
    pub(crate) fn open_layout(&self) -> Option<&Layout> {
        let document = self.editor.document();
        document.layout(self.layout).or_else(|| document.score())
    }

    /// Whether the open pages are those of a part.
    pub(crate) fn is_part(&self) -> bool {
        let score = self.editor.document().score().map(|score| score.id);
        self.open_layout().map(|layout| layout.id) != score
    }

    /// Shows the score or a part.
    pub(crate) fn show_layout(&mut self, layout: LayoutId) {
        if layout == self.layout || self.proof.is_some() {
            return;
        }
        self.last_layout = Some(self.layout);
        self.placing.forget();
        self.layout = layout;
        let document = self.editor.document();
        self.pages = Pages::new(document, layout);
        self.edited = None;
        self.strips_edited = Some(Changed::Everything);
        self.page_view.show_new_score();
        self.scroll_view.show_new_score();
        self.refusal = None;
        self.keep_to_layout();
        self.reveals = true;
    }

    /// Goes back to the score when the open part is gone, and brings the tools
    /// to a staff that can be seen.
    pub(crate) fn keep_to_layout(&mut self) {
        if self.proof.is_some() {
            return;
        }
        let document = self.editor.document();
        if document.layout(self.layout).is_none()
            && let Some(score) = document.score()
        {
            let score = score.id;
            self.show_layout(score);
            return;
        }
        let shown = shown_staves(self.editor.document(), self.layout);
        if let Some(staves) = &shown
            && let Some(&first) = staves.first()
        {
            let is_hidden = |staff: StaffId| !staves.contains(&staff);
            let caret = self.simple.caret();
            if self.is_writing() && caret.is_some_and(|caret| is_hidden(caret.place.staff)) {
                self.simple.go_to_staff(&self.editor, first);
            }
            let frame = self.speedy.frame();
            if self.is_speedy() && frame.is_some_and(|frame| is_hidden(frame.staff)) {
                self.speedy.go_to_staff(&self.editor, first);
            }
        }
        self.selecting.show_only(shown);
    }

    /// Goes to the next or the one before, around the end.
    pub(crate) fn step_layout(&mut self, forwards: bool) {
        let layouts = &self.editor.document().layouts;
        let count = layouts.len();
        let open = layouts.iter().position(|layout| layout.id == self.layout);
        if let Some(open) = open {
            let step = if forwards { 1 } else { count - 1 };
            let next = layouts[(open + step) % count].id;
            self.show_layout(next);
        }
    }

    pub(crate) fn has_parts(&self) -> bool {
        self.editor.document().layouts.len() > 1
    }

    /// The part that was open before, if it is still there.
    pub(crate) fn last_layout(&self) -> Option<LayoutId> {
        let last = self.last_layout?;
        self.editor.document().layout(last).map(|layout| layout.id)
    }

    /// Lets someone choose the score or a part.
    pub(crate) fn layout_items(&self, ui: &mut Ui) -> Option<LayoutId> {
        let mut chosen = None;
        let document = self.editor.document();
        let below = ui.ctx().content_rect().height() * 0.7;
        ScrollArea::vertical().max_height(below).show(ui, |ui| {
            for layout in &document.layouts {
                let name = name(&self.text, document, layout);
                let is_open = layout.id == self.layout;
                let item = ui.push_id(layout.id, |ui| {
                    ui.add(egui::Button::selectable(is_open, name))
                });
                if item.inner.clicked() {
                    chosen = Some(layout.id);
                    ui.close();
                }
            }
        });
        chosen
    }

    /// What was moved in the open part itself, in the selected music or
    /// anywhere if none is selected.
    pub(crate) fn moved_in_part(&self) -> BTreeSet<Element> {
        if self.proof.is_some() || !self.is_part() {
            return BTreeSet::new();
        }
        let region = self.selecting.region(&self.editor);
        let region = region.filter(|_| self.is_selecting());
        melodia_edit::moved(self.editor.document(), self.layout, region.as_ref())
    }

    /// Lets things follow the score again that were moved in the open part.
    pub(crate) fn link_again(&mut self) {
        let moved = self.moved_in_part();
        if !moved.is_empty() {
            self.edit_layout_all(vec![LayoutEdit::PutBack(moved.into_iter().collect())]);
        }
    }

    pub(crate) fn open_parts_dialog(&mut self) {
        self.parts_dialog = Some(PartsDialog::new(self.editor.document(), self.layout));
    }

    fn show_parts_dialog(&mut self, ctx: &Context) {
        let Some(dialog) = &mut self.parts_dialog else {
            return;
        };
        match dialog.show(ctx, &self.text, self.editor.document()) {
            None => {}
            Some(Button::Cancel) => self.parts_dialog = None,
            Some(_) => {
                if let Some(parts) = dialog.finish() {
                    self.parts_dialog = None;
                    self.edit(&Command::SetParts(parts));
                }
            }
        }
    }
}

/// The staves that a part shows, or nothing if it shows all of them.
fn shown_staves(document: &Document, layout: LayoutId) -> Option<Vec<StaffId>> {
    let layout = document.layout(layout)?;
    let mut is_all = true;
    let mut shown = Vec::new();
    for piece in &document.pieces {
        let own = layout.pieces.get(&piece.id);
        if own.is_some_and(|own| own.excluded) {
            is_all = false;
        } else if let Some(staves) = own.and_then(|own| own.staves.as_ref()) {
            is_all &= staves.len() == piece.staves.len();
            shown.extend(staves);
        } else {
            shown.extend(piece.staves.iter().map(|staff| staff.id));
        }
    }
    (!is_all).then_some(shown)
}

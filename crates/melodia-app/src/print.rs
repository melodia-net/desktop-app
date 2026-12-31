//! Printing: the dialog, and what the program around the app has to do.

use std::{collections::BTreeMap, sync::Arc};

use egui::{Context, DragValue, Grid, ScrollArea, Ui};
use fluent_bundle::FluentArgs;
use melodia_engrave::Page;
use melodia_model::{Layout, LayoutId, Length};

use crate::{
    App, News,
    choice::Choice,
    dialog::{self, Button},
    file::Inbox,
    parts,
    recipe::lay_out,
    text::Text,
};

/// What to print, and how.
pub struct PrintJob {
    /// One of the names from [`Printers::list`].
    pub printer: String,
    /// What the printer's queue shows.
    pub title: String,
    /// How often to print all pages.
    pub copies: u16,
    /// Makes pages larger or smaller to fill the paper.
    pub fit: bool,
    /// Lays out the pages, in the order to print them. It may take its time, so
    /// call it on another thread.
    pub pages: Box<dyn FnOnce() -> Vec<Page> + Send>,
}

/// The printers of the computer that Melodia runs on.
pub trait Printers {
    /// Their names, the default one first.
    fn list(&self) -> Vec<String>;

    /// Shows the printer's own dialog, for its trays or both sides of the paper.
    /// It starts with paper for pages of this width and height, and must not wait
    /// for the answer.
    fn set_up(&self, printer: &str, page: (Length, Length));

    /// Prints one after the other on another thread, and tells the inbox under
    /// this name when all are done. A job may turn out to have no pages.
    fn print(&self, name: &str, jobs: Vec<PrintJob>, inbox: Inbox);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sides {
    #[default]
    Both,
    Odd,
    Even,
}

impl Sides {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Both, "print-both"),
        (Self::Odd, "print-odd"),
        (Self::Even, "print-even"),
    ];

    /// Whether to print a page, counted from 0.
    fn has(self, index: usize) -> bool {
        match self {
            Self::Both => true,
            Self::Odd => index.is_multiple_of(2),
            Self::Even => !index.is_multiple_of(2),
        }
    }
}

/// What someone chose. It keeps the choices for the next time.
#[derive(Clone, Debug)]
pub(crate) struct PrintDialog {
    is_open: bool,
    printers: Vec<String>,
    printer: String,
    copies: u16,
    pages: Choice,
    sides: Sides,
    reverse: bool,
    fit: bool,
    /// Prints the score and the parts instead of what is open.
    all: bool,
    /// How often to print the score and each part, if not once.
    each: BTreeMap<LayoutId, u16>,
}

impl Default for PrintDialog {
    fn default() -> Self {
        Self {
            is_open: false,
            printers: Vec::new(),
            printer: String::new(),
            copies: 1,
            pages: Choice::default(),
            sides: Sides::Both,
            reverse: false,
            fit: false,
            all: false,
            each: BTreeMap::new(),
        }
    }
}

impl PrintDialog {
    fn open(&mut self, printers: Vec<String>) {
        self.is_open = true;
        if !printers.contains(&self.printer) {
            self.printer = printers.first().cloned().unwrap_or_default();
        }
        self.printers = printers;
    }

    /// The pages in the order to print them.
    fn order(&self, current: usize, count: usize) -> Option<Vec<usize>> {
        let pages = sort(self.pages.pages(current, count)?, self.sides, self.reverse);
        (!pages.is_empty()).then_some(pages)
    }

    fn copies_of(&self, layout: LayoutId) -> u16 {
        self.each.get(&layout).copied().unwrap_or(1)
    }

    /// Another score has other parts.
    pub(crate) fn forget_parts(&mut self) {
        self.each.clear();
    }

    /// Lets someone choose between what is open and all parts, with copies for
    /// each.
    fn show_parts(&mut self, ui: &mut Ui, text: &Text, open: &str, parts: &[(LayoutId, String)]) {
        let mut values = FluentArgs::new();
        values.set("name", open);
        ui.radio_value(&mut self.all, false, text.get_with("print-only", &values));
        ui.radio_value(&mut self.all, true, text.get("print-all"));
        if !self.all {
            return;
        }
        ui.label(text.get("print-each"));
        ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
            Grid::new("parts").num_columns(2).show(ui, |ui| {
                for (layout, name) in parts {
                    let label = ui.label(name);
                    let copies = self.each.entry(*layout).or_insert(1);
                    ui.add(DragValue::new(copies).range(0..=999))
                        .labelled_by(label.id);
                    ui.end_row();
                }
            });
        });
        if parts.iter().all(|(layout, _)| self.copies_of(*layout) == 0) {
            let nothing = text.get("print-no-copies");
            ui.colored_label(ui.visuals().error_fg_color, nothing);
        }
    }

    /// Returns the button pressed, and whether to show the printer's own dialog.
    fn show(
        &mut self,
        ctx: &Context,
        text: &Text,
        (current, count): (usize, usize),
        open: &str,
        parts: &[(LayoutId, String)],
    ) -> (Option<Button>, bool) {
        let all = self.all && parts.len() > 1;
        let mut set_up = false;
        let pressed = dialog::show(ctx, text, "print", 440.0, |ui| {
            if self.printers.is_empty() {
                ui.label(text.get("print-no-printer"));
                return;
            }
            let label = ui.label(text.get("print-printer"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("printer")
                    .width(280.0)
                    .truncate()
                    .selected_text(&self.printer)
                    .show_ui(ui, |ui| {
                        for printer in &self.printers {
                            ui.selectable_value(&mut self.printer, printer.clone(), printer);
                        }
                    })
                    .response
                    .labelled_by(label.id);
                set_up = ui.button(text.get("print-set-up")).clicked();
            });
            ui.separator();
            if parts.len() > 1 {
                self.show_parts(ui, text, open, parts);
                ui.separator();
            }
            if !all {
                self.pages.show(ui, text, count);
                ui.separator();
            }
            Grid::new("print").num_columns(2).show(ui, |ui| {
                let label = ui.label(text.get("print-sides"));
                let named = Sides::ALL.iter().find(|(sides, _)| *sides == self.sides);
                egui::ComboBox::from_id_salt("sides")
                    .width(200.0)
                    .selected_text(named.map_or(String::new(), |(_, name)| text.get(name)))
                    .show_ui(ui, |ui| {
                        for (sides, name) in Sides::ALL {
                            ui.selectable_value(&mut self.sides, sides, text.get(name));
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();
                if !all {
                    let label = ui.label(text.get("print-copies"));
                    ui.add(DragValue::new(&mut self.copies).range(1..=999))
                        .labelled_by(label.id);
                    ui.end_row();
                }
            });
            let has_some = |pages: Vec<usize>| pages.iter().any(|index| self.sides.has(*index));
            let pages = self.pages.pages(current, count);
            if !all && pages.is_some_and(|pages| !has_some(pages)) {
                let nothing = text.get("print-nothing");
                ui.colored_label(ui.visuals().error_fg_color, nothing);
            }
            ui.checkbox(&mut self.reverse, text.get("print-reverse"));
            ui.checkbox(&mut self.fit, text.get("print-fit"));
        });
        (pressed, set_up)
    }
}

impl App {
    pub(crate) fn open_print_dialog(&mut self) {
        if let Some(printers) = &self.printers {
            self.print_dialog.open(printers.list());
        }
    }

    pub(crate) fn show_print_dialog(&mut self, ctx: &Context) {
        let Some(printers) = &self.printers else {
            return;
        };
        if !self.print_dialog.is_open {
            return;
        }
        let (current, count) = (self.page_view.current_page(), self.pages.all().len());
        let document = self.editor.document();
        let named = |layout: &Layout| parts::name(&self.text, document, layout);
        let open = self.open_layout().map(named).unwrap_or_default();
        let list = document.layouts.iter();
        let list: Vec<_> = list.map(|layout| (layout.id, named(layout))).collect();
        let (pressed, set_up) =
            self.print_dialog
                .show(ctx, &self.text, (current, count), &open, &list);
        if set_up && let Some(page) = self.pages.all().first() {
            printers.set_up(&self.print_dialog.printer, (page.width, page.height));
        }
        let dialog = &mut self.print_dialog;
        match pressed {
            None => {}
            Some(Button::Cancel) => dialog.is_open = false,
            Some(_) if dialog.printers.is_empty() => dialog.is_open = false,
            Some(_) => {
                let is_all = dialog.all && list.len() > 1;
                let order = dialog.order(current, count);
                let jobs: Vec<PrintJob> = if is_all {
                    let copies =
                        |(layout, name)| (layout, name, self.print_dialog.copies_of(layout));
                    let wanted = list
                        .into_iter()
                        .map(copies)
                        .filter(|(.., copies)| *copies > 0);
                    wanted
                        .map(|(layout, name, copies)| {
                            let title = format!("{} - {name}", self.suggested_name());
                            self.print_job(layout, title, copies, None)
                        })
                        .collect()
                } else if order.is_some() {
                    let copies = self.print_dialog.copies;
                    vec![self.print_job(self.layout, self.suggested_part_name(), copies, order)]
                } else {
                    Vec::new()
                };
                if jobs.is_empty() {
                    return;
                }
                let name = if is_all {
                    self.suggested_name()
                } else {
                    self.suggested_part_name()
                };
                self.print_dialog.is_open = false;
                self.news = Some(News::busy("status-printing", &name));
                printers.print(&name, jobs, self.inbox.clone());
            }
        }
    }

    /// Prints the pages in this order, or else all that the dialog allows.
    fn print_job(
        &self,
        layout: LayoutId,
        title: String,
        copies: u16,
        order: Option<Vec<usize>>,
    ) -> PrintJob {
        let dialog = &self.print_dialog;
        let (sides, reverse) = (dialog.sides, dialog.reverse);
        let document = Arc::clone(self.editor.document());
        PrintJob {
            printer: dialog.printer.clone(),
            title,
            copies,
            fit: dialog.fit,
            pages: Box::new(move || {
                let pages = lay_out(&document, layout);
                let all = || sort((0..pages.len()).collect(), sides, reverse);
                let order = order.unwrap_or_else(all);
                let page = |index: usize| pages.get(index).cloned();
                order.into_iter().filter_map(page).collect()
            }),
        }
    }
}

/// Keeps the odd or the even pages, in the order to print them.
fn sort(mut pages: Vec<usize>, sides: Sides, reverse: bool) -> Vec<usize> {
    pages.retain(|index| sides.has(*index));
    if reverse {
        pages.reverse();
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_pages_are_the_first_and_every_second() {
        let mut dialog = PrintDialog {
            sides: Sides::Odd,
            ..Default::default()
        };
        assert_eq!(dialog.order(0, 5), Some(vec![0, 2, 4]));
        dialog.reverse = true;
        assert_eq!(dialog.order(0, 5), Some(vec![4, 2, 0]));
        dialog.sides = Sides::Even;
        assert_eq!(dialog.order(0, 5), Some(vec![3, 1]));
        assert_eq!(dialog.order(0, 1), None, "there is no even page");
    }
}

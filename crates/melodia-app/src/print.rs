//! Printing: the dialog, and what the program around the app has to do.

use std::sync::Arc;

use egui::{Context, DragValue, Grid};
use melodia_engrave::Page;
use melodia_model::Length;

use crate::{
    App, News,
    choice::Choice,
    dialog::{self, Button},
    file::Inbox,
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

    /// Prints on another thread, and tells the inbox when it is done.
    fn print(&self, job: PrintJob, inbox: Inbox);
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
        let mut pages = self.pages.pages(current, count)?;
        pages.retain(|index| self.sides.has(*index));
        if self.reverse {
            pages.reverse();
        }
        (!pages.is_empty()).then_some(pages)
    }

    /// Returns the button pressed, and whether to show the printer's own dialog.
    fn show(
        &mut self,
        ctx: &Context,
        text: &Text,
        current: usize,
        count: usize,
    ) -> (Option<Button>, bool) {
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
            self.pages.show(ui, text, count);
            ui.separator();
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
                let label = ui.label(text.get("print-copies"));
                ui.add(DragValue::new(&mut self.copies).range(1..=999))
                    .labelled_by(label.id);
                ui.end_row();
            });
            let has_some = |pages: Vec<usize>| pages.iter().any(|index| self.sides.has(*index));
            if self
                .pages
                .pages(current, count)
                .is_some_and(|pages| !has_some(pages))
            {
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
        let (pressed, set_up) = self.print_dialog.show(ctx, &self.text, current, count);
        if set_up && let Some(page) = self.pages.all().first() {
            printers.set_up(&self.print_dialog.printer, (page.width, page.height));
        }
        let dialog = &mut self.print_dialog;
        match pressed {
            None => {}
            Some(Button::Cancel) => dialog.is_open = false,
            Some(_) if dialog.printers.is_empty() => dialog.is_open = false,
            Some(_) => {
                let Some(order) = dialog.order(current, count) else {
                    return;
                };
                dialog.is_open = false;
                let job = PrintJob {
                    printer: dialog.printer.clone(),
                    title: self.suggested_name(),
                    copies: self.print_dialog.copies,
                    fit: self.print_dialog.fit,
                    pages: self.pages_to_print(order),
                };
                self.news = Some(News::busy("status-printing", &job.title));
                printers.print(job, self.inbox.clone());
            }
        }
    }

    fn pages_to_print(&self, order: Vec<usize>) -> Box<dyn FnOnce() -> Vec<Page> + Send> {
        let document = Arc::clone(self.editor.document());
        Box::new(move || {
            let pages = melodia_engrave::layout(&document);
            let page = |index: usize| pages.get(index).cloned();
            order.into_iter().filter_map(page).collect()
        })
    }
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

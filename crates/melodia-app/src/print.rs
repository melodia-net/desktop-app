//! Printing: the dialog, and what the program around the app has to do.

use std::{collections::BTreeMap, sync::Arc};

use egui::{Context, DragValue, Grid, ScrollArea, Ui};
use fluent_bundle::FluentArgs;
use melodia_engrave::{Page, booklet};
use melodia_model::{Layout, LayoutId, Length};

use crate::{
    App, News,
    choice::Choice,
    dialog::{self, Button},
    feature::Feature,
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
    /// The paper to print on, if it is not as large as the pages.
    pub paper: Option<(Length, Length)>,
    /// Prints on both sides of the paper, which is turned over at a short edge.
    pub both_sides: bool,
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

/// How pages are put on the sides of the paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sheets {
    /// One on each side.
    #[default]
    Single,
    /// Two on each side, to fold. The paper is as large as a page.
    Smaller,
    /// The same on paper twice as large.
    Full,
}

impl Sheets {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Single, "print-single"),
        (Self::Smaller, "print-booklet"),
        (Self::Full, "print-booklet-full"),
    ];

    /// The paper for pages of this size.
    fn paper(self, (width, height): (Length, Length)) -> (Length, Length) {
        match self {
            Self::Single => (width, height),
            Self::Smaller => (height, width),
            Self::Full => (width * 2, height),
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
    sheets: Sheets,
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
            sheets: Sheets::Single,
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

    /// The chosen pages, if anything of them would be printed.
    fn chosen(&self, current: usize, count: usize) -> Option<Vec<usize>> {
        let pages = self.pages.pages(current, count)?;
        self.prints(&pages).then_some(pages)
    }

    /// Whether something is on paper for these pages. Every booklet has fronts
    /// and backs.
    fn prints(&self, pages: &[usize]) -> bool {
        let is_booklet = self.sheets != Sheets::Single;
        !pages.is_empty() && (is_booklet || pages.iter().any(|index| self.sides.has(*index)))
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
                let label = ui.label(text.get("print-sheets"));
                let named = Sheets::ALL.iter().find(|(own, _)| *own == self.sheets);
                egui::ComboBox::from_id_salt("sheets")
                    .width(280.0)
                    .selected_text(named.map_or(String::new(), |(_, name)| text.get(name)))
                    .show_ui(ui, |ui| {
                        for (sheets, name) in Sheets::ALL {
                            ui.selectable_value(&mut self.sheets, sheets, text.get(name));
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();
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
            let pages = self.pages.pages(current, count);
            if !all && pages.is_some_and(|pages| !self.prints(&pages)) {
                let nothing = text.get("print-nothing");
                ui.colored_label(ui.visuals().error_fg_color, nothing);
            }
            ui.checkbox(&mut self.reverse, text.get("print-reverse"));
            if self.sheets == Sheets::Single {
                ui.checkbox(&mut self.fit, text.get("print-fit"));
            } else {
                ui.label(text.get("print-booklet-how"));
            }
        });
        (pressed, set_up)
    }
}

pub(crate) const FEATURE: Feature = Feature {
    show: |app, ui| app.show_print_dialog(ui.ctx()),
    forget: |app| app.print_dialog.forget_parts(),
    ..Feature::NONE
};

impl App {
    pub(crate) fn open_print_dialog(&mut self) {
        if let Some(printers) = &self.printers {
            self.print_dialog.open(printers.list());
        }
    }

    fn show_print_dialog(&mut self, ctx: &Context) {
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
            let dialog = &self.print_dialog;
            let paper = dialog.sheets.paper((page.width, page.height));
            printers.set_up(&dialog.printer, paper);
        }
        let dialog = &mut self.print_dialog;
        match pressed {
            None => {}
            Some(Button::Cancel) => dialog.is_open = false,
            Some(_) if dialog.printers.is_empty() => dialog.is_open = false,
            Some(_) => {
                let is_all = dialog.all && list.len() > 1;
                let order = dialog.chosen(current, count);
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

    /// Prints these pages of a layout, or else all that the dialog allows.
    fn print_job(
        &self,
        layout: LayoutId,
        title: String,
        copies: u16,
        chosen: Option<Vec<usize>>,
    ) -> PrintJob {
        let dialog = &self.print_dialog;
        let (sides, reverse, sheets) = (dialog.sides, dialog.reverse, dialog.sheets);
        let is_booklet = sheets != Sheets::Single;
        let page = self.editor.document().layout(layout).map(|own| &own.page);
        let page = page.filter(|_| is_booklet);
        let document = Arc::clone(self.editor.document());
        PrintJob {
            printer: dialog.printer.clone(),
            title,
            copies,
            fit: dialog.fit || is_booklet,
            paper: page.map(|page| sheets.paper((page.width, page.height))),
            both_sides: is_booklet && sides == Sides::Both,
            pages: Box::new(move || {
                let pages = lay_out(&document, layout);
                let Some(chosen) = chosen else {
                    return arrange(pages.into_iter().enumerate(), sheets, sides, reverse);
                };
                let page = |index: usize| Some((index, pages.get(index)?.clone()));
                let chosen = chosen.into_iter().filter_map(page);
                arrange(chosen, sheets, sides, reverse)
            }),
        }
    }
}

/// What to print of numbered pages, in this order. Of a booklet, odd and even
/// mean the fronts and the backs of its sheets.
fn arrange(
    pages: impl Iterator<Item = (usize, Page)>,
    sheets: Sheets,
    sides: Sides,
    reverse: bool,
) -> Vec<Page> {
    let mut pages: Vec<(usize, Page)> = if sheets == Sheets::Single {
        pages.collect()
    } else {
        let sides = booklet(pages.map(|(_, page)| page).collect());
        sides.into_iter().enumerate().collect()
    };
    pages.retain(|(index, _)| sides.has(*index));
    if reverse {
        pages.reverse();
    }
    pages.into_iter().map(|(_, page)| page).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(number: usize) -> (usize, Page) {
        let height = Length::from_mm(i32::try_from(number).unwrap());
        let page = Page {
            width: Length::from_mm(100),
            height,
            instructions: Vec::new(),
            measures: Vec::new(),
        };
        (number, page)
    }

    #[test]
    fn odd_pages_are_the_first_and_every_second() {
        let print = |sides, reverse| -> Vec<Length> {
            let pages = arrange((0..5).map(page), Sheets::Single, sides, reverse);
            pages.iter().map(|page| page.height).collect()
        };
        let pages = |numbers: &[i32]| -> Vec<Length> {
            numbers.iter().copied().map(Length::from_mm).collect()
        };
        assert_eq!(print(Sides::Odd, false), pages(&[0, 2, 4]));
        assert_eq!(print(Sides::Odd, true), pages(&[4, 2, 0]));
        assert_eq!(print(Sides::Even, true), pages(&[3, 1]));
        let mut dialog = PrintDialog {
            sides: Sides::Even,
            ..Default::default()
        };
        assert_eq!(dialog.chosen(0, 1), None, "there is no even page");
        dialog.sheets = Sheets::Smaller;
        assert_eq!(dialog.chosen(0, 1), Some(vec![0]), "but a back");
    }

    #[test]
    fn a_booklet_has_two_pages_on_each_side() {
        let count = |sides| arrange((0..5).map(page), Sheets::Full, sides, false).len();
        assert_eq!([Sides::Both, Sides::Odd, Sides::Even].map(count), [4, 2, 2]);
        let page = (Length::from_mm(210), Length::from_mm(297));
        assert_eq!(Sheets::Smaller.paper(page), (page.1, page.0));
        assert_eq!(Sheets::Full.paper(page), (page.0 * 2, page.1));
    }
}

//! Exports pages and excerpts as PDF, as pictures and as Word files.

use std::sync::Arc;

use egui::{Context, DragValue, Grid};
use melodia_engrave::{Excerpt, Page};
use melodia_model::{Document, LayoutId};
use melodia_render::{Heading, ImageOptions, RenderError};

use crate::{
    App,
    dialog::{self, Button},
    file::{Kind, Message, More, Written},
    part::{Part, PartChoice, describe, measures_of},
    parts,
    save::file_name,
    text::Text,
};

/// Coarser pictures cannot be read, and finer ones look the same on paper.
const SHARPNESS: std::ops::RangeInclusive<u16> = 72..=1200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Png,
    WebP,
    Svg,
}

impl Format {
    const ALL: [(Self, &'static str, &'static str); 3] = [
        (Self::Png, "export-png", "png"),
        (Self::WebP, "export-webp", "webp"),
        (Self::Svg, "export-svg", "svg"),
    ];

    /// The key of its name, and the ending of its files.
    fn details(self) -> (&'static str, &'static str) {
        let found = Self::ALL.iter().find(|(format, ..)| *format == self);
        found.map_or(("", ""), |(_, name, ending)| (name, ending))
    }

    fn draw(self, page: &Page, options: &ImageOptions) -> Result<Vec<u8>, RenderError> {
        match self {
            Self::Png => melodia_render::png(page, options),
            Self::WebP => melodia_render::webp(page, options),
            Self::Svg => Ok(melodia_render::svg(page).into_bytes()),
        }
    }
}

/// What someone chose for pictures. It keeps the choices for the next time.
#[derive(Clone, Debug)]
pub(crate) struct PictureDialog {
    pub(crate) is_open: bool,
    format: Format,
    part: PartChoice,
    options: ImageOptions,
}

impl Default for PictureDialog {
    fn default() -> Self {
        Self {
            is_open: false,
            format: Format::Png,
            part: PartChoice::default(),
            options: ImageOptions {
                dots_per_inch: 300,
                transparent: false,
            },
        }
    }
}

impl PictureDialog {
    fn show(
        &mut self,
        ctx: &Context,
        text: &Text,
        count: usize,
        selected: Option<&Excerpt>,
    ) -> Option<Button> {
        dialog::show(ctx, text, "export-pictures", 400.0, |ui| {
            Grid::new("export-pictures").num_columns(2).show(ui, |ui| {
                let label = ui.label(text.get("export-format"));
                egui::ComboBox::from_id_salt("export-format")
                    .width(220.0)
                    .selected_text(text.get(self.format.details().0))
                    .show_ui(ui, |ui| {
                        for (format, name, _) in Format::ALL {
                            ui.selectable_value(&mut self.format, format, text.get(name));
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();
                if self.format != Format::Svg {
                    let label = ui.label(text.get("export-sharpness"));
                    let dots = DragValue::new(&mut self.options.dots_per_inch)
                        .range(SHARPNESS)
                        .suffix(" dpi");
                    ui.add(dots).labelled_by(label.id);
                    ui.end_row();
                }
            });
            if self.format == Format::Svg {
                ui.weak(text.get("export-svg-hint"));
            } else {
                ui.checkbox(
                    &mut self.options.transparent,
                    text.get("export-transparent"),
                );
            }
            ui.separator();
            self.part.show(ui, text, count, selected, false);
        })
    }
}

/// What someone chose for a Word file. It keeps the choices for the next time.
#[derive(Clone, Debug, Default)]
pub(crate) struct WordDialog {
    pub(crate) is_open: bool,
    part: PartChoice,
}

impl App {
    /// Exports the open score or part as one PDF.
    pub(crate) fn export_pdf(&self) {
        let document = Arc::clone(self.editor.document());
        let kinds = vec![Kind {
            name: self.text.get("export-pdf"),
            extension: "pdf",
        }];
        let layout = self.layout;
        let write = Box::new(move |_: &str| {
            let pages = lay_out(&document, layout);
            let contents =
                melodia_render::pdf(&pages, title(&document)).map_err(|error| reason(&error))?;
            Ok(Written::new(contents))
        });
        self.files
            .save_as(&self.suggested_part_name(), kinds, write, self.outbox());
    }

    /// Exports the score and every part, each as a PDF of its own.
    pub(crate) fn export_all_pdfs(&self) {
        let document = Arc::clone(self.editor.document());
        let kinds = vec![Kind {
            name: self.text.get("export-pdf"),
            extension: "pdf",
        }];
        let mut names: Vec<String> = Vec::new();
        for layout in &document.layouts {
            let name = file_name(&parts::name(&self.text, &document, layout));
            let is_taken = |name: &String| names.iter().any(|other| same_file(other, name));
            let mut own = format!("-{name}");
            let mut number = 1;
            while is_taken(&own) {
                number += 1;
                own = format!("-{name} {number}");
            }
            names.push(own);
        }
        let base = self.suggested_name();
        let suggestion = names.first().map_or(base.clone(), |end| base + end);
        let write = Box::new(move |_: &str| {
            let title = title(&document);
            let mut files = Vec::new();
            for (layout, name) in document.layouts.iter().zip(names) {
                let pages = melodia_engrave::layout_of(&document, layout);
                let contents =
                    melodia_render::pdf(&pages, title).map_err(|error| reason(&error))?;
                files.push((name, contents));
            }
            let mut files = files.into_iter();
            let (first, contents) = files.next().ok_or(Message::new("save-nothing"))?;
            let files: Vec<_> = files.collect();
            Ok(Written {
                more: (!files.is_empty()).then_some(More { first, files }),
                ..Written::new(contents)
            })
        });
        self.files.save_as(&suggestion, kinds, write, self.outbox());
    }

    /// The measures that are selected.
    fn selected_measures(&self) -> Option<Excerpt> {
        let region = self.selecting.region(&self.editor)?;
        measures_of(self.editor.document(), &region)
    }

    pub(crate) fn export_dialogs(&mut self, ctx: &Context) {
        if !self.pictures.is_open && !self.word.is_open {
            return;
        }
        let count = self.pages.all().len();
        let current = self.page_view.current_page();
        let selected = self.selected_measures();
        let (text, chosen) = (&self.text, selected.as_ref());
        if self.pictures.is_open {
            match self.pictures.show(ctx, text, count, chosen) {
                Some(Button::Cancel) => self.pictures.is_open = false,
                Some(_) => {
                    // Pages that do not exist keep the dialog open, with the reason.
                    if let Some(part) = self.pictures.part.part(current, count, selected) {
                        self.pictures.is_open = false;
                        self.export_pictures(part);
                    }
                }
                None => {}
            }
            return;
        }
        let pressed = dialog::show(ctx, text, "export-word", 400.0, |ui| {
            self.word.part.show(ui, text, count, chosen, true);
            ui.separator();
            ui.weak(text.get("export-word-hint"));
        });
        match pressed {
            Some(Button::Cancel) => self.word.is_open = false,
            Some(_) => {
                if let Some(part) = self.word.part.part(current, count, selected) {
                    self.word.is_open = false;
                    self.export_word(part);
                }
            }
            None => {}
        }
    }

    /// The name to suggest for a file with a part of the score.
    fn name_for(&self, part: &Part) -> String {
        let mut name = self.suggested_part_name();
        if let Some(mark) = part.mark(self.editor.document()) {
            name.push(' ');
            name.push_str(&mark);
        }
        name
    }

    fn export_word(&self, part: Part) {
        let kinds = vec![Kind {
            name: self.text.get("export-word"),
            extension: "docx",
        }];
        let name = self.name_for(&part);
        let document = Arc::clone(self.editor.document());
        let describe = describe(&self.text, title(&document), &part);
        let layout = self.layout;
        let write = Box::new(move |_: &str| word(&document, layout, &part, describe));
        self.files.save_as(&name, kinds, write, self.outbox());
    }

    fn export_pictures(&self, part: Part) {
        let (format, options) = (self.pictures.format, self.pictures.options);
        let (name, extension) = format.details();
        let kinds = vec![Kind {
            name: self.text.get(name),
            extension,
        }];
        let number = |page: usize| format!("-{}", page + 1);
        let is_one = self.pages.all().len() == 1;
        let mut suggestion = self.name_for(&part);
        if let Part::Pages(chosen) = &part
            && !is_one
            && let Some(first) = chosen.first()
        {
            suggestion.push_str(&number(*first));
        }
        let document = Arc::clone(self.editor.document());
        let layout = self.layout;
        let write = Box::new(move |_: &str| {
            let mut drawn = Vec::new();
            for (index, page) in part.pages(&document, layout) {
                let file = format.draw(&page, &options);
                drawn.push((number(index), file.map_err(|error| reason(&error))?));
            }
            let mut drawn = drawn.into_iter();
            let (first, contents) = drawn.next().ok_or(Message::new("save-nothing"))?;
            let files: Vec<_> = drawn.collect();
            Ok(Written {
                more: (!files.is_empty()).then_some(More { first, files }),
                ..Written::new(contents)
            })
        });
        self.files.save_as(&suggestion, kinds, write, self.outbox());
    }
}

/// The pages of the score or a part.
pub(crate) fn lay_out(document: &Document, layout: LayoutId) -> Vec<Page> {
    let layout = document.layout(layout).or_else(|| document.score());
    layout.map_or_else(Vec::new, |own| melodia_engrave::layout_of(document, own))
}

fn word(
    document: &Document,
    layout: LayoutId,
    part: &Part,
    describe: impl Fn(usize) -> String,
) -> Result<Written, Message> {
    // Only for programs that cannot show the drawing beside it.
    let copies = ImageOptions {
        dots_per_inch: 300,
        transparent: false,
    };
    let title = title(document);
    let nothing = Message::new("save-nothing");
    let file = if let Some(lines) = part.lines(document, layout) {
        let layout = document.layout(layout).ok_or(nothing.clone())?;
        if lines.is_empty() {
            return Err(nothing);
        }
        let info = document.pieces.first().map(|piece| &piece.info);
        let headings = match (part, info) {
            (Part::Lines, Some(info)) => vec![
                Heading::Title(&info.title),
                Heading::Subtitle(&info.subtitle),
                Heading::Name(&info.lyricist),
                Heading::Name(&info.composer),
                Heading::Name(&info.arranger),
            ],
            // An excerpt goes into a text that has its own.
            _ => Vec::new(),
        };
        melodia_render::word_lines(&lines, &layout.page, title, &headings, describe, &copies)
    } else {
        let (numbers, pages): (Vec<_>, Vec<_>) = part.pages(document, layout).into_iter().unzip();
        let describe = |index: usize| describe(numbers[index]);
        melodia_render::word(&pages, title, describe, &copies)
    };
    Ok(Written::new(file.map_err(|error| reason(&error))?))
}

fn title(document: &Document) -> &str {
    let piece = document.pieces.first();
    piece.map_or("", |piece| piece.info.title.as_str())
}

/// Windows takes names that only differ in capitals for the same.
fn same_file(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

fn reason(error: &RenderError) -> Message {
    Message::new(match error {
        RenderError::PageSize => "export-too-large",
        RenderError::Format(_) => "export-failed",
    })
}

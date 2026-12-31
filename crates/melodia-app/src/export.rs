//! Exports pages as PDF and as pictures.

use std::sync::Arc;

use egui::{Context, DragValue, Grid};
use melodia_engrave::Page;
use melodia_render::{ImageOptions, RenderError};

use crate::{
    App,
    choice::Choice,
    dialog::{self, Button},
    file::{Kind, Message, More, Written},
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
    pages: Choice,
    options: ImageOptions,
}

impl Default for PictureDialog {
    fn default() -> Self {
        Self {
            is_open: false,
            format: Format::Png,
            pages: Choice::default(),
            options: ImageOptions {
                dots_per_inch: 300,
                transparent: false,
            },
        }
    }
}

impl PictureDialog {
    fn show(&mut self, ctx: &Context, text: &Text, count: usize) -> Option<Button> {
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
            self.pages.show(ui, text, count);
        })
    }
}

impl App {
    /// Exports the whole score as one PDF.
    pub(crate) fn export_pdf(&self) {
        let document = Arc::clone(self.editor.document());
        let kinds = vec![Kind {
            name: self.text.get("export-pdf"),
            extension: "pdf",
        }];
        let write = Box::new(move |_: &str| {
            let pages = melodia_engrave::layout(&document);
            let piece = document.pieces.first();
            let title = piece.map_or("", |piece| piece.info.title.as_str());
            let contents = melodia_render::pdf(&pages, title).map_err(|error| reason(&error))?;
            Ok(Written::new(contents))
        });
        self.files
            .save_as(&self.suggested_name(), kinds, write, self.outbox());
    }

    pub(crate) fn picture_dialog(&mut self, ctx: &Context) {
        if !self.pictures.is_open {
            return;
        }
        let count = self.pages.all().len();
        match self.pictures.show(ctx, &self.text, count) {
            Some(Button::Cancel) => self.pictures.is_open = false,
            Some(_) => {
                // Pages that do not exist keep the dialog open, with the reason.
                let current = self.page_view.current_page();
                if let Some(pages) = self.pictures.pages.pages(current, count) {
                    self.pictures.is_open = false;
                    self.export_pictures(pages);
                }
            }
            None => {}
        }
    }

    fn export_pictures(&self, chosen: Vec<usize>) {
        let (format, options) = (self.pictures.format, self.pictures.options);
        let (name, extension) = format.details();
        let kinds = vec![Kind {
            name: self.text.get(name),
            extension,
        }];
        let number = |page: usize| format!("-{}", page + 1);
        let is_one = self.pages.all().len() == 1;
        let mut suggestion = self.suggested_name();
        if !is_one && let Some(first) = chosen.first() {
            suggestion.push_str(&number(*first));
        }
        let document = Arc::clone(self.editor.document());
        let write = Box::new(move |_: &str| {
            let pages = melodia_engrave::layout(&document);
            let mut drawn = Vec::new();
            for index in chosen {
                if let Some(page) = pages.get(index) {
                    let file = format.draw(page, &options);
                    drawn.push((number(index), file.map_err(|error| reason(&error))?));
                }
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

fn reason(error: &RenderError) -> Message {
    Message::new(match error {
        RenderError::PageSize => "export-too-large",
        RenderError::Format(_) => "export-failed",
    })
}

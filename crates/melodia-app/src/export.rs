//! The dialogs for exporting pages and excerpts, and for exporting them again.

use std::sync::Arc;

use egui::{Context, DragValue, Grid};
use fluent_bundle::FluentArgs;
use melodia_model::Document;

use crate::{
    App, News, Notice,
    dialog::{self, Button},
    feature::Feature,
    file::{Inbox, Kind, Message, Write},
    part::{Measures, Part, PartChoice, measures_of},
    recipe::{Exported, Format, Picture, Recipe, Sharpness, Words, number},
    text::Text,
};

/// Coarser pictures cannot be read, and finer ones look the same on paper.
const SHARPNESS: std::ops::RangeInclusive<u16> = 72..=1200;

/// Ways to draw a page, as someone chooses them.
const PICTURES: [fn(Sharpness) -> Picture; 5] = [
    Picture::Png,
    Picture::WebP,
    Picture::Tiff,
    Picture::Jpeg,
    |_| Picture::Svg,
];

impl Format {
    /// The keys of the names and the endings of its files.
    fn kinds(self) -> Vec<(&'static str, &'static str)> {
        match self {
            Self::Pdf | Self::AllPdfs => vec![("export-pdf", "pdf")],
            Self::Word => vec![("export-word", "docx")],
            Self::Picture(picture) => vec![picture.kind()],
            Self::Markdown(_) => vec![("export-markdown", "md")],
            Self::MusicXml => vec![("save-mxl", "mxl"), ("save-musicxml", "musicxml")],
        }
    }
}

/// What someone chose for pictures. It keeps the choices for the next time.
#[derive(Clone, Debug)]
pub(crate) struct PictureDialog {
    pub(crate) is_open: bool,
    /// The one of [`PICTURES`].
    format: usize,
    part: PartChoice,
    sharpness: Sharpness,
}

impl Default for PictureDialog {
    fn default() -> Self {
        Self {
            is_open: false,
            format: 0,
            part: PartChoice::default(),
            sharpness: Sharpness {
                dots_per_inch: 300,
                transparent: false,
            },
        }
    }
}

impl PictureDialog {
    /// The choices for a text with pictures: drawings of each line.
    pub(crate) fn for_text() -> Self {
        Self {
            format: PICTURES.len() - 1,
            part: PartChoice::lines(),
            ..Self::default()
        }
    }

    fn picture(&self) -> Picture {
        PICTURES[self.format](self.sharpness)
    }

    fn show(
        &mut self,
        ctx: &Context,
        text: &Text,
        name: &'static str,
        count: usize,
        selected: Option<&Measures>,
    ) -> Option<Button> {
        let is_text = name == "export-markdown";
        dialog::show(ctx, text, name, 400.0, |ui| {
            Grid::new(name).num_columns(2).show(ui, |ui| {
                let label = if is_text {
                    "export-music-as"
                } else {
                    "export-format"
                };
                let label = ui.label(text.get(label));
                egui::ComboBox::from_id_salt("export-format")
                    .width(220.0)
                    .selected_text(text.get(self.picture().kind().0))
                    .show_ui(ui, |ui| {
                        for (index, picture) in PICTURES.iter().enumerate() {
                            // Browsers do not show TIFF.
                            let picture = picture(self.sharpness);
                            if is_text && matches!(picture, Picture::Tiff(_)) {
                                continue;
                            }
                            let name = text.get(picture.kind().0);
                            ui.selectable_value(&mut self.format, index, name);
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();
                if self.picture() != Picture::Svg {
                    let label = ui.label(text.get("export-sharpness"));
                    let dots = DragValue::new(&mut self.sharpness.dots_per_inch)
                        .range(SHARPNESS)
                        .suffix(" dpi");
                    ui.add(dots).labelled_by(label.id);
                    ui.end_row();
                }
            });
            match self.picture() {
                Picture::Svg if !is_text => {
                    ui.weak(text.get("export-svg-hint"));
                }
                Picture::Jpeg(_) => {
                    ui.weak(text.get("export-jpeg-hint"));
                }
                Picture::Svg => {}
                _ => {
                    ui.checkbox(
                        &mut self.sharpness.transparent,
                        text.get("export-transparent"),
                    );
                }
            }
            ui.separator();
            self.part.show(ui, text, count, selected, is_text);
            if is_text {
                ui.separator();
                ui.weak(text.get("export-markdown-hint"));
            }
        })
    }
}

/// What someone chose for a Word file. It keeps the choices for the next time.
#[derive(Clone, Debug, Default)]
pub(crate) struct WordDialog {
    pub(crate) is_open: bool,
    part: PartChoice,
}

pub(crate) const FEATURE: Feature = Feature {
    show: |app, ui| app.export_dialogs(ui.ctx()),
    forget: |app| {
        app.exported.clear();
        app.again = None;
    },
    ..Feature::NONE
};

impl App {
    /// Exports the whole score in a format that has nothing to choose.
    pub(crate) fn export_whole(&self, format: Format) {
        let part = Part::Whole;
        self.export(self.recipe(format, part));
    }

    fn recipe(&self, format: Format, part: Part) -> Recipe {
        let layout = self.layout;
        Recipe {
            format,
            part,
            layout,
        }
    }

    /// The measures that are selected.
    fn selected_measures(&self) -> Option<Measures> {
        let region = self.selecting.region(&self.editor)?;
        measures_of(self.editor.document(), &region)
    }

    fn export_dialogs(&mut self, ctx: &Context) {
        self.again_dialog(ctx);
        if !self.pictures.is_open && !self.markdown.is_open && !self.word.is_open {
            return;
        }
        let count = self.pages.all().len();
        let current = self.page_view.current_page();
        let selected = self.selected_measures();
        let (text, chosen) = (&self.text, selected.as_ref());
        let of_text = self.markdown.is_open;
        if of_text || self.pictures.is_open {
            let (name, dialog) = if of_text {
                ("export-markdown", &mut self.markdown)
            } else {
                ("export-pictures", &mut self.pictures)
            };
            match dialog.show(ctx, text, name, count, chosen) {
                Some(Button::Cancel) => dialog.is_open = false,
                Some(_) => {
                    // Pages that do not exist keep the dialog open, with the reason.
                    if let Some(part) = dialog.part.part(current, count, selected) {
                        dialog.is_open = false;
                        let picture = dialog.picture();
                        let format = if of_text {
                            Format::Markdown(picture)
                        } else {
                            Format::Picture(picture)
                        };
                        self.export(self.recipe(format, part));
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
                    let format = Format::Word;
                    self.export(self.recipe(format, part));
                }
            }
            None => {}
        }
    }

    /// Asks where to put a file, and makes it there.
    fn export(&self, recipe: Recipe) {
        let kinds = recipe.format.kinds().into_iter();
        let kinds = kinds.map(|(name, extension)| Kind {
            name: self.text.get(name),
            extension,
        });
        let name = self.name_for(&recipe);
        let write = self.writer(self.editor.document(), &recipe);
        self.files
            .save_as(&name, kinds.collect(), write, self.outbox(Arc::new(recipe)));
    }

    /// The name to suggest for a file.
    fn name_for(&self, recipe: &Recipe) -> String {
        if recipe.format == Format::AllPdfs {
            let ends = Words::new(&self.text).part_ends(self.editor.document());
            return self.suggested_name() + ends.first().map_or("", String::as_str);
        }
        let mut name = if recipe.format == Format::MusicXml {
            self.suggested_name()
        } else {
            self.suggested_part_name()
        };
        if let Some(mark) = recipe.part.mark(self.editor.document()) {
            name.push(' ');
            name.push_str(&mark);
        }
        // Each page is a picture of its own.
        let is_picture = matches!(recipe.format, Format::Picture(_));
        let first = match &recipe.part {
            Part::Whole => Some(0),
            Part::Pages(pages) => pages.first().copied(),
            Part::Lines | Part::Measures(_) => None,
        };
        if is_picture
            && self.pages.all().len() > 1
            && let Some(first) = first
        {
            name.push_str(&number(first));
        }
        name
    }

    fn writer(&self, document: &Arc<Document>, recipe: &Recipe) -> Write {
        let document = Arc::clone(document);
        let words = Words::new(&self.text);
        let recipe = recipe.clone();
        Box::new(move |name| recipe.make(&document, &words, name))
    }

    /// The inbox for a copy in another kind of file. The score still belongs to
    /// its own file.
    fn outbox(&self, recipe: Arc<Recipe>) -> Inbox {
        let mut inbox = self.inbox.clone();
        inbox.exports = Some(recipe);
        inbox
    }

    /// Remembers a file, so that it can be made again.
    fn remember(&mut self, made: Exported) {
        self.exported.retain(|other| other.path != made.path);
        self.exported.push(made);
        self.keep_exports();
    }

    fn keep_exports(&mut self) {
        if let Some(path) = &self.path {
            self.preferences.set_exports(path, &self.exported);
        }
    }

    /// Finds the files that were made from the score before, or takes those of
    /// this run along to its new name.
    pub(crate) fn follow_exports(&mut self) {
        if !self.exported.is_empty() {
            self.keep_exports();
        } else if let Some(path) = &self.path {
            self.exported = self.preferences.exports_of(path);
        }
    }

    pub(crate) fn exported(
        &mut self,
        name: String,
        path: Option<String>,
        from: (u64, Option<Arc<Recipe>>),
        result: Result<Vec<Message>, Message>,
    ) {
        self.news = None;
        let (score, recipe) = from;
        // Another file can be on its way while a round goes on.
        if let Some(round) = &mut self.round
            && let Some(current) = &round.current
            && let Some(recipe) = &recipe
            && Arc::ptr_eq(current, recipe)
        {
            match result {
                Ok(_) => round.done += 1,
                Err(reason) => round.failed.push((name, reason)),
            }
            return self.go_round();
        }
        if let (Some(path), Some(recipe), Ok(_)) = (path, recipe, &result)
            && score == self.inbox.score
        {
            let recipe = Recipe::clone(&recipe);
            self.remember(Exported { path, recipe });
        }
        match result {
            Err(reason) => self.notice = Some(Notice::NotSaved { name, reason }),
            Ok(warnings) if warnings.is_empty() => {
                self.news = Some(News::done("status-exported", &name));
            }
            Ok(warnings) => self.notice = Some(Notice::LeftOut(warnings)),
        }
    }

    pub(crate) fn open_again_dialog(&mut self) {
        self.again = Some(vec![true; self.exported.len()]);
    }

    /// Lists the files that were made from this score, to make them again.
    fn again_dialog(&mut self, ctx: &Context) {
        let Some(ticks) = &mut self.again else {
            return;
        };
        let (text, exported) = (&self.text, &self.exported);
        ticks.resize(exported.len(), true);
        let document = self.editor.document();
        let mut forget = None;
        let pressed = dialog::show(ctx, text, "again", 520.0, |ui| {
            ui.label(text.get("again-about"));
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    for (index, (file, tick)) in exported.iter().zip(ticks.iter_mut()).enumerate() {
                        ui.horizontal(|ui| {
                            let name = file.path.rsplit(['/', '\\']).next();
                            let name = name.unwrap_or(&file.path);
                            ui.checkbox(tick, name).on_hover_text(&file.path);
                            ui.weak(about(text, &file.recipe, document));
                            let end = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(end, |ui| {
                                let mut values = FluentArgs::new();
                                values.set("name", name);
                                let label = text.get_with("again-forget-name", &values);
                                let button = ui.button(text.get("again-forget"));
                                button.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::Role::Button,
                                        true,
                                        label.clone(),
                                    )
                                });
                                if button
                                    .on_hover_text(text.get("again-forget-hint"))
                                    .clicked()
                                {
                                    forget = Some(index);
                                }
                            });
                        });
                    }
                });
            ui.weak(text.get("again-hint"));
        });
        if let Some(index) = forget {
            ticks.remove(index);
            self.exported.remove(index);
            if self.exported.is_empty() {
                self.again = None;
            }
            return self.keep_exports();
        }
        match pressed {
            Some(Button::Cancel) => self.again = None,
            Some(_) => {
                let chosen = self.exported.iter().zip(ticks.iter());
                let chosen = chosen.filter(|(_, tick)| **tick);
                let waiting: Vec<_> = chosen.map(|(file, _)| file.clone()).rev().collect();
                self.again = None;
                self.round = Some(Round {
                    document: Arc::clone(self.editor.document()),
                    waiting,
                    current: None,
                    done: 0,
                    failed: Vec::new(),
                });
                self.go_round();
            }
            None => {}
        }
    }

    /// Makes the next file of a round, or says how it went. One after the other,
    /// because each can take as much memory as there is.
    fn go_round(&mut self) {
        let Some(round) = &mut self.round else {
            return;
        };
        if let Some(Exported { path, recipe }) = round.waiting.pop() {
            let recipe = Arc::new(recipe);
            round.current = Some(Arc::clone(&recipe));
            let document = Arc::clone(&round.document);
            let write = self.writer(&document, &recipe);
            return self.files.save(&path, write, self.outbox(recipe));
        }
        let Some(round) = self.round.take() else {
            return;
        };
        if round.failed.is_empty() {
            if round.done > 0 {
                let count = round.done.to_string();
                self.news = Some(News::done("status-exported-again", &count));
            }
        } else {
            self.notice = Some(Notice::NotExported(round.failed));
        }
    }
}

/// Files that are made again, one after the other.
pub(crate) struct Round {
    /// The score as it was at the start. Another one can be opened meanwhile.
    document: Arc<Document>,
    /// The next one is the last.
    waiting: Vec<Exported>,
    /// How the file that is being made is made.
    current: Option<Arc<Recipe>>,
    done: usize,
    failed: Vec<(String, Message)>,
}

/// What a file shows, such as "measures 5-8".
fn about(text: &Text, recipe: &Recipe, document: &Document) -> String {
    if recipe.format == Format::AllPdfs {
        return text.get("again-all-parts");
    }
    let with = |key: &str, value: String| {
        let mut values = FluentArgs::new();
        values.set("range", value);
        text.get_with(key, &values)
    };
    match &recipe.part {
        Part::Whole => text.get("again-whole"),
        Part::Lines => text.get("again-lines"),
        Part::Pages(pages) => {
            let numbers: Vec<_> = pages.iter().map(|page| (page + 1).to_string()).collect();
            with("again-pages", numbers.join(", "))
        }
        Part::Measures(_) => match recipe.part.mark(document) {
            Some(mark) => with("again-measures", mark[1..].to_owned()),
            None => text.get("again-gone"),
        },
    }
}

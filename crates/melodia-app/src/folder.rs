//! Converts all Finale files of a folder at once.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use egui::{Context, ProgressBar, ScrollArea};
use fluent_bundle::FluentArgs;
use melodia_formats::write_melodia;

use crate::{
    App,
    dialog::{self, Button},
    file::{Delivery, Inbox, Message, Opened, ending, score_of, stem},
    part::Part,
    recipe::{Format, Recipe, Words},
    save::{OWN, software},
    text::Text,
};

/// The endings of the files that are converted.
const FINALE: [&str; 2] = ["musx", "mus"];

/// What all files of a folder become.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Target {
    #[default]
    Own,
    MusicXml,
    Pdf,
}

impl Target {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Own, "save-own"),
        (Self::MusicXml, "save-mxl"),
        (Self::Pdf, "export-pdf"),
    ];

    const fn ending(self) -> &'static str {
        match self {
            Self::Own => OWN,
            Self::MusicXml => "mxl",
            Self::Pdf => "pdf",
        }
    }
}

/// The work on a folder. The program around the app finds the files and keeps
/// the results, on another thread.
pub struct FolderJob {
    inbox: Inbox,
    target: Target,
    /// Whether folders inside the folder count too.
    pub subfolders: bool,
    /// What to call the new folder for the results.
    pub folder: String,
    words: Words,
    stop: Arc<AtomicBool>,
}

impl FolderJob {
    /// Whether a file with this name is one to convert.
    #[must_use]
    pub fn takes(&self, name: &str) -> bool {
        // Some systems keep hidden companions of files, with the same ending.
        FINALE.contains(&ending(name).as_str()) && !name.starts_with('.')
    }

    /// The name of the result for a file.
    #[must_use]
    pub fn new_name(&self, name: &str) -> String {
        format!("{}.{}", stem(name), self.target.ending())
    }

    /// Whether someone has stopped the work.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Tells the app how many files there are.
    pub fn starts(&self, count: usize) {
        self.inbox.send(Delivery::Folder(News::Starts {
            count,
            stop: Arc::clone(&self.stop),
        }));
    }

    /// Converts one file, has the result written, and tells the app.
    pub fn convert(
        &self,
        name: &str,
        contents: std::io::Result<Vec<u8>>,
        write: impl FnOnce(&[u8]) -> Result<(), Message>,
    ) {
        self.inbox.send(Delivery::Folder(News::File {
            name: name.to_owned(),
        }));
        let result = contents
            .map_err(|_| Message::new("open-unreadable"))
            .and_then(|contents| {
                // One bad file must not stop hundreds of others.
                let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.make(name, &contents)
                }));
                let (contents, warnings) =
                    made.unwrap_or_else(|_| Err(Message::new("folder-crashed")))?;
                write(&contents)?;
                Ok(warnings)
            });
        self.inbox.send(Delivery::Folder(News::Made(result)));
    }

    fn make(&self, name: &str, contents: &[u8]) -> Result<(Vec<u8>, Vec<Message>), Message> {
        let Opened {
            document,
            mut warnings,
        } = self.inbox.read(name, contents)?;
        let format = match self.target {
            Target::Own => {
                let file = write_melodia(&document, &software())
                    .map_err(|_| Message::new("open-too-large"))?;
                return Ok((file, warnings));
            }
            Target::MusicXml => Format::MusicXml,
            Target::Pdf => Format::Pdf,
        };
        let part = Part::Whole;
        let layout = score_of(&document);
        let recipe = Recipe {
            format,
            part,
            layout,
        };
        let written = recipe.make(&document, &self.words, &self.new_name(name))?;
        warnings.extend(written.warnings);
        Ok((written.contents, warnings))
    }

    /// Tells the app where the results are, or why there are none.
    pub fn ends(&self, result: Result<String, Message>) {
        self.inbox.send(Delivery::Folder(News::Ends(result)));
    }
}

/// How the work goes on.
pub(crate) enum News {
    Starts { count: usize, stop: Arc<AtomicBool> },
    File { name: String },
    Made(Result<Vec<Message>, Message>),
    Ends(Result<String, Message>),
}

/// What the dialogs show.
#[derive(Default)]
pub(crate) struct FolderDialog {
    is_open: bool,
    target: Target,
    subfolders: bool,
    work: Option<Work>,
}

struct Work {
    count: usize,
    stop: Arc<AtomicBool>,
    current: String,
    done: usize,
    /// Files that need a look, with the reasons.
    failed: Vec<(String, Message)>,
    incomplete: Vec<(String, Vec<Message>)>,
    end: Option<Result<String, Message>>,
}

impl FolderDialog {
    pub(crate) fn open(&mut self) {
        self.is_open = true;
    }

    pub(crate) fn receive(&mut self, news: News) {
        if let News::Starts { count, stop } = news {
            self.work = Some(Work {
                count,
                stop,
                current: String::new(),
                done: 0,
                failed: Vec::new(),
                incomplete: Vec::new(),
                end: None,
            });
            return;
        }
        let Some(work) = &mut self.work else {
            return;
        };
        match news {
            News::Starts { .. } => {}
            News::File { name } => work.current = name,
            News::Made(result) => {
                work.done += 1;
                let name = std::mem::take(&mut work.current);
                match result {
                    Err(reason) => work.failed.push((name, reason)),
                    Ok(warnings) if warnings.is_empty() => {}
                    Ok(warnings) => work.incomplete.push((name, warnings)),
                }
            }
            News::Ends(result) => work.end = Some(result),
        }
    }
}

impl App {
    pub(crate) fn folder_dialog(&mut self, ctx: &Context) {
        let text = &self.text;
        let dialog = &mut self.folder;
        if let Some(work) = &dialog.work {
            match &work.end {
                None => {
                    if show_progress(ctx, text, work) {
                        work.stop.store(true, Ordering::Relaxed);
                    }
                }
                Some(end) => {
                    if show_report(ctx, text, work, end) {
                        dialog.work = None;
                    }
                }
            }
            return;
        }
        if !dialog.is_open {
            return;
        }
        let pressed = dialog::show(ctx, text, "folder", 440.0, |ui| {
            ui.label(text.get("folder-about"));
            ui.separator();
            for (target, name) in Target::ALL {
                ui.radio_value(&mut dialog.target, target, text.get(name));
            }
            ui.separator();
            ui.checkbox(&mut dialog.subfolders, text.get("folder-subfolders"));
        });
        if pressed.is_some() {
            dialog.is_open = false;
        }
        if pressed.is_some_and(|button| button != Button::Cancel) {
            self.files.convert_folder(FolderJob {
                inbox: self.inbox.clone(),
                target: dialog.target,
                subfolders: dialog.subfolders,
                folder: text.get("folder-name"),
                words: Words::new(text),
                stop: Arc::default(),
            });
        }
    }
}

/// True when someone wants to stop.
fn show_progress(ctx: &Context, text: &Text, work: &Work) -> bool {
    let pressed = dialog::modal(ctx, text, "folder-work", |ui| {
        ui.set_width(440.0);
        let mut values = FluentArgs::new();
        values.set("done", work.done.to_string());
        values.set("count", work.count.to_string());
        let label = ui.label(text.get_with("folder-progress", &values));
        #[expect(clippy::cast_precision_loss, reason = "a bar needs no precision")]
        let share = work.done as f32 / work.count.max(1) as f32;
        ui.add(ProgressBar::new(share)).labelled_by(label.id);
        ui.weak(if work.stop.load(Ordering::Relaxed) {
            text.get("folder-stopping")
        } else {
            work.current.clone()
        });
        ui.separator();
        dialog::row(ui, |ui| dialog::buttons(ui, text, &[Button::Stop]))
    });
    matches!(pressed, Some(Button::Stop | Button::Cancel))
}

/// True when someone has read it.
fn show_report(ctx: &Context, text: &Text, work: &Work, end: &Result<String, Message>) -> bool {
    dialog::inform(ctx, text, "folder-report", 520.0, |ui| {
        let folder = match end {
            Ok(folder) => folder,
            Err(reason) => {
                ui.label(text.message(reason));
                return;
            }
        };
        let good = work.done - work.failed.len();
        let mut values = FluentArgs::new();
        values.set("good", good.to_string());
        values.set("count", work.count.to_string());
        ui.label(text.get_with("folder-good", &values));
        if good > 0 {
            ui.add(egui::Label::new(folder).selectable(true));
        }
        if work.failed.is_empty() && work.incomplete.is_empty() {
            return;
        }
        ui.separator();
        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !work.failed.is_empty() {
                ui.label(text.get("folder-failed"));
                for (name, reason) in &work.failed {
                    ui.strong(name);
                    ui.label(format!("•  {}", text.message(reason)));
                }
            }
            if !work.incomplete.is_empty() {
                ui.label(text.get("folder-incomplete"));
                for (name, warnings) in &work.incomplete {
                    ui.strong(name);
                    for warning in warnings {
                        ui.label(format!("•  {}", text.message(warning)));
                    }
                }
            }
        });
    })
}

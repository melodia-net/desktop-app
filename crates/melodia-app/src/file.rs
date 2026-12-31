//! Opening and saving scores. Getting at files differs between the desktop and
//! the web, so those programs do it, and exchange the contents with this one.

use std::sync::{
    Arc,
    mpsc::{Receiver, Sender, channel},
};

use melodia_edit::{Changed, State};
use melodia_engrave::{Layouter, Page, StripLayouter};
use melodia_model::{Document, LayoutId};

use crate::backup::Found;
use crate::recipe::Recipe;

/// Something to tell people, in words from the translation files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// The key of the text in the translation files.
    pub key: &'static str,
    /// The text's `$count`, if it has one.
    pub count: Option<usize>,
}

impl Message {
    /// A message without a number.
    #[must_use]
    pub fn new(key: &'static str) -> Self {
        Self { key, count: None }
    }
}

/// A score that was read from a file.
#[derive(Debug)]
pub struct Opened {
    /// The score.
    pub document: Document,
    /// What did not come across, or needs a look.
    pub warnings: Vec<Message>,
}

/// Turns the contents of a file into a score.
pub type Read = dyn Fn(&[u8]) -> Result<Opened, Message> + Send + Sync;

/// Reads one kind of file.
pub struct Reader {
    /// The endings of its file names, without the dot and in lower case.
    pub extensions: &'static [&'static str],
    /// Does the reading. It may take its time, because the desktop program calls
    /// it on a thread of its own.
    pub read: Box<Read>,
}

/// A kind of file to save.
#[derive(Clone, Debug)]
pub struct Kind {
    /// What to call such files.
    pub name: String,
    /// The ending of their names, without the dot.
    pub extension: &'static str,
}

/// The contents of a file to save.
#[derive(Debug)]
pub struct Written {
    /// Everything that goes into the file.
    pub contents: Vec<u8>,
    /// What this kind of file cannot hold.
    pub warnings: Vec<Message>,
    /// Files that belong beside this one.
    pub more: Option<More>,
}

impl Written {
    /// A file that says everything.
    #[must_use]
    pub fn new(contents: Vec<u8>) -> Self {
        Self {
            contents,
            warnings: Vec::new(),
            more: None,
        }
    }
}

/// Other files that belong to the first, such as the other pages of a score.
/// Their names differ only in the end, such as `Song-1.png` and `Song-2.png`.
#[derive(Debug)]
pub struct More {
    /// The end of the first name, before the dot.
    pub first: String,
    /// The end of each other name, with its ending, and the contents.
    pub files: Vec<(String, Vec<u8>)>,
}

impl More {
    /// The names of the other files, for the name of the first.
    #[must_use]
    pub fn names<'a>(&'a self, first: &str) -> Vec<(String, &'a [u8])> {
        let first = stem(first);
        let start = first.strip_suffix(&self.first).unwrap_or(first);
        self.files
            .iter()
            .map(|(end, contents)| (format!("{start}{end}"), contents.as_slice()))
            .collect()
    }
}

/// Makes the contents of a file with a name, such as `Song.png`. It may take its time, so the
/// desktop program calls it on a thread of its own.
pub type Write = Box<dyn FnOnce(&str) -> Result<Written, Message> + Send>;

/// How the program that Melodia runs in gets at files.
pub trait Files {
    /// Asks for a file with one of the endings, and delivers its contents. Does
    /// nothing if none is chosen. It must not wait for the answer. `kind` is
    /// what to call files with those endings.
    fn choose(&self, kind: &str, extensions: &[&'static str], inbox: Inbox);

    /// Delivers the contents of the file at a path from an earlier delivery.
    fn load(&self, path: &str, inbox: Inbox);

    /// Delivers the contents of a file that was dropped on the window.
    fn take_dropped(&self, file: egui::DroppedFileHandle, inbox: Inbox);

    /// Asks where to save, suggests a name without its ending, saves there and
    /// tells the inbox when it starts and ends. Does nothing if nobody chooses.
    /// It must not wait.
    fn save_as(&self, name: &str, kinds: Vec<Kind>, write: Write, inbox: Inbox);

    /// Replaces the file at a path from an earlier delivery, and tells the
    /// inbox. The old file must survive if this fails.
    fn save(&self, path: &str, write: Write, inbox: Inbox);
}

/// A file's name without its ending.
pub(crate) fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The ending of a file's name, without the dot and in lower case.
pub(crate) fn ending(name: &str) -> String {
    name.rsplit_once('.')
        .map_or(String::new(), |(_, ending)| ending.to_lowercase())
}

/// The score as one of the views shows it, ready for edits.
pub(crate) enum Pages {
    Score(Layouter),
    /// As one long system.
    Strips(StripLayouter),
    /// Made up for the interface proof.
    Proof(Vec<Page>),
}

impl Pages {
    /// Lays out the score or a part.
    pub(crate) fn new(document: &Document, layout: LayoutId) -> Self {
        let layout = document.layout(layout);
        Self::Score(layout.map_or_else(Layouter::default, |own| Layouter::new(document, own)))
    }

    /// The same as one long system.
    pub(crate) fn strips(document: &Document, layout: LayoutId) -> Self {
        let layout = document.layout(layout);
        let layouter = layout.map(|own| StripLayouter::new(document, own));
        Self::Strips(layouter.unwrap_or_default())
    }

    pub(crate) fn all(&self) -> &[Page] {
        match self {
            Self::Strips(layouter) => layouter.strips(),
            Self::Score(layouter) => layouter.pages(),
            Self::Proof(pages) => pages,
        }
    }

    /// Lays out what an edit changed. Returns which pages look different.
    pub(crate) fn update(
        &mut self,
        document: &Document,
        layout: LayoutId,
        changed: &Changed,
    ) -> Vec<usize> {
        let Some(layout) = document.layout(layout) else {
            return Vec::new();
        };
        let changed = match changed {
            Changed::Everything => melodia_engrave::Changed::Everything,
            Changed::Measures(measures) => melodia_engrave::Changed::Measures(measures),
        };
        match self {
            Self::Score(layouter) => layouter.update(document, layout, changed),
            Self::Strips(layouter) => layouter.update(document, layout, changed),
            Self::Proof(_) => Vec::new(),
        }
    }
}

/// The identity of the score itself. A document without one shows nothing.
pub(crate) fn score_of(document: &Document) -> LayoutId {
    document.score().map_or(LayoutId::from(0), |score| score.id)
}

/// A score that is ready to show. Laying out a long one takes a while, so this
/// happens where the file is read. On the desktop that is another thread, so the
/// window goes on meanwhile.
pub(crate) struct LaidOut {
    pub(crate) opened: Opened,
    pub(crate) pages: Pages,
    /// The score as one long system.
    pub(crate) strips: Pages,
}

impl LaidOut {
    pub(crate) fn new(document: Document, warnings: Vec<Message>) -> Self {
        Self {
            pages: Pages::new(&document, score_of(&document)),
            strips: Pages::strips(&document, score_of(&document)),
            opened: Opened { document, warnings },
        }
    }
}

/// What an [`Inbox`] sends to the app.
pub(crate) enum Delivery {
    /// Whether a crash left work behind.
    Recovered(Option<Found>),
    /// No copy could be made of unsaved work.
    NotKept(Message),
    Started {
        name: String,
    },
    Done {
        name: String,
        path: Option<String>,
        result: Result<Box<LaidOut>, Message>,
    },
    /// The contents of a file with keyboard shortcuts.
    Shortcuts {
        name: String,
        contents: Result<Vec<u8>, Message>,
    },
    /// A copy of the score in another kind of file is being made.
    Exporting {
        name: String,
    },
    /// The printer has all pages, or someone cancelled and it has none.
    Printed {
        name: String,
        result: Result<bool, Message>,
    },
    Exported {
        name: String,
        path: Option<String>,
        /// The [`Inbox::score`] that it was made from, and how. Shortcuts are
        /// made from no score.
        score: u64,
        recipe: Option<Arc<Recipe>>,
        /// What did not go into the file.
        result: Result<Vec<Message>, Message>,
    },
    Saved {
        /// The [`Inbox::state`] that was saved.
        state: State,
        /// The [`Inbox::score`] that was saved.
        score: u64,
        name: String,
        path: Option<String>,
        /// What did not go into the file.
        result: Result<Vec<Message>, Message>,
    },
}

/// Where the contents of a file go. It can be sent to another thread.
#[derive(Clone)]
pub struct Inbox {
    ctx: egui::Context,
    readers: Arc<[Reader]>,
    sender: Sender<Delivery>,
    /// Counts the scores that were opened. Whoever saves keeps a copy of the
    /// inbox, and so of the count at that time.
    pub(crate) score: u64,
    /// The state of that score that is being saved.
    pub(crate) state: State,
    /// How a copy is made, when it is not the score's own file.
    pub(crate) exports: Option<Arc<Recipe>>,
    /// Whether the files hold keyboard shortcuts, and no scores.
    pub(crate) of_shortcuts: bool,
}

impl Inbox {
    pub(crate) fn new(ctx: &egui::Context, readers: Vec<Reader>) -> (Self, Receiver<Delivery>) {
        let (sender, receiver) = channel();
        let inbox = Self {
            ctx: ctx.clone(),
            readers: readers.into(),
            sender,
            score: 0,
            state: State::default(),
            exports: None,
            of_shortcuts: false,
        };
        (inbox, receiver)
    }

    /// All endings that some reader knows.
    pub(crate) fn extensions(&self) -> Vec<&'static str> {
        self.readers
            .iter()
            .flat_map(|reader| reader.extensions)
            .copied()
            .collect()
    }

    /// Reads the score in a file and hands it to the app. `path` is what
    /// [`Files::load`] can open again later. Contents that could not be read
    /// from the disk are an error.
    pub fn deliver(&self, name: &str, path: Option<String>, contents: std::io::Result<Vec<u8>>) {
        let contents = contents.map_err(|error| {
            Message::new(if error.kind() == std::io::ErrorKind::NotFound {
                "open-missing"
            } else {
                "open-unreadable"
            })
        });
        if self.of_shortcuts {
            let name = name.to_owned();
            return self.send(Delivery::Shortcuts { name, contents });
        }
        self.send(Delivery::Started {
            name: name.to_owned(),
        });
        let result = contents.and_then(|contents| self.read(name, &contents));
        self.send(Delivery::Done {
            name: name.to_owned(),
            path,
            result: result.map(|opened| Box::new(LaidOut::new(opened.document, opened.warnings))),
        });
    }

    /// Tells the app that someone chose a place, and writing starts.
    pub fn saving(&self, name: &str) {
        if self.exports.is_some() || self.of_shortcuts {
            self.send(Delivery::Exporting {
                name: name.to_owned(),
            });
        }
    }

    /// Tells the app that a file was saved, with the warnings from [`Written`],
    /// or why it was not.
    pub fn saved(&self, name: &str, path: Option<String>, result: Result<Vec<Message>, Message>) {
        if self.exports.is_some() || self.of_shortcuts {
            return self.send(Delivery::Exported {
                name: name.to_owned(),
                path,
                score: self.score,
                recipe: self.exports.clone(),
                result,
            });
        }
        self.send(Delivery::Saved {
            score: self.score,
            state: self.state,
            name: name.to_owned(),
            path,
            result,
        });
    }

    /// Tells the app that the printer has all pages, that someone cancelled, or
    /// why nothing was printed.
    pub fn printed(&self, name: &str, result: Result<bool, Message>) {
        self.send(Delivery::Printed {
            name: name.to_owned(),
            result,
        });
    }

    fn read(&self, name: &str, contents: &[u8]) -> Result<Opened, Message> {
        let ending = ending(name);
        let reader = self
            .readers
            .iter()
            .find(|reader| reader.extensions.contains(&ending.as_str()))
            .ok_or(Message::new("open-unknown"))?;
        (reader.read)(contents)
    }

    pub(crate) fn send(&self, delivery: Delivery) {
        // Nobody listens any more while the program closes.
        let _ = self.sender.send(delivery);
        self.ctx.request_repaint();
    }
}

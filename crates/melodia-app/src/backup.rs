//! Keeps a copy of unsaved work, and offers it again after a crash.

use std::time::Duration;

use egui::{Context, ViewportCommand};
use melodia_edit::{Editor, State};
use serde::{Deserialize, Serialize};

use crate::{
    App, NAME, Notice,
    dialog::{self, Button},
    file::{Delivery, Inbox, LaidOut, Message, Opened, Write},
};

/// How long unsaved work waits for its copy, in seconds. A copy of a long score
/// takes a while to write, so it is not made after each note.
const WAIT: f64 = 10.0;

/// A copy of unsaved work.
pub struct Backup {
    /// Which file the score belongs to, to give to [`Inbox::recover`] later.
    pub about: String,
    /// Makes the contents, for any ending.
    pub write: Write,
}

/// Where copies of unsaved work are. Each running program has one copy at most.
/// Nothing here may wait for the disk, and what is asked first happens first.
pub trait Backups {
    /// Hands copies that a crashed program left behind to [`Inbox::recover`],
    /// the newest first, until one can be read. That one belongs to this program
    /// from then on. Calls [`Inbox::nothing_to_recover`] if there is none.
    fn find(&self, inbox: Inbox);

    /// Replaces the copy of this program. Tells [`Inbox::not_kept`] if it fails.
    fn keep(&self, backup: Backup, inbox: Inbox);

    /// Removes the copy of this program.
    fn discard(&self);
}

/// The file that a score belongs to.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct About {
    name: Option<String>,
    path: Option<String>,
}

/// Work that a crash left behind.
pub(crate) struct Found {
    about: About,
    score: Box<LaidOut>,
}

/// What the app knows about its copy.
#[derive(Default)]
pub(crate) struct Safety {
    backups: Option<Box<dyn Backups>>,
    is_searching: bool,
    /// Waits for someone to decide.
    found: Option<Found>,
    /// The score and the state that the copy holds.
    kept: Option<(u64, State)>,
    /// When the score began to differ from the copy.
    since: Option<f64>,
    /// Whether people know that there are no copies.
    has_failed: bool,
}

impl Safety {
    pub(crate) fn new(backups: Option<Box<dyn Backups>>, inbox: &Inbox) -> Self {
        if let Some(backups) = &backups {
            backups.find(inbox.clone());
        }
        Self {
            is_searching: backups.is_some(),
            backups,
            ..Self::default()
        }
    }

    pub(crate) fn found(&mut self, found: Option<Found>) {
        self.is_searching = false;
        self.found = found;
    }
}

impl Inbox {
    /// Offers a copy from an earlier run. Returns whether it could be read.
    #[must_use]
    pub fn recover(&self, about: &str, contents: &[u8]) -> bool {
        let Ok(Opened { document, warnings }) = crate::open_melodia(contents) else {
            return false;
        };
        let score = Box::new(LaidOut::new(document, warnings));
        // The music matters more than the name of its file.
        let about = serde_json::from_str(about).unwrap_or_default();
        self.send(Delivery::Recovered(Some(Found { about, score })));
        true
    }

    /// Tells the app that no earlier run left a copy.
    pub fn nothing_to_recover(&self) {
        self.send(Delivery::Recovered(None));
    }

    /// Tells the app why no copy could be made.
    pub fn not_kept(&self, reason: Message) {
        self.send(Delivery::NotKept(reason));
    }
}

impl App {
    /// Keeps a copy of unsaved work from time to time, and removes it when the
    /// work is saved or given up.
    pub(crate) fn guard(&mut self, ctx: &Context) {
        let safety = &mut self.safety;
        let Some(backups) = &safety.backups else {
            return;
        };
        // The copy that was found is still needed.
        if safety.is_searching || safety.found.is_some() {
            return;
        }
        if self.may_close || !self.editor.has_unsaved_changes() {
            safety.since = None;
            if safety.kept.take().is_some() {
                backups.discard();
            }
            return;
        }
        let now = (self.inbox.score, self.editor.state());
        if safety.kept == Some(now) {
            safety.since = None;
            return;
        }
        let time = ctx.input(|input| input.time);
        let since = *safety.since.get_or_insert(time);
        let left = since + WAIT - time;
        // Windows may end the program while it asks about unsaved work.
        if left > 0.0 && self.leaving.is_none() {
            ctx.request_repaint_after(Duration::from_secs_f64(left));
            return;
        }
        safety.since = None;
        safety.kept = Some(now);
        let about = About {
            name: self.file_name.clone(),
            path: self.path.clone(),
        };
        let backup = Backup {
            about: serde_json::to_string(&about).expect("names are plain data"),
            write: self.own_file(),
        };
        if let Some(backups) = &self.safety.backups {
            backups.keep(backup, self.inbox.clone());
        }
    }

    pub(crate) fn copy_failed(&mut self, reason: Message) {
        // The next pause tries again, but once is enough to say it.
        self.safety.kept = None;
        if !std::mem::replace(&mut self.safety.has_failed, true) {
            self.notice = Some(Notice::NotKept(reason));
        }
    }

    /// Asks what to do with work that a crash left behind.
    pub(crate) fn ask_about_recovery(&mut self, ctx: &Context) {
        let Some(found) = &self.safety.found else {
            return;
        };
        let name = found.about.name.clone();
        let title = || {
            let piece = found.score.opened.document.pieces.first()?;
            let title = piece.info.title.trim();
            (!title.is_empty()).then(|| title.to_owned())
        };
        let shown = name
            .clone()
            .or_else(title)
            .unwrap_or_else(|| self.text.get("untitled"));
        let pressed = dialog::modal(ctx, &self.text, "recover", |ui| {
            ui.set_width(400.0);
            ui.strong(shown);
            ui.label(self.text.get("recover-question"));
            ui.separator();
            let buttons = [Button::Open, Button::Delete];
            dialog::row(ui, |ui| dialog::buttons(ui, &self.text, &buttons))
        });
        match pressed {
            Some(Button::Open | Button::Ok) => {
                let Some(Found { about, score }) = self.safety.found.take() else {
                    return;
                };
                self.show_score(*score);
                self.editor = Editor::unsaved(self.editor.document().clone());
                self.safety.kept = Some((self.inbox.score, self.editor.state()));
                (self.file_name, self.path) = (None, None);
                match name {
                    Some(name) => self.belongs_to(ctx, &name, about.path),
                    None => ctx.send_viewport_cmd(ViewportCommand::Title(NAME.to_owned())),
                }
            }
            Some(Button::Delete) => {
                self.safety.found = None;
                if let Some(backups) = &self.safety.backups {
                    backups.discard();
                }
            }
            // Escape decides nothing about music.
            _ => {}
        }
    }
}

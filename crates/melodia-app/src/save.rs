//! Saves the score as a `.melodia` file.

use std::sync::Arc;

use melodia_formats::write_melodia;

use crate::{
    App, NAME,
    file::{Inbox, Kind, Message, Write, Written, ending},
};

/// The ending of Melodia's own files.
pub(crate) const OWN: &str = "melodia";

impl App {
    /// Saves where the score came from. A score from another kind of file, or
    /// from none, asks for a place first, because its file may hold more than
    /// Melodia read.
    pub(crate) fn save_score(&mut self) {
        // Two at a time could land in the wrong order.
        if self.saving {
            self.save_again = true;
            return;
        }
        match &self.path {
            Some(path) if ending(path) == OWN => {
                self.saving = true;
                self.files.save(path, self.own_file(), self.inbox());
            }
            _ => self.save_score_as(),
        }
    }

    pub(crate) fn save_score_as(&self) {
        let kinds = vec![Kind {
            name: self.text.get("save-own"),
            extension: OWN,
        }];
        let inbox = self.inbox();
        self.files
            .save_as(&self.suggested_name(), kinds, self.own_file(), inbox);
    }

    /// The inbox for a file with the score as it is now.
    fn inbox(&self) -> Inbox {
        let mut inbox = self.inbox.clone();
        inbox.state = self.editor.state();
        inbox
    }

    pub(crate) fn own_file(&self) -> Write {
        let document = Arc::clone(self.editor.document());
        Box::new(move |_| {
            let contents = write_melodia(&document, &software())
                .map_err(|_| Message::new("open-too-large"))?;
            Ok(Written::new(contents))
        })
    }
    /// A name for a file with the open part.
    pub(crate) fn suggested_part_name(&self) -> String {
        let name = self.suggested_name();
        let layout = self.open_layout().filter(|_| self.is_part());
        layout.map_or(name.clone(), |layout| {
            let part = crate::parts::name(&self.text, self.editor.document(), layout);
            format!("{name}-{}", file_name(&part))
        })
    }

    /// The name of the open file, or the title of the score.
    pub(crate) fn suggested_name(&self) -> String {
        let file = self.file_name.as_deref().map(|name| {
            name.rsplit_once('.')
                .map_or(name, |(name, _)| name)
                .to_owned()
        });
        let title = || {
            let piece = self.editor.document().pieces.first()?;
            let title = file_name(&piece.info.title);
            (!title.is_empty()).then_some(title)
        };
        file.or_else(title)
            .unwrap_or_else(|| self.text.get("untitled"))
    }
}

/// What files say that they were made with.
pub(crate) fn software() -> String {
    format!("{NAME} {}", env!("CARGO_PKG_VERSION"))
}

/// Leaves out what means something in a path.
pub(crate) fn file_name(name: &str) -> String {
    let forbidden = |letter: char| r#"\/:*?"<>|"#.contains(letter) || letter.is_control();
    let name = name.replace(forbidden, " ");
    name.trim().trim_end_matches('.').to_owned()
}

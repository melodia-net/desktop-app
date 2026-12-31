//! Saves the score as a `.melodia` file, and exports it as `MusicXML`.

use std::sync::Arc;

use melodia_formats::{LeftOut, compress_musicxml, write_melodia, write_musicxml};
use melodia_model::Document;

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

    pub(crate) fn export_musicxml(&self) {
        let kinds = [("save-mxl", "mxl"), ("save-musicxml", "musicxml")];
        let kinds = kinds.map(|(key, extension)| Kind {
            name: self.text.get(key),
            extension,
        });
        let document = Arc::clone(self.editor.document());
        let write = Box::new(move |ending: &str| musicxml(&document, ending));
        let inbox = self.outbox();
        self.files
            .save_as(&self.suggested_name(), kinds.into(), write, inbox);
    }

    /// The inbox for a file with the score as it is now.
    fn inbox(&self) -> Inbox {
        let mut inbox = self.inbox.clone();
        inbox.state = self.editor.state();
        inbox
    }

    /// The inbox for a copy in another kind of file. The score still belongs to
    /// its own file.
    pub(crate) fn outbox(&self) -> Inbox {
        let mut inbox = self.inbox.clone();
        inbox.exports = true;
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
fn software() -> String {
    format!("{NAME} {}", env!("CARGO_PKG_VERSION"))
}

fn musicxml(document: &Document, ending: &str) -> Result<Written, Message> {
    let piece = document
        .pieces
        .first()
        .ok_or(Message::new("save-nothing"))?;
    let export = write_musicxml(document, piece, &software());
    let contents = if ending == "mxl" {
        compress_musicxml(&export.xml).map_err(|_| Message::new("open-too-large"))?
    } else {
        export.xml.into_bytes()
    };
    let warnings = export.left_out.into_iter().map(|(what, count)| Message {
        key: match what {
            LeftOut::Line => "left-out-line",
            LeftOut::Note => "left-out-note",
            LeftOut::Drawing => "left-out-drawing",
            LeftOut::HiddenMark => "left-out-hidden-mark",
            LeftOut::Mix => "left-out-mix",
            LeftOut::Symbol => "left-out-symbol",
            LeftOut::TextSymbol => "left-out-text-symbol",
            LeftOut::StaffStyle => "left-out-staff-style",
        },
        count: Some(count),
    });
    Ok(Written {
        warnings: warnings.collect(),
        ..Written::new(contents)
    })
}

/// Leaves out what means something in a path.
pub(crate) fn file_name(name: &str) -> String {
    let forbidden = |letter: char| r#"\/:*?"<>|"#.contains(letter) || letter.is_control();
    let name = name.replace(forbidden, " ");
    name.trim().trim_end_matches('.').to_owned()
}

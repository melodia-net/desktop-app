//! The File Info dialog, with the title of the score, the names of its authors
//! and the like. Texts on the pages follow them.

use egui::{Context, Grid, Label, ScrollArea, TextEdit};
use melodia_edit::Command;
use melodia_model::{PieceId, PieceInfo};

use crate::{
    App,
    dialog::{self, Button},
};

/// What someone is writing in the dialog.
pub(crate) struct FileInfo {
    piece: PieceId,
    info: PieceInfo,
}

impl App {
    pub(crate) fn open_file_info(&mut self) {
        let piece = self.editor.document().pieces.first();
        self.info = piece.map(|piece| FileInfo {
            piece: piece.id,
            info: piece.info.clone(),
        });
    }

    /// Shows what a score says about itself, to change it.
    pub(crate) fn show_file_info(&mut self, ctx: &Context) {
        // The proof's pages are made up, and belong to no score.
        let is_proof = self.proof.is_some();
        let facts = self.facts();
        let Some(FileInfo { info, .. }) = &mut self.info else {
            return;
        };
        let text = &self.text;
        let pressed = dialog::modal(ctx, text, "file-info", |ui| {
            ui.set_width(440.0);
            ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                Grid::new("file-info").num_columns(2).show(ui, |ui| {
                    let lines = [
                        ("info-title", &mut info.title),
                        ("info-subtitle", &mut info.subtitle),
                        ("info-composer", &mut info.composer),
                        ("info-arranger", &mut info.arranger),
                        ("info-lyricist", &mut info.lyricist),
                        ("info-copyright", &mut info.copyright),
                        ("info-description", &mut info.description),
                    ];
                    for (name, value) in lines {
                        let label = ui.label(text.get(name));
                        // Titles can have more lines, but Enter means OK here.
                        let rows = value.lines().count().clamp(1, 4);
                        let field = TextEdit::multiline(value)
                            .desired_rows(rows)
                            .desired_width(f32::INFINITY)
                            .return_key(egui::KeyboardShortcut::new(
                                egui::Modifiers::SHIFT,
                                egui::Key::Enter,
                            ));
                        ui.add_enabled(!is_proof, field).labelled_by(label.id);
                        ui.end_row();
                    }
                    for (name, value) in facts {
                        ui.label(text.get(name));
                        ui.add(Label::new(value).wrap());
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            let all = [Button::Cancel, Button::Ok];
            dialog::row(ui, |ui| dialog::buttons(ui, text, &all))
        });
        let Some(pressed) = pressed else {
            return;
        };
        let Some(FileInfo { piece, info }) = self.info.take() else {
            return;
        };
        let own = self.editor.document().piece(piece).map(|own| &own.info);
        if pressed == Button::Ok && !is_proof && own.is_some_and(|own| *own != info) {
            self.edit(&Command::Info(piece, info));
        }
    }

    /// What nobody can change here.
    fn facts(&self) -> Vec<(&'static str, String)> {
        let mut rows = Vec::new();
        if let Some(piece) = self.editor.document().pieces.first() {
            rows.push(("info-measures", piece.measures.len().to_string()));
        }
        // The web program has no path.
        let file = self.path.as_ref().or(self.file_name.as_ref());
        rows.extend(file.map(|file| ("info-file", file.clone())));
        rows
    }
}

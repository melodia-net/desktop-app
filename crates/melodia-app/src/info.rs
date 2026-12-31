//! The File Info dialog. It only shows for now: changing the information needs
//! the commands of `melodia-edit`.

use egui::{Context, Grid, Label, ScrollArea};

use crate::{App, dialog};

impl App {
    /// Shows what a score says about itself. Returns whether to close.
    pub(crate) fn show_file_info(&self, ctx: &Context) -> bool {
        let rows = self.file_info();
        dialog::inform(ctx, &self.text, "file-info", 440.0, |ui| {
            // Descriptions can be long.
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                Grid::new("file-info").num_columns(2).show(ui, |ui| {
                    for (name, value) in rows {
                        ui.label(self.text.get(name));
                        ui.add(Label::new(value).wrap());
                        ui.end_row();
                    }
                });
            });
        })
    }

    fn file_info(&self) -> Vec<(&'static str, String)> {
        let mut rows = Vec::new();
        let mut add = |name, value: &str| {
            if !value.trim().is_empty() {
                rows.push((name, value.trim().to_owned()));
            }
        };
        if let Some(piece) = self.editor.document().pieces.first() {
            let info = &piece.info;
            add("info-title", &info.title);
            add("info-subtitle", &info.subtitle);
            add("info-composer", &info.composer);
            add("info-arranger", &info.arranger);
            add("info-lyricist", &info.lyricist);
            add("info-copyright", &info.copyright);
            add("info-description", &info.description);
            add("info-measures", &piece.measures.len().to_string());
        }
        // The web program has no path.
        let file = self.path.as_ref().or(self.file_name.as_ref());
        if let Some(file) = file {
            add("info-file", file);
        }
        rows
    }
}

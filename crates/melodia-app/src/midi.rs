//! MIDI files: asks how to write the notes of one, and exports others.

use std::sync::Arc;

use egui::{ComboBox, Context};
use melodia_midi::{MidiError, MidiOptions, read_midi, write_midi};
use melodia_model::NoteValue;
use melodia_play::perform_with;

use crate::{
    App,
    dialog::{self, Button},
    file::{Delivery, Inbox, Kind, LaidOut, Message, Opened, Written},
    text::Text,
};

/// The endings of their names.
pub(crate) const ENDINGS: &[&str] = &["mid", "midi"];

const SMALLEST: [(NoteValue, &str); 4] = [
    (NoteValue::Quarter, "note-quarter"),
    (NoteValue::Eighth, "note-eighth"),
    (NoteValue::N16th, "note-sixteenth"),
    (NoteValue::N32nd, "note-thirty-second"),
];

/// A file that waits for an answer.
#[derive(Debug)]
pub(crate) struct MidiFile {
    pub(crate) name: String,
    pub(crate) path: Option<String>,
    pub(crate) contents: Vec<u8>,
}

/// Asks how the notes are to be written. It keeps the answers for the next file.
#[derive(Debug, Default)]
pub(crate) struct MidiDialog {
    pub(crate) file: Option<MidiFile>,
    options: MidiOptions,
}

impl MidiDialog {
    fn show(&mut self, ctx: &Context, text: &Text) -> Option<Button> {
        let options = &mut self.options;
        dialog::show(ctx, text, "open-midi", 400.0, |ui| {
            ui.label(text.get("open-midi-hint"));
            ui.horizontal(|ui| {
                let label = ui.label(text.get("open-midi-smallest"));
                let name = |value| {
                    let found = SMALLEST.iter().find(|(own, _)| *own == value);
                    text.get(found.map_or("", |(_, name)| name))
                };
                ComboBox::from_id_salt("open-midi-smallest")
                    .selected_text(name(options.smallest))
                    .show_ui(ui, |ui| {
                        for (value, _) in SMALLEST {
                            ui.selectable_value(&mut options.smallest, value, name(value));
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
            let triplets =
                egui::Checkbox::new(&mut options.triplets, text.get("open-midi-triplets"));
            // A triplet of quarter notes is longer than what is looked at.
            ui.add_enabled(options.smallest != NoteValue::Quarter, triplets);
            ui.checkbox(&mut options.two_hands, text.get("open-midi-two-hands"));
        })
    }
}

/// Reads a MIDI file as other files are read.
pub(crate) fn open(contents: &[u8], options: MidiOptions) -> Result<Opened, Message> {
    let import = read_midi(contents, options).map_err(|error| {
        Message::new(match error {
            MidiError::NotMidi | MidiError::Empty => "open-not-a-score",
            MidiError::Damaged => "open-damaged",
        })
    })?;
    let warning = import.is_damaged.then(|| Message::new("open-midi-damaged"));
    Ok(Opened {
        document: import.document,
        warnings: warning.into_iter().collect(),
    })
}

fn deliver(inbox: &Inbox, file: MidiFile, options: MidiOptions) {
    let result = open(&file.contents, options);
    let result = result.map(|opened| Box::new(LaidOut::new(opened.document, opened.warnings)));
    inbox.send(Delivery::Done {
        name: file.name,
        path: file.path,
        result,
    });
}

impl App {
    pub(crate) fn show_midi_dialog(&mut self, ctx: &Context) {
        if self.midi.file.is_none() {
            return;
        }
        match self.midi.show(ctx, &self.text) {
            Some(Button::Cancel) => self.midi.file = None,
            Some(_) => {
                let Some(file) = self.midi.file.take() else {
                    return;
                };
                self.opening = Some(file.name.clone());
                let (inbox, options) = (self.inbox.clone(), self.midi.options);
                // A long file takes a while, and the window goes on meanwhile.
                #[cfg(not(target_arch = "wasm32"))]
                std::thread::spawn(move || deliver(&inbox, file, options));
                #[cfg(target_arch = "wasm32")]
                deliver(&inbox, file, options);
            }
            None => {}
        }
    }

    /// Exports what is heard, with the swing that is chosen.
    pub(crate) fn export_midi(&self) {
        let document = Arc::clone(self.editor.document());
        let swing = self.player.as_ref().and_then(|player| player.swing);
        let kinds = vec![Kind {
            name: self.text.get("export-midi"),
            extension: "mid",
        }];
        let write = Box::new(move |_: &str| {
            let piece = document.pieces.first();
            let piece = piece.ok_or(Message::new("save-nothing"))?;
            let rendition = perform_with(piece, |_| true, swing);
            Ok(Written::new(write_midi(piece, &rendition)))
        });
        self.files
            .save_as(&self.suggested_name(), kinds, write, self.outbox());
    }
}

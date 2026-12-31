//! Small dialogs that ask for one number.

use egui::{Context, Id};

use crate::{
    dialog::{self, Button},
    text::Text,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Question {
    /// The zoom in percent.
    Zoom,
    /// A page, counted from 1.
    Page,
    /// How many measures to add at the end.
    AddMeasures,
    /// How many measures to put before what is selected.
    InsertMeasures,
    /// How many measures go on each line, everywhere or where measures are
    /// selected.
    Measures,
    MeasuresChosen,
    /// How many pages stay empty before the selected measure or after the
    /// music.
    BlankPagesBefore,
    BlankPagesAfter,
}

pub(crate) struct Prompt {
    question: Question,
    typed: String,
    least: u32,
    largest: u32,
    fresh: bool,
}

impl Prompt {
    pub(crate) fn new(question: Question, now: u32, largest: u32) -> Self {
        Self {
            question,
            typed: now.to_string(),
            least: 1,
            largest,
            fresh: true,
        }
    }

    /// Takes 0 for an answer too.
    pub(crate) fn or_zero(self) -> Self {
        Self { least: 0, ..self }
    }

    /// Returns the button pressed, and the question and number to act on.
    pub(crate) fn show(&mut self, ctx: &Context, text: &Text) -> Option<Option<(Question, u32)>> {
        let name = match self.question {
            Question::Zoom => "ask-zoom",
            Question::Page => "ask-page",
            Question::AddMeasures => "ask-add-measures",
            Question::InsertMeasures => "ask-insert-measures",
            Question::Measures => "ask-measures",
            Question::MeasuresChosen => "ask-measures-chosen",
            Question::BlankPagesBefore => "ask-blank-before",
            Question::BlankPagesAfter => "ask-blank-after",
        };
        let pressed = dialog::show(ctx, text, name, 300.0, |ui| {
            ui.horizontal(|ui| {
                let label = ui.label(text.get(name));
                let id = Id::unique("ask-number");
                let field = egui::TextEdit::singleline(&mut self.typed)
                    .id(id)
                    .desired_width(80.0);
                let mut output = field.show(ui);
                if self.fresh {
                    // Ready to type over, as in any Windows dialog.
                    self.fresh = false;
                    output.response.request_focus();
                    let all = egui::text::CCursorRange::select_all(&output.galley);
                    output.state.cursor.set_char_range(Some(all));
                    output.state.store(ui.ctx(), id);
                }
                output.response.response.labelled_by(label.id);
            });
        })?;
        if pressed == Button::Cancel {
            return Some(None);
        }
        let number = self.typed.trim().trim_end_matches('%').trim_end();
        let number: u32 = number.parse().ok()?;
        Some(Some((
            self.question,
            number.clamp(self.least, self.largest),
        )))
    }
}

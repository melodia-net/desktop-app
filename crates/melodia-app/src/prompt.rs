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
}

pub(crate) struct Prompt {
    question: Question,
    typed: String,
    largest: u32,
    fresh: bool,
}

impl Prompt {
    pub(crate) fn new(question: Question, now: u32, largest: u32) -> Self {
        Self {
            question,
            typed: now.to_string(),
            largest,
            fresh: true,
        }
    }

    /// Returns the button pressed, and the question and number to act on.
    pub(crate) fn show(&mut self, ctx: &Context, text: &Text) -> Option<Option<(Question, u32)>> {
        let name = match self.question {
            Question::Zoom => "ask-zoom",
            Question::Page => "ask-page",
        };
        let pressed = dialog::show(ctx, text, name, 240.0, |ui| {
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
        Some(Some((self.question, number.clamp(1, self.largest))))
    }
}

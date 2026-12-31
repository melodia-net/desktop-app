//! Which pages to print or export.

use std::collections::BTreeSet;

use egui::Ui;

use crate::text::Text;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Which {
    #[default]
    All,
    Current,
    Some,
}

/// The pages that someone chose in a dialog.
#[derive(Clone, Debug, Default)]
pub(crate) struct Choice {
    which: Which,
    typed: String,
}

impl Choice {
    /// Three buttons and a field. Typing in the field presses its button.
    pub(crate) fn show(&mut self, ui: &mut Ui, text: &Text, count: usize) {
        ui.radio_value(&mut self.which, Which::All, text.get("pages-all"));
        ui.radio_value(&mut self.which, Which::Current, text.get("pages-current"));
        ui.horizontal(|ui| {
            let label = ui.radio_value(&mut self.which, Which::Some, text.get("pages-some"));
            let field = egui::TextEdit::singleline(&mut self.typed)
                .desired_width(120.0)
                .hint_text(text.get("pages-example"));
            let field = ui.add(field).labelled_by(label.id);
            if field.changed() {
                self.which = Which::Some;
            }
        });
        if self.which == Which::Some
            && !self.typed.trim().is_empty()
            && read(&self.typed, count).is_none()
        {
            let mut values = fluent_bundle::FluentArgs::new();
            values.set("count", count);
            let wrong = text.get_with("pages-wrong", &values);
            ui.colored_label(ui.visuals().error_fg_color, wrong);
        }
    }

    pub(crate) fn is_all(&self) -> bool {
        self.which == Which::All
    }

    /// The chosen pages in order, counted from 0. Nothing if there are none.
    pub(crate) fn pages(&self, current: usize, count: usize) -> Option<Vec<usize>> {
        let pages = match self.which {
            Which::All => (0..count).collect(),
            Which::Current => vec![current],
            Which::Some => read(&self.typed, count)?,
        };
        (!pages.is_empty()).then_some(pages)
    }
}

/// Reads pages such as "1-3, 5", counted from 1.
fn read(typed: &str, count: usize) -> Option<Vec<usize>> {
    let mut pages = BTreeSet::new();
    let parts = typed.split([',', ';']).map(str::trim);
    for part in parts.filter(|part| !part.is_empty()) {
        let (first, last) = part.split_once(['-', '–']).unwrap_or((part, part));
        let first: usize = first.trim().parse().ok()?;
        let last: usize = last.trim().parse().ok()?;
        if first < 1 || last < first || last > count {
            return None;
        }
        pages.extend(first - 1..last);
    }
    (!pages.is_empty()).then(|| pages.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pages_as_people_type_them() {
        assert_eq!(read("2", 9), Some(vec![1]));
        assert_eq!(read("1-3, 5", 9), Some(vec![0, 1, 2, 4]));
        assert_eq!(read(" 5 ; 4 – 5,", 9), Some(vec![3, 4]));
        for wrong in ["", ",", "0", "10", "3-1", "1-99", "a", "1-", "-2"] {
            assert_eq!(read(wrong, 9), None, "{wrong}");
        }
    }
}

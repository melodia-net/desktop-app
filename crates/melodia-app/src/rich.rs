//! Text with different styles in one field, for the Text tool.
//!
//! A field of the interface holds a plain string. Here every letter of it also
//! has a style, and symbols and automatic values are single letters.

use std::ops::Range;

use egui::{
    Color32, FontId, Stroke, TextFormat,
    text::{LayoutJob, LayoutSection},
};
use melodia_model::{Insert, Text, TextContent, TextLook, TextRun, TextStyle};

use crate::theme;

/// Automatic values are written as these letters, which no font has.
const FIRST_INSERT: u32 = 0xF_0000;

/// All automatic values, in the order of the menu.
pub(crate) const INSERTS: [Insert; 12] = [
    Insert::Title,
    Insert::Subtitle,
    Insert::Composer,
    Insert::Arranger,
    Insert::Lyricist,
    Insert::Copyright,
    Insert::PageNumber,
    Insert::PageCount,
    Insert::LayoutName,
    Insert::FileName,
    Insert::Date,
    Insert::Time,
];

/// A text that is being edited.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Rich {
    /// What the field shows, letter by letter.
    pub(crate) text: String,
    /// The style of each letter.
    styles: Vec<TextStyle>,
    /// The style of what is typed next, if someone chose one.
    next: Option<TextStyle>,
}

impl From<&Text> for Rich {
    fn from(source: &Text) -> Self {
        let mut rich = Self::default();
        for run in &source.runs {
            match &run.content {
                TextContent::Plain(text) | TextContent::Music(text) => rich.push(text, &run.style),
                TextContent::Insert(insert) => {
                    rich.push(&letter_of(*insert).to_string(), &run.style);
                }
            }
        }
        rich
    }
}

impl Rich {
    pub(crate) fn plain(text: &str, style: &TextStyle) -> Self {
        let mut rich = Self {
            // It keeps its look when all letters are gone.
            next: Some(style.clone()),
            ..Self::default()
        };
        rich.push(text, style);
        rich
    }

    fn push(&mut self, text: &str, style: &TextStyle) {
        self.text.push_str(text);
        let count = text.chars().count();
        self.styles
            .extend(std::iter::repeat_n(style.clone(), count));
    }

    /// The text for the score. Letters of one style are one stretch.
    pub(crate) fn to_text(&self) -> Text {
        let mut text = Text::default();
        for (letter, style) in self.text.chars().zip(&self.styles) {
            let content = match insert_of(letter) {
                Some(insert) => TextContent::Insert(insert),
                None if is_symbol(letter) => TextContent::Music(letter.to_string()),
                None => TextContent::Plain(letter.to_string()),
            };
            if let Some(last) = text.runs.last_mut()
                && last.style == *style
            {
                match (&mut last.content, &content) {
                    (TextContent::Plain(own), TextContent::Plain(_))
                    | (TextContent::Music(own), TextContent::Music(_)) => {
                        own.push(letter);
                        continue;
                    }
                    _ => {}
                }
            }
            text.runs.push(TextRun {
                content,
                style: style.clone(),
            });
        }
        text
    }

    /// Follows what the field did to the string. What is new looks like the
    /// letter before it, or as someone chose.
    pub(crate) fn follow(&mut self, before: &str) {
        if self.text == before {
            return;
        }
        let old: Vec<char> = before.chars().collect();
        let new: Vec<char> = self.text.chars().collect();
        let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let (rest_old, rest_new) = (&old[start..], &new[start..]);
        let end = rest_old.iter().rev().zip(rest_new.iter().rev());
        let end = end.take_while(|(a, b)| a == b).count();
        let style = self.next.take().unwrap_or_else(|| self.style_at(start));
        let typed = std::iter::repeat_n(style, new.len() - start - end);
        self.styles.splice(start..old.len() - end, typed);
    }

    /// The style of what is typed at a place.
    pub(crate) fn style_at(&self, at: usize) -> TextStyle {
        let own = self.styles.get(at.saturating_sub(1));
        self.next
            .as_ref()
            .or(own)
            .or(self.styles.first())
            .cloned()
            .unwrap_or_default()
    }

    /// Changes the style of a stretch, or of what is typed next at a place.
    pub(crate) fn restyle(&mut self, range: Range<usize>, change: impl Fn(&mut TextStyle)) {
        if range.is_empty() {
            let mut style = self.style_at(range.start);
            change(&mut style);
            self.next = Some(style);
            return;
        }
        let end = range.end.min(self.styles.len());
        for style in &mut self.styles[range.start.min(end)..end] {
            change(style);
        }
    }

    /// Forgets the style that was chosen for what comes next, as when the caret
    /// goes elsewhere.
    pub(crate) fn forget_next(&mut self) {
        self.next = None;
    }

    /// Writes a symbol or an automatic value over a stretch.
    pub(crate) fn insert(&mut self, range: Range<usize>, letter: char) {
        let before = self.text.clone();
        let mut letters: Vec<char> = before.chars().collect();
        let end = range.end.min(letters.len());
        letters.splice(range.start.min(end)..end, [letter]);
        let style = self.style_at(range.end);
        self.text = letters.into_iter().collect();
        let old = self.styles.len();
        self.styles
            .splice(range.start.min(end)..end.min(old), [style]);
    }

    /// The letters for the field, with `scale` pixels to a unit of length.
    pub(crate) fn layout(
        &self,
        look: &TextLook,
        scale: f32,
        color: Color32,
        spacing: u16,
    ) -> LayoutJob {
        let mut job = LayoutJob::default();
        for (letter, style) in self.text.chars().zip(&self.styles) {
            // Automatic values are only known on the page.
            let shown = match insert_of(letter) {
                Some(Insert::PageNumber | Insert::PageCount) => '#',
                Some(_) => '@',
                None => letter,
            };
            let format = format(style, look, (scale, spacing), color, is_symbol(letter));
            let start = job.text.len();
            job.text.push(shown);
            let end = job.text.len();
            if let Some(last) = job.sections.last_mut()
                && last.format == format
            {
                last.byte_range.end = end.into();
                continue;
            }
            job.sections.push(LayoutSection {
                leading_space: 0.0,
                wrap_indent: 0.0,
                byte_range: start.into()..end.into(),
                format,
            });
        }
        job
    }
}

fn format(
    style: &TextStyle,
    look: &TextLook,
    (scale, spacing): (f32, u16),
    color: Color32,
    is_symbol: bool,
) -> TextFormat {
    let size = style.size.unwrap_or(look.size);
    #[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
    let size = size.to_inches() as f32 * scale;
    let bold = style.bold.unwrap_or(look.bold);
    let italic = style.italic.unwrap_or(look.italic);
    let family = if is_symbol {
        theme::symbols()
    } else {
        theme::words(bold, italic)
    };
    TextFormat {
        extra_letter_spacing: size * f32::from(style.tracking) / 1000.0,
        // The page has more room between lines than the letters need.
        line_height: Some(size * 1.25 * f32::from(spacing) / 100.0),
        underline: if style.underline {
            Stroke::new((size * 0.05).max(1.0), color)
        } else {
            Stroke::NONE
        },
        ..TextFormat::simple(FontId::new(size, family), color)
    }
}

/// The letter that stands for an automatic value.
pub(crate) fn letter_of(insert: Insert) -> char {
    let place = INSERTS.iter().position(|own| *own == insert).unwrap_or(0);
    let place = u32::try_from(place).unwrap_or(0);
    char::from_u32(FIRST_INSERT + place).unwrap_or('@')
}

fn insert_of(letter: char) -> Option<Insert> {
    let place = u32::from(letter).checked_sub(FIRST_INSERT)?;
    INSERTS.get(usize::try_from(place).ok()?).copied()
}

/// Whether it is in the range where SMuFL has its symbols.
fn is_symbol(letter: char) -> bool {
    matches!(letter, '\u{E000}'..='\u{F8FF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold(style: &mut TextStyle) {
        style.bold = Some(true);
    }

    fn typed(rich: &mut Rich, text: &str) {
        let before = std::mem::replace(&mut rich.text, text.to_owned());
        rich.follow(&before);
    }

    /// The stretches, with `*` after bold ones.
    fn stretches(rich: &Rich) -> Vec<String> {
        let runs = rich.to_text().runs.into_iter().map(|run| {
            let text = match run.content {
                TextContent::Plain(text) => text,
                TextContent::Music(_) => "music".to_owned(),
                TextContent::Insert(insert) => format!("{insert:?}"),
            };
            text + if run.style.bold == Some(true) {
                "*"
            } else {
                ""
            }
        });
        runs.collect()
    }

    #[test]
    fn letters_keep_their_styles_while_someone_types() {
        let mut rich = Rich::from(&Text::plain("one two"));
        rich.restyle(4..7, bold);
        assert_eq!(stretches(&rich), ["one ", "two*"]);
        typed(&mut rich, "one or two");
        assert_eq!(stretches(&rich), ["one or ", "two*"]);
        typed(&mut rich, "one or twos");
        assert_eq!(stretches(&rich), ["one or ", "twos*"]);
        typed(&mut rich, "os");
        assert_eq!(stretches(&rich), ["o", "s*"]);
        typed(&mut rich, "");
        typed(&mut rich, "new");
        assert_eq!(stretches(&rich), ["new"]);
        // A style that is chosen at the caret is for what comes next.
        rich.restyle(3..3, bold);
        typed(&mut rich, "new!");
        typed(&mut rich, "new!!");
        assert_eq!(stretches(&rich), ["new", "!!*"]);
    }

    #[test]
    fn symbols_and_automatic_values_are_letters() {
        let mut text = Text::plain("Page ");
        text.runs
            .extend(Text::insert(Insert::PageNumber).runs.clone());
        let mut rich = Rich::from(&text);
        assert_eq!(rich.to_text(), text);
        rich.insert(0..4, '\u{E050}');
        assert_eq!(stretches(&rich), ["music", " ", "PageNumber"]);
        rich.insert(3..3, letter_of(Insert::Title));
        assert_eq!(stretches(&rich), ["music", " ", "PageNumber", "Title"]);
    }
}

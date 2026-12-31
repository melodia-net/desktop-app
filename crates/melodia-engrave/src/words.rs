//! Turns the texts of a document into text in fonts.

use melodia_model::{Insert, Length, Text, TextContent, TextLook};
use melodia_text::FontId;

use crate::ink::{Run, RunStyle, font_for, sp};

/// The lines of a text, each in its fonts.
pub(crate) fn lines(
    text: &Text,
    look: &TextLook,
    fill_in: impl Fn(Insert) -> String,
) -> Vec<Vec<Run>> {
    let mut lines = vec![Vec::new()];
    for run in &text.runs {
        let mut size = run.style.size.unwrap_or(look.size);
        let (font, content) = match &run.content {
            TextContent::Music(symbols) => {
                // One font for all, so that they fit together.
                let fonts = symbols.chars().map(font_for);
                let font = fonts.max_by_key(|&font| font == FontId::Bravura);
                let font = font.unwrap_or(FontId::Bravura);
                size = speed_size(symbols, size);
                (font, symbols.clone())
            }
            content => {
                let bold = run.style.bold.unwrap_or(look.bold);
                let italic = run.style.italic.unwrap_or(look.italic);
                let content = match content {
                    TextContent::Insert(insert) => fill_in(*insert),
                    TextContent::Plain(text) | TextContent::Music(text) => text.clone(),
                };
                (FontId::serif(bold, italic), content)
            }
        };
        let style = RunStyle {
            raise: run.style.raise,
            tracking: size.scale(i32::from(run.style.tracking), 1000),
            underline: run.style.underline,
        };
        for (number, part) in content.split('\n').enumerate() {
            if number > 0 {
                lines.push(Vec::new());
            }
            if let Some(line) = lines.last_mut()
                && !part.is_empty()
            {
                line.push(Run {
                    font,
                    size,
                    text: part.to_owned(),
                    style,
                });
            }
        }
    }
    lines
}

/// The size of notes in a text. Those for speeds are drawn small in the fonts,
/// and stand a little taller than capitals here.
pub(crate) fn speed_size(symbols: &str, size: Length) -> Length {
    let is_speed = |symbol| ('\u{eca0}'..='\u{ecb7}').contains(&symbol);
    if symbols.chars().all(is_speed) {
        size.scale(4, 3)
    } else {
        size
    }
}

/// A text on one line, for marks in the music.
pub(crate) fn line(text: &Text, look: &TextLook) -> Vec<Run> {
    let mut runs = Vec::new();
    for line in lines(text, look, |_| String::new()) {
        if !runs.is_empty() && !line.is_empty() {
            runs.push(plain(" ", look));
        }
        runs.extend(line);
    }
    runs
}

/// Plain words in the look of a kind of text.
pub(crate) fn plain(text: &str, look: &TextLook) -> Run {
    Run {
        font: FontId::serif(look.bold, look.italic),
        size: look.size,
        text: text.to_owned(),
        style: RunStyle::default(),
    }
}

/// The height of a line of text.
pub(crate) fn line_height(line: &[Run]) -> Length {
    let size = line.iter().map(|run| run.size).max();
    size.unwrap_or(sp(200)).scale(5, 4)
}

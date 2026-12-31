use melodia_model::{Insert, Length, Text, TextContent, TextRun, TextStyle};

use super::{Importer, evpu};
use crate::Loss;
use crate::exchange::{Jump, Run};

/// The font with the same symbols in SMuFL, which is the standard that Melodia
/// uses for music fonts. Finale's older fonts each have a successor.
pub(super) fn smufl_font(name: &str) -> Option<&'static str> {
    const KNOWN: [&str; 11] = [
        "Bravura",
        "Finale Ash",
        "Finale Broadway",
        "Finale Engraver",
        "Finale Jazz",
        "Finale Legacy",
        "Finale Maestro",
        "Leipzig",
        "Leland",
        "Petaluma",
        "Sebastian",
    ];
    if let Some(known) = KNOWN.into_iter().find(|known| *known == name) {
        return Some(known);
    }
    let families = [
        ("Maestro", "Finale Maestro"),
        ("Petrucci", "Finale Maestro"),
        ("Engraver", "Finale Engraver"),
        ("Broadway", "Finale Broadway"),
        ("Jazz", "Finale Jazz"),
        ("Ash", "Finale Ash"),
    ];
    families
        .into_iter()
        .find(|(start, _)| name.starts_with(start))
        .map(|(_, font)| font)
}

impl Importer<'_> {
    /// Text in the fonts that Finale used.
    pub(super) fn text(&mut self, runs: &[Run]) -> Text {
        let mut text = Text::default();
        for run in runs.iter().filter(|run| !run.hidden) {
            let style = TextStyle {
                family: Some(run.font.clone()).filter(|font| !font.is_empty()),
                size: (run.size > 0).then(|| points(run.size)),
                bold: Some(run.bold),
                italic: Some(run.italic),
            };
            // Symbols are drawn in the document's own music font.
            let symbol_style = TextStyle {
                family: None,
                ..style.clone()
            };
            let mut characters = run.text.chars();
            let mut glyphs = run.glyphs.iter().flatten();
            while let Some(character) = characters.next() {
                let glyph = glyphs.next();
                if character == '\x01' {
                    let name: String = characters.by_ref().take_while(|&c| c != '\x02').collect();
                    // Skip the glyphs of the name and the end mark.
                    glyphs
                        .by_ref()
                        .take(name.chars().count() + 1)
                        .for_each(drop);
                    match insert(&name) {
                        Some(insert) => text.runs.push(TextRun {
                            content: TextContent::Insert(insert),
                            style: style.clone(),
                        }),
                        // Such as the date or the name of the file.
                        None => self.lose(Loss::TextSymbol),
                    }
                    continue;
                }
                match glyph {
                    Some((name, code)) if !name.is_empty() => match char::from_u32(*code) {
                        // Finale's text fonts have these for a speed. Those of
                        // a music font belong around a note head.
                        Some(symbol @ ('\u{e094}' | '\u{e095}')) => {
                            let bracket = if symbol == '\u{e094}' { '(' } else { ')' };
                            push(&mut text, bracket, false, &style);
                        }
                        Some(symbol) if *code != 0 => {
                            push(&mut text, symbol, true, &symbol_style);
                        }
                        _ => self.lose(Loss::TextSymbol),
                    },
                    _ => push(&mut text, plain(character), false, &style),
                }
            }
        }
        text
    }

    pub(super) fn jump_text(&mut self, jump: &Jump) -> Text {
        self.text(&[Run {
            text: jump.text.clone(),
            font: jump.font.clone(),
            size: jump.size,
            hidden: jump.hidden,
            glyphs: jump.glyphs.clone(),
            ..Run::default()
        }])
    }
}

fn push(text: &mut Text, character: char, music: bool, style: &TextStyle) {
    if let Some(last) = text.runs.last_mut()
        && last.style == *style
    {
        match &mut last.content {
            TextContent::Music(said) if music => return said.push(character),
            TextContent::Plain(said) if !music => return said.push(character),
            _ => {}
        }
    }
    let said = character.to_string();
    text.runs.push(TextRun {
        content: if music {
            TextContent::Music(said)
        } else {
            TextContent::Plain(said)
        },
        style: style.clone(),
    });
}

/// Old files end a line with a carriage return.
const fn plain(character: char) -> char {
    if matches!(character, '\r') {
        '\n'
    } else {
        character
    }
}

fn insert(name: &str) -> Option<Insert> {
    // The page number can come with a shift, as in "page:2".
    Some(match name.split(':').next()? {
        "title" => Insert::Title,
        "subtitle" => Insert::Subtitle,
        "composer" => Insert::Composer,
        "arranger" => Insert::Arranger,
        "lyricist" => Insert::Lyricist,
        "copyright" => Insert::Copyright,
        "page" => Insert::PageNumber,
        "totpages" => Insert::PageCount,
        "partname" => Insert::LayoutName,
        _ => return None,
    })
}

/// A point is 1/72 inch, which is 4 EVPU.
fn points(points: i64) -> Length {
    evpu(points.saturating_mul(4))
}

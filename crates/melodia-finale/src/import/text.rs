use melodia_model::{Insert, Length, Text, TextContent, TextRun, TextStyle};

use super::{Importer, evpu, small};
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
        // The letters shrink with the staves. Those of a fixed size are made
        // larger here, so that they come out right.
        let systems = self.score.parts.iter().find(|part| part.id == 0);
        let system = systems.and_then(|part| part.systems.first());
        let size = system.map_or(100, |system| small(system.percent.clamp(1, 1000)));
        self.text_at(runs, (100, 100), (100, size))
    }

    /// Text at another size than its own, and at another one where its size is
    /// fixed. Both are ratios.
    pub(super) fn text_at(&mut self, runs: &[Run], usual: (i32, i32), fixed: (i32, i32)) -> Text {
        let mut text = Text::default();
        for run in runs.iter().filter(|run| !run.hidden) {
            let (ratio, of) = if run.absolute { fixed } else { usual };
            let style = TextStyle {
                family: Some(run.font.clone()).filter(|font| !font.is_empty()),
                size: (run.size > 0).then(|| points(run.size).scale(ratio, of)),
                bold: Some(run.bold),
                italic: Some(run.italic),
                underline: run.underline,
                raise: evpu(run.raise).scale(ratio, of),
                tracking: i16::try_from(run.tracking.clamp(-1000, 10_000)).unwrap_or(0),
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
        "filename" => Insert::FileName,
        // The day of the last change is close to today's while someone works.
        "date" | "fdate" => Insert::Date,
        "time" => Insert::Time,
        _ => return None,
    })
}

/// A point is 1/72 inch, which is 4 EVPU.
pub(super) fn points(points: i64) -> Length {
    evpu(points.saturating_mul(4))
}

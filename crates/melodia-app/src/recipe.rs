//! What a file is made of, so that it can be made again after a change.

use melodia_engrave::Page;
use melodia_formats::{LeftOut, MarkdownWords, compress_musicxml, write_markdown, write_musicxml};
use melodia_model::{Document, LayoutId, Piece};
use melodia_render::{Heading, ImageOptions, RenderError};
use serde::{Deserialize, Serialize};

use crate::{
    file::{Message, More, Written, ending, stem},
    part::Part,
    parts,
    recording::Heard,
    save::{file_name, software},
    text::Text,
};

/// How to make a file from a score.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Recipe {
    pub(crate) format: Format,
    pub(crate) part: Part,
    /// The score or one of its linked parts.
    pub(crate) layout: LayoutId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Format {
    Pdf,
    /// The score and every linked part, each as a file of its own.
    AllPdfs,
    Word,
    /// Each page is a file of its own.
    Picture(Picture),
    /// Text with links to pictures beside it.
    Markdown(Picture),
    /// Compressed or not, as the ending of the file says.
    MusicXml,
    Midi,
    /// Compressed or not, as the ending of the file says.
    Sound,
}

impl Format {
    /// Whether there is only one such file for the score and its parts.
    pub(crate) fn is_of_score(self) -> bool {
        matches!(
            self,
            Self::AllPdfs | Self::MusicXml | Self::Midi | Self::Sound
        )
    }
}

/// A way to draw a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Picture {
    Png(Sharpness),
    WebP(Sharpness),
    Tiff(Sharpness),
    Jpeg(Sharpness),
    Svg,
}

impl Picture {
    /// The key of its name, and the ending of its files.
    pub(crate) const fn kind(self) -> (&'static str, &'static str) {
        match self {
            Self::Png(_) => ("export-png", "png"),
            Self::WebP(_) => ("export-webp", "webp"),
            Self::Tiff(_) => ("export-tiff", "tif"),
            Self::Jpeg(_) => ("export-jpeg", "jpg"),
            Self::Svg => ("export-svg", "svg"),
        }
    }

    fn draw(self, page: &Page) -> Result<Vec<u8>, Message> {
        let drawn = match self {
            Self::Png(sharpness) => melodia_render::png(page, &sharpness.into()),
            Self::WebP(sharpness) => melodia_render::webp(page, &sharpness.into()),
            Self::Tiff(sharpness) => melodia_render::tiff(page, &sharpness.into()),
            Self::Jpeg(sharpness) => melodia_render::jpeg(page, &sharpness.into()),
            Self::Svg => Ok(melodia_render::svg(page).into_bytes()),
        };
        drawn.map_err(|error| reason(&error))
    }
}

/// How a page becomes dots. Like [`ImageOptions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Sharpness {
    pub(crate) dots_per_inch: u16,
    pub(crate) transparent: bool,
}

impl From<Sharpness> for ImageOptions {
    fn from(sharpness: Sharpness) -> Self {
        Self {
            dots_per_inch: sharpness.dots_per_inch,
            transparent: sharpness.transparent,
        }
    }
}

/// A file that was made from a score, and how.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Exported {
    pub(crate) path: String,
    pub(crate) recipe: Recipe,
}

/// Words in the language of the interface that go into files.
#[derive(Clone, Debug)]
pub(crate) struct Words {
    page: String,
    line: String,
    markdown: MarkdownWords,
    score: String,
    unnamed: String,
}

impl Words {
    pub(crate) fn new(text: &Text) -> Self {
        Self {
            page: text.get("part-page"),
            line: text.get("part-line"),
            score: text.get("part-score"),
            unnamed: text.get("part-unnamed"),
            markdown: MarkdownWords {
                lyrics: text.get("markdown-lyrics"),
                verse: text.get("markdown-verse"),
                chorus: text.get("markdown-chorus"),
                section: text.get("markdown-section"),
            },
        }
    }

    /// The ends of the names of files with the score and each part.
    pub(crate) fn part_ends(&self, document: &Document) -> Vec<String> {
        let mut ends: Vec<String> = Vec::new();
        for layout in &document.layouts {
            let name = parts::name_in(document, layout, &self.score, &self.unnamed);
            let name = file_name(&name);
            // Windows takes names that only differ in capitals for the same.
            let is_taken = |end: &String| {
                let mut others = ends.iter();
                others.any(|other| other.to_lowercase() == end.to_lowercase())
            };
            let mut end = format!("-{name}");
            let mut number = 1;
            while is_taken(&end) {
                number += 1;
                end = format!("-{name} {number}");
            }
            ends.push(end);
        }
        ends
    }

    /// Says what a picture shows, for those who cannot see it.
    fn describe(&self, title: &str, part: &Part, index: usize) -> String {
        let what = match part {
            Part::Whole | Part::Pages(_) => &self.page,
            Part::Lines | Part::Measures(_) => &self.line,
        };
        let number = index + 1;
        if title.is_empty() {
            format!("{what} {number}")
        } else {
            format!("{title}, {what} {number}")
        }
    }
}

impl Recipe {
    /// Makes the file, for the name that it gets.
    pub(crate) fn make(
        &self,
        document: &Document,
        words: &Words,
        heard: &Heard,
        name: &str,
    ) -> Result<Written, Message> {
        let part = &self.part;
        if let Part::Measures(measures) = part
            && !measures.are_in(document)
        {
            return Err(Message::new("again-gone"));
        }
        let layout = self.layout;
        let is_there = document.layout(layout).is_some();
        if !is_there && !self.format.is_of_score() {
            return Err(Message::new("again-part-gone"));
        }
        match self.format {
            Format::Pdf => {
                let pages: Vec<_> = part
                    .pages(document, layout)
                    .into_iter()
                    .map(|(_, page)| page)
                    .collect();
                Ok(Written::new(pdf(document, &pages)?))
            }
            Format::AllPdfs => all_pdfs(document, words),
            Format::Word => word(document, layout, part, words),
            Format::MusicXml => musicxml(document, &ending(name)),
            Format::Midi => Ok(heard.midi(first_piece(document)?)),
            Format::Sound => heard.sound(first_piece(document)?, &ending(name)),
            Format::Picture(picture) => pictures(&part.pages(document, layout), picture),
            Format::Markdown(picture) => markdown(document, layout, part, picture, words, name),
        }
    }
}

/// The end of the name of a file with one of several pages.
pub(crate) fn number(page: usize) -> String {
    format!("-{}", page + 1)
}

fn pictures(pages: &[(usize, Page)], picture: Picture) -> Result<Written, Message> {
    let (_, ending) = picture.kind();
    let mut pages = pages.iter();
    let (first, page) = pages.next().ok_or(Message::new("save-nothing"))?;
    let contents = picture.draw(page)?;
    let files = pages.map(|(index, page)| {
        let name = format!("{}.{ending}", number(*index));
        Ok((name, picture.draw(page)?))
    });
    let files = files.collect::<Result<Vec<_>, Message>>()?;
    let first = number(*first);
    Ok(Written {
        more: (!files.is_empty()).then_some(More { first, files }),
        ..Written::new(contents)
    })
}

/// The pages of the score or a part.
pub(crate) fn lay_out(document: &Document, layout: LayoutId) -> Vec<Page> {
    let layout = document.layout(layout).or_else(|| document.score());
    layout.map_or_else(Vec::new, |own| melodia_engrave::layout_of(document, own))
}

fn pdf(document: &Document, pages: &[Page]) -> Result<Vec<u8>, Message> {
    melodia_render::pdf(pages, title(document)).map_err(|error| reason(&error))
}

fn all_pdfs(document: &Document, words: &Words) -> Result<Written, Message> {
    let mut ends = words.part_ends(document).into_iter();
    let mut layouts = document.layouts.iter();
    let nothing = Message::new("save-nothing");
    let (first, score) = ends.next().zip(layouts.next()).ok_or(nothing)?;
    let make = |layout| pdf(document, &melodia_engrave::layout_of(document, layout));
    let contents = make(score)?;
    let files = ends
        .zip(layouts)
        .map(|(end, layout)| Ok((end + ".pdf", make(layout)?)))
        .collect::<Result<Vec<_>, Message>>()?;
    Ok(Written {
        more: (!files.is_empty()).then_some(More { first, files }),
        ..Written::new(contents)
    })
}

fn markdown(
    document: &Document,
    layout: LayoutId,
    part: &Part,
    picture: Picture,
    words: &Words,
    name: &str,
) -> Result<Written, Message> {
    let (_, ending) = picture.kind();
    let pages: Vec<_> = match part.lines(document, layout) {
        Some(lines) => lines
            .into_iter()
            .map(|line| line.page)
            .enumerate()
            .collect(),
        None => part.pages(document, layout),
    };
    if pages.is_empty() {
        return Err(Message::new("save-nothing"));
    }
    let title = title(document);
    let (mut links, mut files) = (Vec::new(), Vec::new());
    for (index, page) in pages {
        // Not the names that pictures of the pages would get.
        let end = format!("-music{}.{ending}", number(index));
        let link = format!("{}{end}", stem(name));
        links.push((link, words.describe(title, part, index)));
        files.push((end, picture.draw(&page)?));
    }
    // An excerpt goes into a text that has its own headings.
    let piece = document.pieces.first();
    let piece = piece.filter(|_| !matches!(part, Part::Measures(_)));
    let text = write_markdown(piece, &links, &words.markdown);
    let first = String::new();
    Ok(Written {
        more: Some(More { first, files }),
        ..Written::new(text.into_bytes())
    })
}

fn word(
    document: &Document,
    layout: LayoutId,
    part: &Part,
    words: &Words,
) -> Result<Written, Message> {
    // Only for programs that cannot show the drawing beside it.
    let copies = ImageOptions {
        dots_per_inch: 300,
        transparent: false,
    };
    let title = title(document);
    let describe = |index| words.describe(title, part, index);
    let nothing = Message::new("save-nothing");
    let file = if let Some(lines) = part.lines(document, layout) {
        let layout = document.layout(layout).ok_or(nothing.clone())?;
        if lines.is_empty() {
            return Err(nothing);
        }
        let info = document.pieces.first().map(|piece| &piece.info);
        let headings = match (part, info) {
            (Part::Lines, Some(info)) => vec![
                Heading::Title(&info.title),
                Heading::Subtitle(&info.subtitle),
                Heading::Name(&info.lyricist),
                Heading::Name(&info.composer),
                Heading::Name(&info.arranger),
            ],
            // An excerpt goes into a text that has its own.
            _ => Vec::new(),
        };
        melodia_render::word_lines(&lines, &layout.page, title, &headings, describe, &copies)
    } else {
        let (numbers, pages): (Vec<_>, Vec<_>) = part.pages(document, layout).into_iter().unzip();
        let describe = |index: usize| describe(numbers[index]);
        melodia_render::word(&pages, title, describe, &copies)
    };
    Ok(Written::new(file.map_err(|error| reason(&error))?))
}

pub(crate) fn title(document: &Document) -> &str {
    let piece = document.pieces.first();
    piece.map_or("", |piece| piece.info.title.as_str())
}

fn reason(error: &RenderError) -> Message {
    Message::new(match error {
        RenderError::PageSize => "export-too-large",
        RenderError::Format(_) => "export-failed",
    })
}

fn first_piece(document: &Document) -> Result<&Piece, Message> {
    let piece = document.pieces.first();
    piece.ok_or(Message::new("save-nothing"))
}

fn musicxml(document: &Document, ending: &str) -> Result<Written, Message> {
    let piece = first_piece(document)?;
    let export = write_musicxml(document, piece, &software());
    let contents = if ending == "mxl" {
        compress_musicxml(&export.xml).map_err(|_| Message::new("open-too-large"))?
    } else {
        export.xml.into_bytes()
    };
    let warnings = export.left_out.into_iter().map(|(what, count)| Message {
        key: match what {
            LeftOut::Line => "left-out-line",
            LeftOut::Note => "left-out-note",
            LeftOut::Drawing => "left-out-drawing",
            LeftOut::HiddenMark => "left-out-hidden-mark",
            LeftOut::Mix => "left-out-mix",
            LeftOut::Symbol => "left-out-symbol",
            LeftOut::TextSymbol => "left-out-text-symbol",
            LeftOut::StaffStyle => "left-out-staff-style",
        },
        count: Some(count),
    });
    Ok(Written {
        warnings: warnings.collect(),
        ..Written::new(contents)
    })
}

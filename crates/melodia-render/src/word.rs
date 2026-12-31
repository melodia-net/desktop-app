//! Word files with music as pictures.
//!
//! A picture is an SVG drawing, which every Word since 2016 with updates shows
//! and prints sharply, with a PNG copy for programs that cannot read it. This
//! follows ECMA-376, and Microsoft's published \[MS-ODRAWXML\] for the drawing.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use melodia_engrave::{Cropped, Page};
use melodia_model::Length;
use zip::write::SimpleFileOptions;

use crate::{ImageOptions, RenderError, png, svg};

/// White around the music. It keeps the edges of a picture off the ink.
const MARGIN: Length = Length::from_mm(1);
/// Room below a picture. A line of text is always a little higher than the
/// picture in it, and must still fit on the page.
const BELOW: Length = Length::from_mm(3);

/// Makes a Word file in which each page looks like the page of the score. The
/// music of a page is one picture at its true size, without the white around it,
/// so it can be copied into another text. `describe` says what is on the page
/// with a number, counted from 0, for those who cannot see it.
///
/// `options` are for the PNG copies.
///
/// # Errors
/// When a page is too large or the file cannot be put together.
pub fn word(
    pages: &[Page],
    title: &str,
    describe: impl Fn(usize) -> String,
    options: &ImageOptions,
) -> Result<Vec<u8>, RenderError> {
    let mut body = String::new();
    let mut pictures = Pictures::default();
    for (index, page) in pages.iter().enumerate() {
        let cropped = page.cropped(MARGIN);
        let run = match &cropped {
            Some(cropped) => pictures.add(&cropped.page, &describe(index), options)?,
            None => String::new(),
        };
        let section = section(page, cropped.as_ref());
        // A section ends with its last paragraph, and the last one with the text.
        let (inside, after) = if index + 1 == pages.len() {
            ("", section.as_str())
        } else {
            (section.as_str(), "")
        };
        push(
            &mut body,
            format_args!(
                "<w:p><w:pPr><w:pStyle w:val=\"Music\"/>{inside}</w:pPr>{run}</w:p>{after}"
            ),
        );
    }
    pictures.finish(&body, title)
}

/// The paper of a page, with margins that put the picture where the music is.
fn section(page: &Page, cropped: Option<&Cropped>) -> String {
    let (left, top, right, bottom) =
        cropped.map_or_else(Default::default, |Cropped { page: own, at }| {
            let right = page.width - at.x - own.width;
            let bottom = page.height - at.y - own.height - BELOW;
            (at.x, at.y, right, bottom.max(Length::ZERO))
        });
    let turned = if page.width > page.height {
        " w:orient=\"landscape\""
    } else {
        ""
    };
    format!(
        "<w:sectPr><w:pgSz w:w=\"{}\" w:h=\"{}\"{turned}/><w:pgMar w:top=\"{}\" w:right=\"{}\" \
         w:bottom=\"{}\" w:left=\"{}\" w:header=\"0\" w:footer=\"0\" w:gutter=\"0\"/></w:sectPr>",
        twips(page.width),
        twips(page.height),
        twips(top),
        twips(right),
        twips(bottom),
        twips(left),
    )
}

/// Word measures paper in 1/1440 inch.
fn twips(length: Length) -> i32 {
    // An EVPU is 5 of them.
    length.scale(5, 64).units()
}

/// Word measures pictures in 1/914400 inch.
fn emu(length: Length) -> i64 {
    // An EVPU is 3175 of them.
    i64::from(length.units()) * 3175 / 64
}

/// The pictures of a file, and the names under which the text knows them.
#[derive(Default)]
struct Pictures {
    files: Vec<(String, Vec<u8>)>,
    relations: String,
}

impl Pictures {
    /// Adds a page as a picture, and returns the piece of text that shows it.
    fn add(
        &mut self,
        page: &Page,
        description: &str,
        options: &ImageOptions,
    ) -> Result<String, RenderError> {
        let number = self.files.len() / 2 + 1;
        let files = [
            ("png", png(page, options)?),
            ("svg", svg::shapes(page).into_bytes()),
        ];
        for (kind, contents) in files {
            push(
                &mut self.relations,
                format_args!(
                    "<Relationship Id=\"{kind}{number}\" Type=\"{RELATION}/image\" \
                     Target=\"media/music{number}.{kind}\"/>"
                ),
            );
            let name = format!("word/media/music{number}.{kind}");
            self.files.push((name, contents));
        }
        let (width, height) = (emu(page.width), emu(page.height));
        let description = escaped(description);
        Ok(format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
             <wp:extent cx=\"{width}\" cy=\"{height}\"/>\
             <wp:docPr id=\"{number}\" name=\"{number}\" descr=\"{description}\"/>\
             <wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
             <a:graphic><a:graphicData uri=\"{PICTURE}\"><pic:pic>\
             <pic:nvPicPr><pic:cNvPr id=\"{number}\" name=\"{number}\"/>\
             <pic:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></pic:cNvPicPr></pic:nvPicPr>\
             <pic:blipFill><a:blip r:embed=\"png{number}\"><a:extLst>\
             <a:ext uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\">\
             <asvg:svgBlip r:embed=\"svg{number}\"/></a:ext></a:extLst></a:blip>\
             <a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
             <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{width}\" cy=\"{height}\"/></a:xfrm>\
             <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
             </pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
        ))
    }

    /// Puts the file together around the paragraphs of its text.
    fn finish(self, body: &str, title: &str) -> Result<Vec<u8>, RenderError> {
        let text = format!(
            "{DECLARATION}<w:document xmlns:w=\"{WORD}\" xmlns:r=\"{RELATION}\" \
             xmlns:wp=\"{DRAWING}/wordprocessingDrawing\" xmlns:a=\"{DRAWING}/main\" \
             xmlns:pic=\"{PICTURE}\" \
             xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\">\
             <w:body>{body}</w:body></w:document>"
        );
        let relations = format!(
            "{DECLARATION}<Relationships xmlns=\"{PACKAGE}/relationships\">\
             <Relationship Id=\"styles\" Type=\"{RELATION}/styles\" Target=\"styles.xml\"/>\
             <Relationship Id=\"settings\" Type=\"{RELATION}/settings\" Target=\"settings.xml\"/>\
             {}</Relationships>",
            self.relations
        );
        let details = format!(
            "{DECLARATION}<cp:coreProperties xmlns:cp=\"{PACKAGE}/metadata/core-properties\" \
             xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title>\
             </cp:coreProperties>",
            escaped(title)
        );
        // Programs that only guess at the kind of a file look at the first one.
        let texts = [
            ("[Content_Types].xml", content_types()),
            ("_rels/.rels", package()),
            ("word/document.xml", text),
            ("word/_rels/document.xml.rels", relations),
            ("word/styles.xml", styles()),
            ("word/settings.xml", settings()),
            ("docProps/core.xml", details),
        ];
        let texts = texts.map(|(name, text)| (name.to_owned(), text.into_bytes()));
        let failed = |error: String| RenderError::Format(error);
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, contents) in texts.into_iter().chain(self.files) {
            let start = archive.start_file(name, SimpleFileOptions::default());
            start.map_err(|error| failed(error.to_string()))?;
            let written = archive.write_all(&contents);
            written.map_err(|error| failed(error.to_string()))?;
        }
        let file = archive.finish();
        file.map(Cursor::into_inner)
            .map_err(|error| failed(error.to_string()))
    }
}

const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const RELATION: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const PICTURE: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";

fn content_types() -> String {
    const PARTS: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    format!(
        "{DECLARATION}<Types xmlns=\"{PACKAGE}/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"png\" ContentType=\"image/png\"/>\
         <Default Extension=\"svg\" ContentType=\"image/svg+xml\"/>\
         <Override PartName=\"/word/document.xml\" ContentType=\"{PARTS}.document.main+xml\"/>\
         <Override PartName=\"/word/styles.xml\" ContentType=\"{PARTS}.styles+xml\"/>\
         <Override PartName=\"/word/settings.xml\" ContentType=\"{PARTS}.settings+xml\"/>\
         <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         </Types>"
    )
}

fn package() -> String {
    format!(
        "{DECLARATION}<Relationships xmlns=\"{PACKAGE}/relationships\">\
         <Relationship Id=\"text\" Type=\"{RELATION}/officeDocument\" Target=\"word/document.xml\"/>\
         <Relationship Id=\"details\" Type=\"{PACKAGE}/relationships/metadata/core-properties\" \
         Target=\"docProps/core.xml\"/></Relationships>"
    )
}

/// The letters beside a picture are as small as Word allows, because they decide
/// how far the line reaches below it.
fn styles() -> String {
    format!(
        "{DECLARATION}<w:styles xmlns:w=\"{WORD}\">\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\">\
         <w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
         <w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"Music\">\
         <w:name w:val=\"Music\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/>\
         <w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
         <w:rPr><w:sz w:val=\"2\"/><w:szCs w:val=\"2\"/></w:rPr></w:style></w:styles>"
    )
}

/// Without a version, Word opens the file as one of an older Word. And unless it
/// is told not to, it makes pictures coarser when it saves.
fn settings() -> String {
    format!(
        "{DECLARATION}<w:settings xmlns:w=\"{WORD}\"><w:compat>\
         <w:compatSetting w:name=\"compatibilityMode\" \
         w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat>\
         <w:doNotAutoCompressPictures/></w:settings>"
    )
}

fn push(text: &mut String, part: std::fmt::Arguments<'_>) {
    // Writing to a string cannot fail.
    let _ = text.write_fmt(part);
}

/// Text inside XML, without the characters that XML cannot hold.
fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\n' | '\t' => escaped.push(' '),
            '\u{fffe}' | '\u{ffff}' => {}
            letter if letter.is_control() => {}
            letter => escaped.push(letter),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use melodia_engrave::layout;
    use melodia_model::{Document, Margins};

    use super::*;

    fn part(file: &[u8], name: &str) -> String {
        let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
        let mut text = String::new();
        let mut part = archive.by_name(name).unwrap();
        part.read_to_string(&mut text).unwrap();
        text
    }

    /// The numbers that follow each `name="`.
    fn numbers(text: &str, name: &str) -> Vec<i64> {
        let start = format!(" {name}=\"");
        let parts = text.split(start.as_str()).skip(1);
        parts
            .map(|part| part.split('"').next().unwrap().parse().unwrap())
            .collect()
    }

    #[test]
    fn each_page_keeps_its_paper_and_the_music_its_place_and_size() {
        let mut document = Document::default();
        document.layouts[0].page.margins = Margins::all(Length::from_evpu(288));
        let mut pages = layout(&document);
        pages.push(pages[0].clone());
        let coarse = ImageOptions {
            dots_per_inch: 50,
            transparent: false,
        };
        let describe = |index| format!("\"Été\" & <{index}>");
        let file = word(&pages, "Été", describe, &coarse).unwrap();
        let text = part(&file, "word/document.xml");

        assert_eq!(text.matches("<w:sectPr>").count(), 2);
        // A4 in 1/1440 inch.
        assert_eq!(numbers(&text, "w:w"), [11906, 11906]);
        assert_eq!(numbers(&text, "w:h"), [16838, 16838]);
        // What the margins leave is just as wide as the picture.
        let picture = pages[0].cropped(MARGIN).unwrap().page;
        let across = numbers(&text, "w:left")[0] + numbers(&text, "w:right")[0];
        assert!((11906 - across - emu(picture.width) / 635).abs() <= 2);
        assert_eq!(numbers(&text, "cx")[0], emu(picture.width));
        let down = numbers(&text, "w:top")[0] + numbers(&text, "w:bottom")[0];
        assert!(16838 - down > emu(picture.height) / 635, "the line fits");
        assert!(text.contains("descr=\"&quot;Été&quot; &amp; &lt;1&gt;\""));

        assert!(part(&file, "docProps/core.xml").contains("<dc:title>Été<"));
        let drawing = part(&file, "word/media/music2.svg");
        assert!(drawing.starts_with("<svg ") && drawing.contains("<path"));
        let links = part(&file, "word/_rels/document.xml.rels");
        assert!(links.contains("Id=\"svg2\"") && links.contains("media/music2.png"));
    }

    #[test]
    fn an_empty_page_stays_a_page() {
        let mut pages = layout(&Document::default());
        pages[0].instructions.clear();
        let file = word(&pages, "", |_| String::new(), &ImageOptions::default()).unwrap();
        let text = part(&file, "word/document.xml");
        assert!(text.contains("<w:pgSz") && !text.contains("<w:drawing>"));
    }
}

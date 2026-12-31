//! Turns scores into other files.

use std::error::Error;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use melodia_engrave::{Cropped, Excerpt, Page, excerpt, lines_of};
use melodia_formats::{
    MarkdownWords, compress_musicxml, write_markdown, write_melodia, write_musicxml,
};
use melodia_model::{Document, Length};
use melodia_render::{Heading, ImageOptions, RenderError};

const SOFTWARE: &str = concat!("melodia-cli ", env!("CARGO_PKG_VERSION"));

/// White around lines of music.
const MARGIN: Length = Length::from_mm(1);

pub(crate) fn run(arguments: &[&str]) -> Result<(), Box<dyn Error>> {
    let mut paths: Vec<&Path> = Vec::new();
    let mut keep_breaks = true;
    let mut music_font = None;
    let mut image = ImageOptions::default();
    let mut part = None;
    let mut rest = arguments.iter();
    while let Some(&argument) = rest.next() {
        match argument {
            "--music-font" => music_font = Some(rest.next().ok_or("--music-font needs a name")?),
            "--lines" => part = Some(Part::Lines),
            "--measures" => {
                let measures = rest.next().and_then(|typed| read_measures(typed));
                part = Some(measures.ok_or("--measures needs measures, such as 5-8")?);
            }
            "--new-breaks" => keep_breaks = false,
            "--dpi" => {
                let number = rest.next().and_then(|number| number.parse().ok());
                image.dots_per_inch = number.ok_or("--dpi needs a number, such as 300")?;
            }
            flag if flag.starts_with("--") => return Err(format!("Unknown option {flag}").into()),
            path => paths.push(path.as_ref()),
        }
    }
    let &[score, file] = paths.as_slice() else {
        return Err("Name a score and the file to draw it in".into());
    };
    let mut document = crate::read(score, keep_breaks)?;
    if let Some(&font) = music_font {
        font.clone_into(&mut document.styles.music_font);
    }
    let kind = file.extension().and_then(OsStr::to_str).unwrap_or_default();
    let kind = kind.to_ascii_lowercase();
    if ["mid", "midi"].contains(&kind.as_str()) {
        let piece = document.pieces.first().ok_or("The score is empty")?;
        let rendition = melodia_play::perform(piece, |_| true);
        std::fs::write(file, melodia_midi::write_midi(piece, &rendition))?;
        return Ok(());
    }
    if ["musicxml", "mxl"].contains(&kind.as_str()) {
        return musicxml(&document, file, kind == "mxl");
    }
    if kind == "melodia" {
        std::fs::write(file, write_melodia(&document, SOFTWARE)?)?;
        return Ok(());
    }
    let lines = part.map(|part| part.draw(&document)).transpose()?;
    if let Some(lines) = &lines
        && kind == "docx"
    {
        return word_lines(&document, lines, part == Some(Part::Lines), file, &image);
    }
    let pages = match lines {
        Some(lines) => lines.into_iter().map(|line| line.page).collect(),
        None => melodia_engrave::layout(&document),
    };
    let title = document.pieces.first();
    let title = title.map_or("", |piece| piece.info.title.as_str());
    match kind.as_str() {
        "docx" => {
            let describe = |index| format!("{title} ({})", index + 1);
            std::fs::write(file, melodia_render::word(&pages, title, describe, &image)?)?;
        }
        "pdf" => {
            std::fs::write(file, melodia_render::pdf(&pages, title)?)?;
        }
        "md" => {
            let is_excerpt = matches!(part, Some(Part::Measures(..)));
            markdown(&document, &pages, is_excerpt, file)?;
        }
        _ => {
            let draw = drawing(&kind).ok_or(KINDS)?;
            for (index, page) in pages.iter().enumerate() {
                std::fs::write(numbered(file, index, pages.len()), draw(page, &image)?)?;
            }
        }
    }
    Ok(())
}

type Draw = fn(&Page, &ImageOptions) -> Result<Vec<u8>, RenderError>;

const KINDS: &str = "The file must end in .pdf, .docx, .md, .svg, .png, .webp, .tif, .jpg, .musicxml, .mxl, .mid or .melodia";

/// How to draw a page for a kind of file.
fn drawing(kind: &str) -> Option<Draw> {
    Some(match kind {
        "svg" => |page, _| Ok(melodia_render::svg(page).into_bytes()),
        "png" => melodia_render::png,
        "webp" => melodia_render::webp,
        "tif" | "tiff" => melodia_render::tiff,
        "jpg" | "jpeg" => melodia_render::jpeg,
        _ => return None,
    })
}

/// Writes a text file with links to drawings beside it.
fn markdown(
    document: &Document,
    pages: &[Page],
    is_excerpt: bool,
    file: &Path,
) -> Result<(), Box<dyn Error>> {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let mut pictures = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let name = format!("{stem}-music-{}.svg", index + 1);
        std::fs::write(file.with_file_name(&name), melodia_render::svg(page))?;
        pictures.push((name, format!("Music {}", index + 1)));
    }
    let words = MarkdownWords {
        lyrics: "Lyrics".to_owned(),
        verse: "Verse".to_owned(),
        chorus: "Chorus".to_owned(),
        section: "Section".to_owned(),
    };
    let piece = document.pieces.first().filter(|_| !is_excerpt);
    std::fs::write(file, write_markdown(piece, &pictures, &words))?;
    Ok(())
}

/// What to draw instead of whole pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// Each line of music by itself.
    Lines,
    /// These measures of the first piece, counted from 1.
    Measures(usize, usize),
}

impl Part {
    fn draw(self, document: &Document) -> Result<Vec<Cropped>, Box<dyn Error>> {
        let layout = document.score().ok_or("The score is empty")?;
        let Self::Measures(first, last) = self else {
            return Ok(lines_of(document, layout, MARGIN));
        };
        let piece = document.pieces.first().ok_or("The score is empty")?;
        let measure = |number: usize| {
            let measure = piece.measures.get(number - 1);
            let count = piece.measures.len();
            measure.ok_or_else(|| format!("The score has only {count} measures"))
        };
        let asked = Excerpt {
            piece: piece.id,
            first: measure(first)?.id,
            last: measure(last)?.id,
            staves: Vec::new(),
            time: false,
            barline: false,
            names: false,
            numbers: false,
        };
        Ok(excerpt(document, layout, &asked, MARGIN))
    }
}

/// Reads measures such as "5-8" or "5".
fn read_measures(typed: &str) -> Option<Part> {
    let (first, last) = typed.split_once('-').unwrap_or((typed, typed));
    let (first, last) = (first.trim().parse().ok()?, last.trim().parse().ok()?);
    (1 <= first && first <= last).then_some(Part::Measures(first, last))
}

/// Writes lines of music as a Word file, each as a picture. A whole score has
/// its title and names above them.
fn word_lines(
    document: &Document,
    lines: &[Cropped],
    is_whole: bool,
    file: &Path,
    image: &ImageOptions,
) -> Result<(), Box<dyn Error>> {
    let layout = document.score().ok_or("The score is empty")?;
    let piece = document.pieces.first().ok_or("The score is empty")?;
    let info = &piece.info;
    let headings = [
        Heading::Title(&info.title),
        Heading::Subtitle(&info.subtitle),
        Heading::Name(&info.composer),
    ];
    let headings: &[Heading<'_>] = if is_whole { &headings } else { &[] };
    let describe = |index| format!("{} ({})", info.title, index + 1);
    let title = &info.title;
    let contents =
        melodia_render::word_lines(lines, &layout.page, title, headings, describe, image)?;
    std::fs::write(file, contents)?;
    Ok(())
}

/// Writes the first piece of a score as MusicXML.
fn musicxml(document: &Document, file: &Path, compressed: bool) -> Result<(), Box<dyn Error>> {
    let piece = document.pieces.first().ok_or("The score is empty")?;
    let export = write_musicxml(document, piece, SOFTWARE);
    for (what, count) in &export.left_out {
        eprintln!("Left out: {what:?} ({count})");
    }
    if compressed {
        std::fs::write(file, compress_musicxml(&export.xml)?)?;
    } else {
        std::fs::write(file, export.xml)?;
    }
    Ok(())
}

/// Adds the page number to a file name when there are several.
fn numbered(file: &Path, index: usize, count: usize) -> PathBuf {
    if count == 1 {
        return file.to_owned();
    }
    let part = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, kind) = (part(file.file_stem()), part(file.extension()));
    file.with_file_name(format!("{stem}-{}.{kind}", index + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_measures_as_people_type_them() {
        assert_eq!(read_measures("5-8"), Some(Part::Measures(5, 8)));
        assert_eq!(read_measures("3"), Some(Part::Measures(3, 3)));
        for wrong in ["", "0", "0-2", "4-2", "a", "3-"] {
            assert_eq!(read_measures(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn several_pages_give_numbered_files() {
        let file = Path::new("out/waltz.no2.png");
        assert_eq!(numbered(file, 0, 1), file);
        assert_eq!(numbered(file, 1, 3), Path::new("out/waltz.no2-2.png"));
    }
}

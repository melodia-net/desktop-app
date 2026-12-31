//! Turns scores into other files.

use std::error::Error;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use melodia_formats::{compress_musicxml, write_melodia, write_musicxml};
use melodia_model::Document;
use melodia_render::ImageOptions;

const SOFTWARE: &str = concat!("melodia-cli ", env!("CARGO_PKG_VERSION"));

pub(crate) fn run(arguments: &[&str]) -> Result<(), Box<dyn Error>> {
    let mut paths: Vec<&Path> = Vec::new();
    let mut keep_breaks = true;
    let mut music_font = None;
    let mut image = ImageOptions::default();
    let mut rest = arguments.iter();
    while let Some(&argument) = rest.next() {
        match argument {
            "--music-font" => music_font = Some(rest.next().ok_or("--music-font needs a name")?),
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
    if ["musicxml", "mxl"].contains(&kind.as_str()) {
        return musicxml(&document, file, kind == "mxl");
    }
    if kind == "melodia" {
        std::fs::write(file, write_melodia(&document, SOFTWARE)?)?;
        return Ok(());
    }
    let pages = melodia_engrave::layout(&document);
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
        "svg" => {
            for (index, page) in pages.iter().enumerate() {
                let file = numbered(file, index, pages.len());
                std::fs::write(file, melodia_render::svg(page))?;
            }
        }
        "png" => {
            for (index, page) in pages.iter().enumerate() {
                let file = numbered(file, index, pages.len());
                std::fs::write(file, melodia_render::png(page, &image)?)?;
            }
        }
        "webp" => {
            for (index, page) in pages.iter().enumerate() {
                let file = numbered(file, index, pages.len());
                std::fs::write(file, melodia_render::webp(page, &image)?)?;
            }
        }
        _ => {
            return Err(
                "The file must end in .pdf, .docx, .svg, .png, .webp, .musicxml, .mxl or .melodia"
                    .into(),
            );
        }
    }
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
    fn several_pages_give_numbered_files() {
        let file = Path::new("out/waltz.no2.png");
        assert_eq!(numbered(file, 0, 1), file);
        assert_eq!(numbered(file, 1, 3), Path::new("out/waltz.no2-2.png"));
    }
}

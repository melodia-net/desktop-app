//! Draws engraved pages to the screen, printers, PDF, SVG and images.
//!
//! Every output draws the same instructions from `melodia-engrave`, so paper
//! matches the screen.

mod image;
mod outline;
mod pdf;
#[cfg(windows)]
mod printer;
mod svg;
mod word;

use std::fmt;

pub use image::{ImageOptions, png, webp};
pub use outline::outline;
pub use pdf::pdf;
#[cfg(windows)]
pub use printer::{PageSize, PrintError, PrintOptions, Printers};
pub use svg::svg;
pub use word::{Heading, word, word_lines};

/// Why a page could not be drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The page has no size, or is too large for the format.
    PageSize,
    /// The file could not be put together.
    Format(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PageSize => write!(f, "the page is empty or too large for this format"),
            Self::Format(reason) => write!(f, "the file could not be written: {reason}"),
        }
    }
}

impl std::error::Error for RenderError {}

#[cfg(test)]
mod tests {
    use melodia_engrave::layout;
    use melodia_model::Document;

    use super::*;

    #[test]
    fn a_page_can_be_written_in_every_format() {
        let pages = layout(&Document::default());
        let file = pdf(&pages, "Étude").unwrap();
        assert!(file.starts_with(b"%PDF-"));

        let drawing = svg(&pages[0]);
        assert!(drawing.contains("width=\"210mm\""), "{drawing}");
        assert_eq!(drawing.matches("<line").count(), 7, "staff and barlines");

        let options = ImageOptions {
            dots_per_inch: 50,
            transparent: false,
        };
        let picture = png(&pages[0], &options).unwrap();
        let reader = ::png::Decoder::new(std::io::Cursor::new(picture));
        let reader = reader.read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (413, 585));

        for transparent in [false, true] {
            let options = ImageOptions {
                transparent,
                ..options
            };
            let picture = webp(&pages[0], &options).unwrap();
            let reader = image_webp::WebPDecoder::new(std::io::Cursor::new(picture)).unwrap();
            assert_eq!(reader.dimensions(), (413, 585));
            assert_eq!(reader.has_alpha(), transparent);
        }
    }
}

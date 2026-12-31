//! Reads and writes scores: `.melodia`, MusicXML, MNX and
//! Markdown.

mod markdown;
mod melodia;
mod musicxml;

pub use markdown::{MarkdownWords, write_markdown};
pub use melodia::{MelodiaError, read_melodia, write_melodia};
pub use musicxml::{
    Export, Import, LeftOut, MusicXmlError, MusicXmlOptions, compress_musicxml, read_musicxml,
    write_musicxml,
};

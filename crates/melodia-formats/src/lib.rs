//! Reads and writes scores: `.melodia`, MusicXML and MNX.

mod musicxml;

pub use musicxml::{
    Export, Import, LeftOut, MusicXmlError, MusicXmlOptions, compress_musicxml, read_musicxml,
    write_musicxml,
};

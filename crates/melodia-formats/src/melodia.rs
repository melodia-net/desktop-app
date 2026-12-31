//! Reads and writes `.melodia`, Melodia's own format.
//!
//! A file is a ZIP archive with two entries:
//!
//! - `mimetype` comes first and uncompressed, so that the kind of file can be
//!   seen without unpacking.
//! - `score.json` holds a version number, the program that wrote it and the
//!   whole [`Document`], under the names that the model uses. What has its
//!   usual value is left out.
//!
//! The model decides what the file looks like. So any change to a type of the
//! model that is saved needs a higher [`FORMAT`], and files of every older
//! number must still open. The test beside this module keeps a file of each.

use std::fmt;
use std::io::{Cursor, Read, Write as _};

use melodia_model::Document;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// The version that is written.
const FORMAT: u32 = 1;

const KIND: &str = "application/vnd.melodia";
const SCORE: &str = "score.json";

/// No score is anywhere near this large, but a damaged or hostile archive can
/// claim to be.
const MAX_JSON_BYTES: u64 = 1024 * 1024 * 1024;

/// Why a `.melodia` file could not be read.
#[derive(Debug)]
pub enum MelodiaError {
    /// It is not a `.melodia` file, or is damaged.
    Archive(zip::result::ZipError),
    /// The score in it is damaged.
    Score(serde_json::Error),
    /// The score is too large to be real.
    TooLarge,
    /// A newer version of the program wrote it.
    Newer,
}

impl fmt::Display for MelodiaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Archive(error) => write!(f, "the file is damaged: {error}"),
            Self::Score(error) => write!(f, "the score in the file is damaged: {error}"),
            Self::TooLarge => write!(f, "the score is too large"),
            Self::Newer => write!(f, "a newer version of the program wrote the file"),
        }
    }
}

impl std::error::Error for MelodiaError {}

/// What can be read whatever the version.
#[derive(Deserialize)]
struct Header {
    format: u32,
}

#[derive(Serialize)]
struct Writing<'a> {
    format: u32,
    software: &'a str,
    document: &'a Document,
}

#[derive(Deserialize)]
struct Reading {
    document: Document,
}

/// Writes a document as a `.melodia` file. `software` is the name and version
/// of the program, which goes into the file. The same document always gives the
/// same bytes.
///
/// # Errors
/// Fails only if the score is too large for the format.
pub fn write_melodia(document: &Document, software: &str) -> Result<Vec<u8>, MelodiaError> {
    let json = serde_json::to_vec(&Writing {
        format: FORMAT,
        software,
        document,
    })
    .map_err(MelodiaError::Score)?;
    let pack = || {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        archive.start_file(
            "mimetype",
            options.compression_method(CompressionMethod::Stored),
        )?;
        archive.write_all(KIND.as_bytes())?;
        archive.start_file(SCORE, options)?;
        archive.write_all(&json)?;
        Ok(archive.finish()?.into_inner())
    };
    pack().map_err(MelodiaError::Archive)
}

/// Reads a `.melodia` file.
///
/// # Errors
/// Fails if the file is damaged, or if a newer version of the program wrote it.
pub fn read_melodia(bytes: &[u8]) -> Result<Document, MelodiaError> {
    let unpack = || {
        let mut archive = ZipArchive::new(Cursor::new(bytes))?;
        let mut json = Vec::new();
        let score = archive.by_name(SCORE)?;
        // Reading to the end also checks that nothing is damaged.
        score.take(MAX_JSON_BYTES + 1).read_to_end(&mut json)?;
        Ok(json)
    };
    let json = unpack().map_err(MelodiaError::Archive)?;
    if json.len() as u64 > MAX_JSON_BYTES {
        return Err(MelodiaError::TooLarge);
    }
    read_score(&json)
}

fn read_score(json: &[u8]) -> Result<Document, MelodiaError> {
    let header: Header = serde_json::from_slice(json).map_err(MelodiaError::Score)?;
    if header.format > FORMAT {
        return Err(MelodiaError::Newer);
    }
    let file: Reading = serde_json::from_slice(json).map_err(MelodiaError::Score)?;
    Ok(file.document)
}

#[cfg(test)]
mod tests;

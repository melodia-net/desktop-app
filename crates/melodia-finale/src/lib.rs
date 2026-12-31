//! Reads Finale's `.musx` and `.mus` files into a Melodia score.
//!
//! A `.musx` file is unpacked here. The data in it, or a whole `.mus` file, goes
//! to a helper program that is written in C++ and builds on MIT-licensed
//! libraries. Its answer becomes a [`Document`].
//!
//! ```no_run
//! # fn main() -> Result<(), melodia_finale::ImportError> {
//! let reader = melodia_finale::Reader::find()?;
//! let file = std::fs::read("Waltz.musx").unwrap_or_default();
//! let import = melodia_finale::import(&file, &reader)?;
//! println!("{} pieces", import.document.pieces.len());
//! # Ok(())
//! # }
//! ```

mod container;
mod exchange;
mod import;
mod process;
mod report;

use melodia_model::Document;

pub use process::Reader;
pub use report::{ImportError, Loss, Report, Version};

/// A score that was read, and what to tell about it.
#[derive(Clone, Debug)]
pub struct Import {
    /// The score.
    pub document: Document,
    /// What did not come along.
    pub report: Report,
}

/// Reads a `.musx` or `.mus` file.
///
/// It can take some seconds, so call it from a background thread.
///
/// # Errors
/// When the file cannot be read at all. Anything less is in the [`Report`].
pub fn import(file: &[u8], reader: &Reader) -> Result<Import, ImportError> {
    let (kind, data) = container::unpack(file)?;
    from_reader(&reader.read(kind, data)?)
}

fn from_reader(answer: &[u8]) -> Result<Import, ImportError> {
    let wrong = |reason: String| ImportError::ReaderFailed(reason);
    let score: exchange::Score =
        serde_json::from_slice(answer).map_err(|error| wrong(error.to_string()))?;
    if score.format != exchange::FORMAT {
        return Err(wrong(format!("format {} is not known", score.format)));
    }
    if score.staves.is_empty() || score.measures.is_empty() {
        return Err(ImportError::Empty);
    }
    Ok(import::import(&score))
}

#[cfg(test)]
mod tests;

//! Finds the score inside a `.musx` file.

use std::io::{Cursor, Read};

use flate2::read::GzDecoder;
use zip::ZipArchive;

use crate::ImportError;

/// A score of a thousand pages stays far below these.
const MAX_PACKED: u64 = 256 << 20;
const MAX_UNPACKED: u64 = 1 << 30;

/// The two kinds of file, as the helper program knows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Finale 2012 and older.
    Mus,
    /// The text from inside a file of Finale 2014 or newer.
    EnigmaXml,
}

/// Unpacks a `.musx` file. Any other file is passed on as it is.
pub(crate) fn unpack(file: &[u8]) -> Result<(Kind, Vec<u8>), ImportError> {
    if !file.starts_with(b"PK") {
        return Ok((Kind::Mus, file.to_vec()));
    }
    let mut archive = ZipArchive::new(Cursor::new(file)).map_err(|_| ImportError::Damaged)?;
    let score = archive
        .by_name("score.dat")
        .map_err(|_| ImportError::NotFinale)?;
    let mut packed = read_at_most(score, MAX_PACKED)?;
    unscramble(&mut packed);
    let text = read_at_most(GzDecoder::new(packed.as_slice()), MAX_UNPACKED)?;
    Ok((Kind::EnigmaXml, text))
}

fn read_at_most(source: impl Read, limit: u64) -> Result<Vec<u8>, ImportError> {
    let mut bytes = Vec::new();
    let read = source.take(limit + 1).read_to_end(&mut bytes);
    if bytes.len() as u64 > limit {
        return Err(ImportError::TooLarge);
    }
    read.map_err(|_| ImportError::Damaged)?;
    Ok(bytes)
}

/// Finale mixes the bytes with a fixed series of numbers, which starts again
/// every 128 KiB. Doing it twice gives the original.
///
/// The series is documented by the MIT-licensed denigma.
fn unscramble(bytes: &mut [u8]) {
    for block in bytes.chunks_mut(0x20000) {
        let mut state = 0x2800_6D45_u32;
        for byte in block {
            state = state.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
            let upper = state >> 16;
            // The lowest byte is all that is used.
            *byte ^= (upper + upper / 255).to_le_bytes()[0];
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::{Compression, write::GzEncoder};
    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;

    fn musx(name: &str, score: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(score).unwrap();
        let mut packed = encoder.finish().unwrap();
        unscramble(&mut packed);
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        archive.write_all(&packed).unwrap();
        archive.finish().unwrap().into_inner()
    }

    #[test]
    fn a_musx_file_is_unpacked() {
        // Long enough, and random enough, to need a second block.
        let mut number = 1_u32;
        let score: Vec<u8> = std::iter::repeat_with(|| {
            number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            number.to_le_bytes()[3]
        })
        .take(200_000)
        .collect();
        let file = musx("score.dat", &score);
        assert!(file.len() > 0x20000);
        assert_eq!(unpack(&file), Ok((Kind::EnigmaXml, score)));
    }

    #[test]
    fn an_older_file_is_passed_on() {
        let file = b"ENIGMA BINARY FILE";
        assert_eq!(unpack(file), Ok((Kind::Mus, file.to_vec())));
    }

    #[test]
    fn other_archives_and_damaged_files_are_refused() {
        let file = musx("word/document.xml", b"");
        assert_eq!(unpack(&file), Err(ImportError::NotFinale));
        let file = musx("score.dat", b"<finale/>");
        assert_eq!(unpack(&file[..40]), Err(ImportError::Damaged));
    }
}

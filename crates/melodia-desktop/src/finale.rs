//! Opens Finale files.

use melodia_app::{Message, Opened};
use melodia_finale::{ImportError, Loss};

/// Reads Finale files.
pub(crate) fn reader() -> melodia_app::Reader {
    melodia_app::Reader {
        extensions: &["musx", "mus"],
        read: Box::new(open),
    }
}

fn open(contents: &[u8]) -> Result<Opened, Message> {
    let import = melodia_finale::Reader::find()
        .and_then(|reader| melodia_finale::import(contents, &reader))
        .map_err(|error| Message::new(reason(&error)))?;
    let losses = import.report.losses.iter();
    let mut warnings: Vec<Message> = losses
        .map(|(&loss, &count)| Message {
            key: description(loss),
            count: Some(count),
        })
        .collect();
    if !import.report.problems.is_empty() {
        warnings.push(Message {
            key: "finale-problem",
            count: Some(import.report.problems.len()),
        });
    }
    Ok(Opened {
        document: import.document,
        warnings,
    })
}

const fn reason(error: &ImportError) -> &'static str {
    match error {
        ImportError::NotFinale | ImportError::Empty => "open-not-a-score",
        ImportError::Damaged | ImportError::Unreadable(_) => "open-damaged",
        ImportError::TooLarge => "open-too-large",
        ImportError::TimedOut => "finale-timed-out",
        ImportError::ReaderMissing => "finale-reader-missing",
        ImportError::ReaderFailed(_) => "finale-reader-failed",
    }
}

const fn description(loss: Loss) -> &'static str {
    match loss {
        Loss::Key => "finale-key",
        Loss::TimeSignature => "finale-time-signature",
        Loss::Barline => "finale-barline",
        Loss::Jump => "finale-jump",
        Loss::MeasureNumbers => "finale-measure-numbers",
        Loss::HiddenEnding => "finale-hidden-ending",
        Loss::Clef => "finale-clef",
        Loss::StaffLines => "finale-staff-lines",
        Loss::StaffSetting => "finale-staff-setting",
        Loss::NameChange => "finale-name-change",
        Loss::Duration => "finale-duration",
        Loss::Tuplet => "finale-tuplet",
        Loss::Timing => "finale-timing",
        Loss::NoteHead => "finale-notehead",
        Loss::CrossStaff => "finale-cross-staff",
        Loss::Articulation => "finale-articulation",
        Loss::ShapeExpression => "finale-shape-expression",
        Loss::Enclosure => "finale-enclosure",
        Loss::SlurShape => "finale-slur-shape",
        Loss::Line => "finale-line",
        Loss::ChordSymbol => "finale-chord-symbol",
        Loss::Fretboard => "finale-fretboard",
        Loss::Adjustment => "finale-adjustment",
        Loss::Picture => "finale-picture",
        Loss::Ossia => "finale-ossia",
        Loss::TextSymbol => "finale-text-symbol",
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// The other languages are compared with English in `melodia-app`.
    fn english() -> String {
        let locales = concat!(env!("CARGO_MANIFEST_DIR"), "/../melodia-app/locales");
        let features = fs::read_dir(format!("{locales}/en")).unwrap();
        let mut files: Vec<_> = features.map(|file| file.unwrap().path()).collect();
        files.push(format!("{locales}/en.ftl").into());
        let texts = files.iter().map(|file| fs::read_to_string(file).unwrap());
        // A key is looked for at the start of a line.
        texts.map(|text| format!("\n{text}")).collect()
    }

    #[test]
    fn everything_it_says_has_a_text() {
        let source = include_str!("finale.rs");
        // Every key stands in the two lists above, or in `open`.
        let code = source.split("#[cfg(test)]").next().unwrap();
        let keys: Vec<&str> = code
            .split('"')
            .filter(|part| part.starts_with("finale-") || part.starts_with("open-"))
            .collect();
        assert!(keys.len() > 30);
        let english = english();
        for key in keys {
            let start = format!("\n{key} =");
            assert!(english.contains(&start), "no text for {key}");
        }
    }

    #[test]
    fn another_kind_of_file_is_refused() {
        // Old Finale files have no mark that is known here, so the helper decides.
        let key = open(b"not a score").unwrap_err().key;
        if melodia_finale::Reader::find().is_ok() {
            assert_eq!(key, "open-damaged");
        } else {
            assert_eq!(key, "finale-reader-missing");
        }
    }
}

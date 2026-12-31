//! Melodia on the command line: batch conversion, printing and checking.

use std::process::ExitCode;

use melodia_finale::{Import, Reader};
use melodia_model::Document;

const HELP: &str = "\
Usage: melodia-cli inspect FILE...

Commands:
  inspect  Read Finale files and tell what is in them, and what was left out";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.split_first() {
        Some((command, files)) if command == "inspect" && !files.is_empty() => {
            let failed = files.iter().filter(|file| !inspect(file)).count();
            ExitCode::from(u8::from(failed > 0))
        }
        Some((version, [])) if version == "--version" => {
            println!("melodia-cli {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{HELP}");
            ExitCode::from(2)
        }
    }
}

/// Prints what is in a file. False when it could not be read.
fn inspect(file: &str) -> bool {
    println!("{file}");
    let result = std::fs::read(file)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            let reader = Reader::find().map_err(|error| error.to_string())?;
            melodia_finale::import(&bytes, &reader).map_err(|error| error.to_string())
        });
    match result {
        Ok(import) => {
            describe(&import);
            true
        }
        Err(error) => {
            println!("  Could not be read: {error}");
            false
        }
    }
}

fn describe(Import { document, report }: &Import) {
    if let Some(version) = report.saved_by {
        println!("  Saved by Finale {}.{}", version.major, version.minor);
    }
    describe_document(document);
    for (loss, count) in &report.losses {
        println!("  Changed or left out: {loss:?} ({count})");
    }
    for problem in &report.problems {
        println!("  Problem in the file: {problem}");
    }
}

fn describe_document(document: &Document) {
    for piece in &document.pieces {
        let title = match piece.info.title.as_str() {
            "" => "Untitled",
            title => title,
        };
        println!("  {title}");
        for instrument in &piece.instruments {
            let name = instrument.name.to_plain();
            println!("    {name} ({} staves)", instrument.staves.len());
        }
        let notes: usize = piece.entries().map(|(_, _, entry)| entry.notes.len()).sum();
        println!(
            "    {} measures, {notes} notes, {} lines and slurs",
            piece.measures.len(),
            piece.lines.len()
        );
    }
    for layout in &document.layouts {
        let systems: usize = layout.pieces.values().map(|one| one.systems.len()).sum();
        println!("  {}: {systems} systems", layout.name.to_plain());
    }
}

//! Melodia on the command line: batch conversion, printing and checking.

mod wav;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use melodia_audio::{Renderer, SoundBank};
use melodia_finale::{Import, Reader};
use melodia_formats::{
    MusicXmlOptions, compress_musicxml, read_melodia, read_musicxml, write_melodia, write_musicxml,
};
use melodia_model::Document;

const HELP: &str = "\
Usage:
  melodia-cli sound SCORE FILE.wav   Play a score into a sound file
  melodia-cli convert SCORE RESULT   Turn a score into .melodia, .musicxml or .mxl
  melodia-cli inspect FILE...        Tell what is in Finale files, and what is left out

A score is a Melodia, MusicXML or Finale file.";

/// The instruments that come with Melodia.
static SOUNDS: &[u8] = include_bytes!("../../melodia-audio/sounds/MuseScore_General_Lite.sf3");

/// Frames per second in sound files, as on a CD.
const RATE: u32 = 44_100;
/// Seconds after the last note, in which it rings out.
const ENDING: usize = 3;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments[..] {
        ["inspect", ref files @ ..] if !files.is_empty() => {
            let failed = files.iter().filter(|file| !inspect(file)).count();
            return ExitCode::from(u8::from(failed > 0));
        }
        ["convert", score, file] => convert(score.as_ref(), file.as_ref()),
        ["sound", score, file] => sound(score.as_ref(), file.as_ref()),
        _ => {
            println!("Melodia {}\n\n{HELP}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Reads a score of any kind that Melodia knows.
fn read(score: &Path) -> Result<Document, Box<dyn Error>> {
    let extension = score.extension().unwrap_or_default();
    if ["mus", "musx"]
        .iter()
        .any(|finale| extension.eq_ignore_ascii_case(finale))
    {
        return Ok(read_finale(score)?.document);
    }
    if extension.eq_ignore_ascii_case("melodia") {
        return Ok(read_melodia(&std::fs::read(score)?)?);
    }
    let import = read_musicxml(&std::fs::read(score)?, MusicXmlOptions::default())?;
    Ok(import.document)
}

fn read_finale(file: &Path) -> Result<Import, Box<dyn Error>> {
    let reader = Reader::find()?;
    Ok(melodia_finale::import(&std::fs::read(file)?, &reader)?)
}

/// Writes a score as another kind of file. MusicXML gets the first piece.
fn convert(score: &Path, file: &Path) -> Result<(), Box<dyn Error>> {
    const SOFTWARE: &str = concat!("melodia-cli ", env!("CARGO_PKG_VERSION"));
    let extension = file.extension().unwrap_or_default();
    let is = |kind| extension.eq_ignore_ascii_case(kind);
    if !["melodia", "musicxml", "mxl"].into_iter().any(is) {
        return Err("The result has to end in .melodia, .musicxml or .mxl".into());
    }
    let document = read(score)?;
    if is("melodia") {
        std::fs::write(file, write_melodia(&document, SOFTWARE)?)?;
        return Ok(());
    }
    let piece = document.pieces.first().ok_or("The score is empty")?;
    let export = write_musicxml(&document, piece, SOFTWARE);
    for (what, count) in &export.left_out {
        eprintln!("Left out: {what:?} ({count})");
    }
    if is("mxl") {
        std::fs::write(file, compress_musicxml(&export.xml)?)?;
    } else {
        std::fs::write(file, export.xml)?;
    }
    Ok(())
}

/// Plays the first piece of a score into a sound file.
fn sound(score: &Path, file: &Path) -> Result<(), Box<dyn Error>> {
    let document = read(score)?;
    let piece = document.pieces.first().ok_or("The score is empty")?;
    let rendition = melodia_play::perform(piece, |_| true);

    let mut bank = SoundBank::new(SOUNDS)?;
    let mut renderer = Renderer::new(&mut bank, Arc::new(rendition.performance), RATE)?;
    let mut frames = Vec::new();
    let mut ending = ENDING * RATE as usize;
    let (mut left, mut right) = ([0.0; 1024], [0.0; 1024]);
    while ending > 0 {
        renderer.render(&mut left, &mut right);
        frames.extend(left.into_iter().zip(right));
        if renderer.is_finished() {
            ending = ending.saturating_sub(left.len());
        }
    }
    std::fs::write(file, wav::stereo(&frames, RATE)?)?;
    Ok(())
}

/// Prints what is in a file. False when it could not be read.
fn inspect(file: &str) -> bool {
    println!("{file}");
    match read_finale(file.as_ref()) {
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

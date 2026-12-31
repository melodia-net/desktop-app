//! Melodia on the command line: batch conversion, printing and checking.

mod convert;
mod wav;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use melodia_audio::{Renderer, SoundBank};
use melodia_finale::{Import, Reader};
use melodia_formats::{MusicXmlOptions, read_melodia, read_musicxml};
use melodia_midi::{MidiOptions, read_midi};
use melodia_model::Document;

const HELP: &str = "\
Usage:
  melodia-cli convert SCORE FILE     Turn a score into .pdf, .docx, .svg,
                                     .png, .webp, .musicxml, .mxl, .mid or
                                     .melodia
      --dpi NUMBER                   Pixels in an inch for .png, .webp and
                                     .docx, 300 if left out
      --music-font NAME              'Finale Maestro' or 'Bravura', instead of the
                                     font of the score
      --lines                        Draw each line of music by itself, without
                                     the white around it
      --measures NUMBERS             Draw only these measures, such as 5-8,
                                     without time signature and last barline
      --new-breaks                   Find new line and page breaks instead of
                                     keeping those of the score
  melodia-cli sound SCORE FILE.wav   Play a score into a sound file
  melodia-cli inspect FILE...        Tell what is in Finale files, and what is left out

A score is a Melodia, MusicXML, MIDI or Finale file. A .svg, .png or .webp file
holds one page or line, so a longer score gives numbered files.";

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
        ["convert", ref rest @ ..] => convert::run(rest),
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

/// Reads a score of any kind that Melodia knows. Its line and page breaks are
/// kept or left out.
fn read(score: &Path, keep_breaks: bool) -> Result<Document, Box<dyn Error>> {
    let extension = score.extension().unwrap_or_default();
    let is = |kind| extension.eq_ignore_ascii_case(kind);
    if ["mid", "midi"].into_iter().any(is) {
        let contents = std::fs::read(score)?;
        let import = read_midi(&contents, MidiOptions::default())?;
        if import.is_damaged {
            eprintln!("Some of the MIDI file could not be read, so music may be missing");
        }
        return Ok(import.document);
    }
    if !["mus", "musx", "melodia"].into_iter().any(is) {
        let options = MusicXmlOptions { keep_breaks };
        let import = read_musicxml(&std::fs::read(score)?, options)?;
        for (name, count) in &import.left_out {
            eprintln!("Not read yet: {name} ({count} times)");
        }
        return Ok(import.document);
    }
    let mut document = if is("melodia") {
        read_melodia(&std::fs::read(score)?)?
    } else {
        read_finale(score)?.document
    };
    if !keep_breaks {
        for layout in &mut document.layouts {
            for piece in layout.pieces.values_mut() {
                piece.systems.clear();
                piece.measure_widths.clear();
            }
        }
    }
    Ok(document)
}

fn read_finale(file: &Path) -> Result<Import, Box<dyn Error>> {
    let reader = Reader::find()?;
    Ok(melodia_finale::import(&std::fs::read(file)?, &reader)?)
}

/// Plays the first piece of a score into a sound file.
fn sound(score: &Path, file: &Path) -> Result<(), Box<dyn Error>> {
    let document = read(score, true)?;
    let piece = document.pieces.first().ok_or("The score is empty")?;
    let rendition = melodia_play::perform(piece, |_| true);

    let mut bank = SoundBank::new(SOUNDS)?;
    let mut renderer = Renderer::new(&mut bank, Arc::new(rendition.performance), RATE)?;
    renderer.set_levels(&melodia_play::levels(piece, &rendition.staves, |one| {
        one.mix
    }));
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

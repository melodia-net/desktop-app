//! Melodia on the command line: batch conversion, printing and checking.

mod wav;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use melodia_audio::{Renderer, SoundBank};
use melodia_formats::{MusicXmlOptions, read_musicxml};

const HELP: &str = "\
Usage:
  melodia-cli sound SCORE FILE.wav   Play a MusicXML score into a sound file";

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

/// Plays the first piece of a score into a sound file.
fn sound(score: &Path, file: &Path) -> Result<(), Box<dyn Error>> {
    let import = read_musicxml(&std::fs::read(score)?, MusicXmlOptions::default())?;
    let piece = import.document.pieces.first().ok_or("The score is empty")?;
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

//! Makes sound files.

use std::fmt;

use flacenc::bitsink::ByteSink;
use flacenc::component::BitRepr;
use flacenc::error::{SourceError, Verify};
use flacenc::source::{Fill, Source};

use crate::renderer::Renderer;

/// No sound that is softer than this can be heard after the music.
const SILENCE: f32 = 0.0001;
/// The longest that sounds may ring after the music, in seconds.
const RINGING: u32 = 10;
/// So much silence is left at the end, in seconds.
const END: f32 = 0.5;
/// Frames that are made in one go.
const BLOCK: usize = 1024;

/// A sound of someone playing a whole performance, with 16 bits for each sample.
#[derive(Clone, Debug)]
pub struct Recording {
    /// The left and the right side.
    frames: Vec<[i16; 2]>,
    rate: u32,
}

/// Why a sound file could not be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordingError {
    /// WAV files end at 4 gigabytes, which is after more than six hours.
    TooLong,
    /// The sound could not be compressed.
    Compression(String),
}

impl fmt::Display for RecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => f.write_str("the sound is too long for this kind of file"),
            Self::Compression(reason) => write!(f, "the sound cannot be compressed: {reason}"),
        }
    }
}

impl std::error::Error for RecordingError {}

impl Recording {
    /// Plays everything until the last sound is gone.
    #[must_use]
    pub fn new(mut renderer: Renderer) -> Self {
        let rate = renderer.rate();
        let mut frames = Vec::new();
        let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
        // Where the last sound ends that can be heard.
        let mut heard = 0;
        let mut ringing = 0;
        while ringing < (RINGING * rate) as usize {
            renderer.render(&mut left, &mut right);
            for (left, right) in left.iter().zip(&right) {
                frames.push([sample(*left), sample(*right)]);
                if left.abs().max(right.abs()) > SILENCE {
                    heard = frames.len();
                }
            }
            if renderer.is_finished() {
                ringing += BLOCK;
                if frames.len() - heard > rate as usize {
                    break;
                }
            }
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            clippy::cast_sign_loss,
            reason = "sample rates are small"
        )]
        frames.truncate(heard + (END * rate as f32) as usize);
        Self { frames, rate }
    }

    /// A WAV file, which every program can open.
    ///
    /// # Errors
    ///
    /// Fails when the sound is too long for the format.
    pub fn wav(&self) -> Result<Vec<u8>, RecordingError> {
        let length = u32::try_from(self.frames.len() * 4);
        let length = length.ok().filter(|length| *length <= u32::MAX - 36);
        let length = length.ok_or(RecordingError::TooLong)?;
        let mut file = Vec::with_capacity(self.frames.len() * 4 + 44);
        file.extend(b"RIFF");
        file.extend((length + 36).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16_u32.to_le_bytes());
        // Uncompressed, with two channels.
        file.extend([1, 0, 2, 0]);
        file.extend(self.rate.to_le_bytes());
        file.extend((self.rate * 4).to_le_bytes());
        // Four bytes for each frame, and 16 bits for each sample.
        file.extend([4, 0, 16, 0]);
        file.extend(b"data");
        file.extend(length.to_le_bytes());
        for value in self.frames.as_flattened() {
            file.extend(value.to_le_bytes());
        }
        Ok(file)
    }

    /// A FLAC file, which is about half as large and sounds exactly the same.
    ///
    /// # Errors
    ///
    /// Fails when the encoder does.
    pub fn flac(&self) -> Result<Vec<u8>, RecordingError> {
        let reason = |error: &dyn fmt::Debug| RecordingError::Compression(format!("{error:?}"));
        let config = flacenc::config::Encoder::default().into_verified();
        let config = config.map_err(|(_, error)| reason(&error))?;
        let source = Frames {
            left: &self.frames,
            rate: self.rate as usize,
        };
        let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size);
        let stream = stream.map_err(|error| reason(&error))?;
        let mut file = ByteSink::new();
        stream.write(&mut file).map_err(|error| reason(&error))?;
        Ok(file.into_inner())
    }
}

fn sample(value: f32) -> i16 {
    #[expect(clippy::cast_possible_truncation, reason = "it is limited first")]
    let value = (value.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
    value
}

/// Hands out frames to the FLAC encoder.
struct Frames<'a> {
    left: &'a [[i16; 2]],
    rate: usize,
}

impl Source for Frames<'_> {
    fn channels(&self) -> usize {
        2
    }

    fn bits_per_sample(&self) -> usize {
        16
    }

    fn sample_rate(&self) -> usize {
        self.rate
    }

    fn read_samples<F: Fill>(&mut self, size: usize, block: &mut F) -> Result<usize, SourceError> {
        let (next, left) = self.left.split_at(size.min(self.left.len()));
        self.left = left;
        let samples: Vec<i32> = next.as_flattened().iter().copied().map(i32::from).collect();
        block.fill_interleaved(&samples)?;
        Ok(next.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wav_file_describes_the_sound() {
        let recording = Recording {
            frames: vec![[0, i16::MAX], [-i16::MAX, 1]],
            rate: 44_100,
        };
        let file = recording.wav().unwrap();
        assert_eq!(file.len(), 52);
        assert_eq!(file[4..8], 44_u32.to_le_bytes());
        assert_eq!(file[24..28], 44_100_u32.to_le_bytes());
        assert_eq!(file[44..], [0, 0, 0xFF, 0x7F, 0x01, 0x80, 1, 0]);
    }

    #[test]
    fn samples_are_limited() {
        assert_eq!(sample(2.0), i16::MAX);
        assert_eq!(sample(-1.0), -i16::MAX);
        assert_eq!(sample(0.0), 0);
    }

    #[test]
    fn a_flac_file_is_small_and_whole() {
        #[expect(clippy::cast_possible_truncation, reason = "it is small")]
        let wave = |at: i32| ((f64::from(at) / 30.0).sin() * 9000.0) as i16;
        let recording = Recording {
            frames: (0..10_000).map(|at| [wave(at), wave(at + 7)]).collect(),
            rate: 48_000,
        };
        let file = recording.flac().unwrap();
        assert!(file.starts_with(b"fLaC"));
        // The rate has 20 bits, and the number of frames 36.
        let rate = u32::from_be_bytes([0, file[18], file[19], file[20]]) >> 4;
        assert_eq!(rate, 48_000);
        assert_eq!(file[22..26], 10_000_u32.to_be_bytes());
        assert!(file.len() < 20_000, "{}", file.len());
    }
}

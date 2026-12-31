//! Sound output, the synthesizer, the mixer and the plug-in host connection.
//!
//! [`Playback`] plays a performance on the computer's sound card. [`Renderer`]
//! makes the same sound without one, for tests and audio files.

mod bank;
mod clock;
mod limiter;
mod output;
mod playback;
mod player;
mod region;
mod renderer;
mod reverb;
mod synth;
mod voice;

pub use bank::{BankError, SoundBank};
pub use playback::{Playback, PlaybackError, State};
pub use renderer::Renderer;

//! Sound output, the synthesizer, the mixer and the plug-in host connection.
//!
//! [`Playback`] plays a performance on the computer's sound card. [`Renderer`]
//! makes the same sound without one, and a [`Recording`] puts it into a file. [`Instrument`]
//! sounds what someone plays by hand.

mod bank;
mod clock;
mod instrument;
mod limiter;
mod output;
mod playback;
mod player;
mod recording;
mod region;
mod renderer;
mod reverb;
mod synth;
mod unpacker;
mod voice;

pub use bank::{BankError, SoundBank};
pub use instrument::{Hands, Instrument};
pub use playback::{Playback, PlaybackError, State};
pub use recording::{Recording, RecordingError};
pub use renderer::Renderer;

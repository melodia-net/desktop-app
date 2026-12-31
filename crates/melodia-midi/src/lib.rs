//! MIDI devices, recording, quantising and MIDI files.
//!
//! Device input runs on its own thread, never on the interface's.

mod chords;
#[cfg(not(target_arch = "wasm32"))]
mod devices;
mod keyboards;
mod message;

pub use chords::Chords;
pub use keyboards::{KeyEvent, Keyboards, Keys, Played};

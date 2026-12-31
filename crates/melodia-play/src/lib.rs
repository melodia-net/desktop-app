//! Turns a score into a performance: tempo, dynamics, swing, repeats and human
//! feel.
//!
//! The result is a list of timed events. Making sound is the job of
//! `melodia-audio`.

mod chords;
mod dynamics;
mod index;
mod metronome;
mod mix;
mod perform;
mod performance;
mod route;
mod swing;
mod tempo;
mod timeline;

pub use chords::{PlayedChord, name_chord};
pub use metronome::{CLICK, CLICK_KEYS, count_in};
pub use mix::{Level, levels};
pub use perform::{Rendition, perform, perform_with, sound_of, try_notes};
pub use performance::{Event, Note, Part, Performance, Sound, TimedEvent, Volume};
pub use swing::Swing;
pub use timeline::{Place, Timeline};

//! Turns a score into a performance: tempo, dynamics, swing, repeats and human
//! feel.
//!
//! The result is a list of timed events. Making sound is the job of
//! `melodia-audio`.

mod dynamics;
mod index;
mod perform;
mod performance;
mod route;
mod tempo;
mod timeline;

pub use perform::{Rendition, perform, sound_of, try_notes};
pub use performance::{Event, Note, Part, Performance, Sound, TimedEvent, Volume};
pub use timeline::{Place, Timeline};

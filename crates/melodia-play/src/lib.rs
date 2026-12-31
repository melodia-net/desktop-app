//! Turns a score into a performance: tempo, dynamics, swing, repeats and human
//! feel.
//!
//! The result is a list of timed events. Making sound is the job of
//! `melodia-audio`.

mod performance;

pub use performance::{Event, Note, Part, Performance, Sound, TimedEvent, Volume};

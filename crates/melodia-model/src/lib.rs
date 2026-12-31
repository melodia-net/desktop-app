//! The score and everything it contains.
//!
//! This crate is pure data. It knows nothing about windows, disks, sound cards
//! or how a score is drawn.

mod document;
mod length;

pub use document::{Document, PageSetup, Staff};
pub use length::Length;

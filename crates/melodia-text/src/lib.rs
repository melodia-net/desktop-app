//! Fonts, text shaping and lyric hyphenation.
//!
//! Music fonts follow [SMuFL](https://w3c.github.io/smufl/latest/). This crate
//! knows nothing about scores.
//!
//! Everything is measured in font units, as whole numbers, so that text and
//! symbols take the same space on every platform.

mod font;
pub mod smufl;

pub use font::{Anchor, Bounds, Font, FontId, Glyph, GlyphId, Shaped};

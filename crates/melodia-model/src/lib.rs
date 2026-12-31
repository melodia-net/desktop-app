//! The score and everything it contains.
//!
//! This crate is pure data. It knows nothing about windows, disks, sound cards
//! or how a score is drawn.
//!
//! A [`Document`] is one file. It holds one [`Piece`] or more, the [`Styles`]
//! they are printed in, and the [`Layout`]s: the full score and its linked
//! parts. A piece is a list of [`Measure`]s. Each holds the music of every
//! staff in four [`Layer`]s, which are made of [`Entry`]s: notes, chords and
//! rests.
//!
//! Five choices run through all of it:
//!
//! - **Things have identities.** An [`EntryId`] stays with its entry while
//!   others come and go, so slurs, selections and undo can hold on to it.
//! - **Time is exact.** A [`Fraction`] of a whole note says how long and when.
//! - **Pitches are stored as they sound.** Transposing instruments, clefs with
//!   an 8 and octave lines only change how they are written.
//! - **Positions are automatic.** What someone moved by hand is kept apart, in
//!   the [`Adjustments`] of each layout, as a distance from the automatic
//!   position. A linked part can therefore differ from the score.
//! - **It can be saved as it is.** `.melodia` files hold these types under
//!   these names. A change to one of them is a new version of the format. See
//!   `melodia-formats`.
//!
//! ```
//! use melodia_model::{
//!     Alteration, Clef, Document, Entry, Note, NoteValue, Pitch, Step,
//! };
//!
//! let mut document = Document::with_instrument("Piano", &[Clef::TREBLE, Clef::BASS], 4);
//! let (ids, piece) = (&mut document.ids, &mut document.pieces[0]);
//! let right_hand = piece.staves[0].id;
//! let middle_c = Note::new(ids.next(), Pitch::new(Step::C, Alteration::NATURAL, 4));
//! let entry = Entry::chord(ids.next(), NoteValue::Whole, vec![middle_c]);
//! piece.measures[0].staff_mut(right_hand).layers[0].first.push(entry);
//! ```

mod document;
mod duration;
mod entry;
mod fraction;
mod id;
mod layout;
mod length;
mod mark;
mod measure;
mod new_score;
mod piece;
mod pitch;
pub mod rests;
mod staff;
mod style;
mod text;

pub use document::*;
pub use duration::*;
pub use entry::*;
pub use fraction::*;
pub use id::*;
pub use layout::*;
pub use length::*;
pub use mark::*;
pub use measure::*;
pub use new_score::*;
pub use piece::*;
pub use pitch::*;
pub use staff::*;
pub use style::*;
pub use text::*;

/// Whether a value can be left out of a file.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

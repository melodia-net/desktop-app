//! Every change to a score: commands, undo and redo, selection, clipboard,
//! filters and transposition.
//!
//! Menus, tools, MIDI input, scripts and tests all change a score through the
//! [`Command`]s of this crate, never directly. An [`Editor`] holds the score,
//! runs the commands and can undo every one of them.
//!
//! A command either does all of its work or refuses and changes nothing. It
//! says which measures look different afterwards, so that only those need to be
//! laid out again.
//!
//! ```
//! use melodia_edit::{Command, Editor, NewEntry, Place};
//! use melodia_model::{Alteration, Clef, Document, Fraction, NoteValue, Pitch, Step};
//!
//! let document = Document::with_instrument("Flute", &[Clef::TREBLE], 4);
//! let piece = &document.pieces[0];
//! let start = Place::new(piece.staves[0].id, piece.measures[0].id, Fraction::ZERO);
//! let mut editor = Editor::new(document);
//!
//! let g = Pitch::new(Step::G, Alteration::NATURAL, 4);
//! let entry = NewEntry::notes(NoteValue::Quarter, &[g]);
//! editor.run(&Command::Enter { place: start, entry }).unwrap();
//! assert_eq!(editor.document().pieces[0].entries().count(), 1);
//! editor.undo();
//! assert_eq!(editor.document().pieces[0].entries().count(), 0);
//! ```

mod change;
mod clip;
mod command;
mod editor;
mod enter;
mod find;
mod instruments;
mod lines;
mod marks;
mod measures;
mod modify;
mod moves;
mod nodes;
mod pages;
mod place;
mod region;
mod rests;
mod signatures;
mod simple;
mod speedy;
#[cfg(test)]
mod tests;
mod typing;
mod verse;
mod words;

pub use clip::Clip;
pub use command::{Command, Done, EntryEdit, NewEntry, NoteEdit, Refusal};
pub use editor::{Changed, Editor, State};
pub use find::{entry_of, look_up};
pub use instruments::{InstrumentEdit, StaffEdit};
pub use lines::{NewLine, end_of, entry_at, joins_notes, next_note};
pub use marks::{Mark, MarkEdit, NewExpression, marks};
pub use moves::moved;
pub use pages::{LayoutEdit, NewPart, PartEdit, SystemEdit, missing_parts, parts};
pub use place::{Place, pitch_at, spell_at};
pub use region::{Corner, Extend, Region, Selection, Stretch};
pub use signatures::{Extent, KeyNotes};
pub use simple::{Caret, Extras, Reaction, SimpleEntry, Stroke, line_of};
pub use speedy::{Frame, SpeedyEntry, SpeedyStroke};
pub use typing::{ChordTyping, Go, LyricTyping};
pub use verse::{LyricVoice, verse_text, waiting_words};
pub use words::{ChordName, ChordSpot, LyricEdit, WordEdit};

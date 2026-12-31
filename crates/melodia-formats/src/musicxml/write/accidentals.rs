//! Works out which accidentals are printed. In MusicXML every one is written.

use std::collections::HashMap;

use melodia_model::{AccidentalDisplay, KeySignature, Note, NoteId, Pitch};

/// The accidentals of one measure of an instrument.
#[derive(Default)]
pub(super) struct Accidentals {
    /// What each line or space of each staff has had, in quarter tones.
    current: HashMap<(usize, i32), i8>,
    printed: HashMap<NoteId, &'static str>,
}

impl Accidentals {
    /// Takes the next note, in order of time, on the staff that it is drawn on.
    pub(super) fn add(
        &mut self,
        note: &Note,
        written: Pitch,
        staff: usize,
        key: KeySignature,
        is_tied: bool,
    ) {
        let alteration = written.alteration.in_quarter_tones();
        let place = (staff, written.diatonic());
        let known = self.current.get(&place).copied();
        let known = known.unwrap_or_else(|| key.alteration(written.step).in_quarter_tones());
        let printed = match note.accidental {
            AccidentalDisplay::Auto => known != alteration && !is_tied,
            AccidentalDisplay::Shown | AccidentalDisplay::Parenthesised => true,
            AccidentalDisplay::Hidden => false,
        };
        if printed {
            self.current.insert(place, alteration);
            if let Some(name) = name(alteration) {
                self.printed.insert(note.id, name);
            }
        }
    }

    pub(super) fn printed(&self, note: NoteId) -> Option<&'static str> {
        self.printed.get(&note).copied()
    }
}

const fn name(quarter_tones: i8) -> Option<&'static str> {
    Some(match quarter_tones {
        -6 => "triple-flat",
        -4 => "flat-flat",
        -3 => "three-quarters-flat",
        -2 => "flat",
        -1 => "quarter-flat",
        0 => "natural",
        1 => "quarter-sharp",
        2 => "sharp",
        3 => "three-quarters-sharp",
        4 => "double-sharp",
        6 => "triple-sharp",
        _ => return None,
    })
}

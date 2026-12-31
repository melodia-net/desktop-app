//! Speedy Entry in the window: what its keys mean, on American and French
//! keyboards alike, and what clicks do.
//!
//! As in Simple Entry, digits go by the place of the key, letters and signs by
//! what is printed on it.

use egui::{Context, Event, Key, Modifiers};
use melodia_edit::{SpeedyStroke, Stroke};
use melodia_model::{Alteration, Step};

use crate::{
    App,
    canvas::{Gesture, Pointer, Touch},
    feature::{Feature, Hands},
    ink,
    keys::{KEYPAD, KEYPAD_CHARACTERS, LENGTHS, digit},
    shortcuts::Shortcuts,
    tool::Tool,
};

/// With Caps Lock, three rows of letters are the notes from C to B.
const ROWS: [[Key; 7]; 3] = [
    [Key::Z, Key::X, Key::C, Key::V, Key::B, Key::N, Key::M],
    [Key::A, Key::S, Key::D, Key::F, Key::G, Key::H, Key::J],
    [Key::Q, Key::W, Key::E, Key::R, Key::T, Key::Y, Key::U],
];

/// What someone pressed while writing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Stroke(SpeedyStroke),
    /// Goes back to the Selection tool.
    Escape,
}

/// The letters as a keyboard of notes.
#[derive(Debug, Default)]
pub(crate) struct Letters {
    /// Whether Caps Lock was on at the last letter. egui does not tell.
    caps_lock: bool,
    /// How many octaves up the rows are. At 0, middle C is in the middle one.
    octaves: i32,
}

impl Letters {
    /// The note of a key, or nothing for one that is no note. Some keys choose
    /// the row with middle C.
    fn stroke(&mut self, place: Key) -> Option<SpeedyStroke> {
        self.octaves = match place {
            Key::I => -1,
            Key::K => 0,
            Key::Comma => 1,
            _ => self.octaves,
        };
        for (row, octave) in ROWS.iter().zip(-1..) {
            if let Some(index) = row.iter().position(|key| *key == place) {
                let step = Step::ALL[index];
                return Some(SpeedyStroke::Pitch(step, octave + self.octaves));
            }
        }
        None
    }
}

/// Takes the keys that write music.
pub(crate) fn pressed(ctx: &Context, letters: &mut Letters, shortcuts: &Shortcuts) -> Vec<Press> {
    ctx.input_mut(|input| {
        let events = std::mem::take(&mut input.events);
        let mut all = Vec::new();
        for (index, event) in events.iter().enumerate() {
            let Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
            } = event
            else {
                input.events.push(event.clone());
                continue;
            };
            let place = physical_key.unwrap_or(*key);
            let is_plain = !modifiers.command && !modifiers.alt && !modifiers.shift;
            if let Some(typed) = typed(&events[index + 1..])
                && is_plain
            {
                letters.caps_lock = typed.is_uppercase();
            }
            if letters.caps_lock && is_plain {
                let is_letter = typed(&events[index + 1..]).is_some();
                if is_letter || place == Key::Comma {
                    all.extend(letters.stroke(place).map(Press::Stroke));
                    continue;
                }
            }
            match shortcuts.meaning(*key, *physical_key, *modifiers) {
                // Only walking and moving go on while a key is held.
                Some(press) if !repeat || goes_on(press) => all.push(press),
                Some(_) => {}
                None => input.events.push(event.clone()),
            }
        }
        all
    })
}

/// The letter that a key typed, which comes right after it.
fn typed(following: &[Event]) -> Option<char> {
    for event in following {
        match event {
            Event::Text(text) => {
                return text.chars().next().filter(|letter| letter.is_alphabetic());
            }
            Event::Key { pressed: true, .. } => return None,
            _ => {}
        }
    }
    None
}

fn goes_on(press: Press) -> bool {
    matches!(
        press,
        Press::Stroke(
            SpeedyStroke::Move(_)
                | SpeedyStroke::Previous
                | SpeedyStroke::Next
                | SpeedyStroke::PreviousMeasure
                | SpeedyStroke::NextMeasure
                | SpeedyStroke::Delete
                | SpeedyStroke::Change(Stroke::Semitones(_))
        )
    )
}

pub(crate) fn meaning(key: Key, physical: Option<Key>, modifiers: Modifiers) -> Option<Press> {
    let (ctrl, alt, shift) = (modifiers.command, modifiers.alt, modifiers.shift);
    let place = physical.unwrap_or(key);
    // With AltGr on a French keyboard, these are on digits.
    let stroke = match key {
        Key::OpenBracket if !ctrl || alt => SpeedyStroke::PreviousMeasure,
        Key::CloseBracket if !ctrl || alt => SpeedyStroke::NextMeasure,
        _ => {
            if let Some(index) = KEYPAD.iter().position(|own| *own == key) {
                return on_keypad(index, ctrl, alt, shift).map(Press::Stroke);
            }
            if let Some(digit) = digit(key, physical) {
                return on_digit(digit, ctrl, alt, shift).map(Press::Stroke);
            }
            if alt {
                return None;
            }
            match (key, ctrl, shift) {
                (Key::Escape, false, false) => return Some(Press::Escape),
                (Key::Enter, false, false) => SpeedyStroke::AddNote,
                (Key::Backspace, false, false) => SpeedyStroke::RemoveNote,
                (Key::Delete, false, false) => SpeedyStroke::Delete,
                (Key::Insert, false, false) => SpeedyStroke::Insert,
                (Key::ArrowUp, false, false) => SpeedyStroke::Move(1),
                (Key::ArrowDown, false, false) => SpeedyStroke::Move(-1),
                (Key::ArrowUp, false, true) => SpeedyStroke::Above,
                (Key::ArrowDown, false, true) => SpeedyStroke::Below,
                (Key::ArrowLeft, false, false) => SpeedyStroke::Previous,
                (Key::ArrowRight, false, false) => SpeedyStroke::Next,
                (Key::ArrowLeft, true, false) => SpeedyStroke::First,
                (Key::ArrowRight, true, false) => SpeedyStroke::Last,
                (Key::ArrowLeft, false, true) => SpeedyStroke::PreviousMeasure,
                (Key::ArrowRight, false, true) => SpeedyStroke::NextMeasure,
                (Key::L, true, false) => SpeedyStroke::Change(Stroke::AutoStem),
                (_, false, _) => return sign(key, place, shift).map(Press::Stroke),
                _ => return None,
            }
        }
    };
    Some(Press::Stroke(stroke))
}

/// Letters and signs, without Ctrl and Alt.
fn sign(key: Key, place: Key, shift: bool) -> Option<SpeedyStroke> {
    // On a French keyboard, `'` is a digit, so its American place counts too.
    if key == Key::Quote || place == Key::Quote {
        return Some(if shift {
            SpeedyStroke::Layer
        } else {
            SpeedyStroke::Voice
        });
    }
    if key == Key::Backtick || place == Key::Backtick {
        return Some(SpeedyStroke::SlashedGrace);
    }
    Some(SpeedyStroke::Change(match (key, shift) {
        // Where a sign needs Shift, it says nothing more.
        (Key::Period, _) => Stroke::Dot,
        (Key::Slash, _) | (Key::B, false) => Stroke::Beam,
        (Key::B, true) => Stroke::AutoBeam,
        (Key::Equals | Key::T, false) => Stroke::Tie,
        (Key::T, true) => Stroke::TieBack,
        (Key::Equals | Key::Plus, _) => Stroke::Semitones(1),
        (Key::Minus, _) => Stroke::Semitones(-1),
        (Key::Semicolon | Key::G, false) => Stroke::Grace,
        (Key::S, false) => Stroke::Accidental(Alteration::SHARP),
        (Key::F, false) => Stroke::Accidental(Alteration::FLAT),
        (Key::N, false) => Stroke::Accidental(Alteration::NATURAL),
        (Key::X, false) => Stroke::Accidental(Alteration::DOUBLE_SHARP),
        (Key::V, false) => Stroke::Accidental(Alteration::DOUBLE_FLAT),
        (Key::P, false) => Stroke::Parentheses,
        (Key::L, false) => Stroke::FlipStem,
        (Key::R, false) => Stroke::ToggleRest,
        (Key::O | Key::H, false) => Stroke::Hide,
        _ => return None,
    }))
}

/// The keys above the letters.
fn on_digit(digit: usize, ctrl: bool, alt: bool, shift: bool) -> Option<SpeedyStroke> {
    let length = LENGTHS.get(digit).copied();
    Some(match (ctrl, alt, shift) {
        (false, false, false) => match digit {
            0 => SpeedyStroke::Leave,
            9 => SpeedyStroke::Change(Stroke::Respell),
            _ => SpeedyStroke::Length(length?),
        },
        (true, false, false) => match digit {
            0 => SpeedyStroke::Length(length?),
            2..=8 => SpeedyStroke::Tuplet(u16::try_from(digit).ok()?),
            _ => return None,
        },
        (false, true, true) => SpeedyStroke::Rest(length?),
        _ => return None,
    })
}

fn on_keypad(index: usize, ctrl: bool, alt: bool, shift: bool) -> Option<SpeedyStroke> {
    if ctrl || alt || shift {
        return None;
    }
    Some(match KEYPAD_CHARACTERS.as_bytes()[index] {
        b'0'..=b'9' => return on_digit(index, false, false, false),
        b'+' => SpeedyStroke::Change(Stroke::Semitones(1)),
        b'-' => SpeedyStroke::Change(Stroke::Semitones(-1)),
        b'*' => SpeedyStroke::Change(Stroke::Courtesy),
        b'/' => SpeedyStroke::Change(Stroke::Beam),
        b'.' => SpeedyStroke::Change(Stroke::Dot),
        _ => return None,
    })
}

pub(crate) const FEATURE: Feature = Feature {
    hands: Some(Hands {
        tools: &[Tool::SpeedyEntry],
        knows_keypad: true,
        pointer: |_| Pointer::Write,
        press: App::press_speedy,
        touch: App::click_speedy,
        draw: |app, pages, _| {
            let frame = app.speedy.frame();
            let ink = frame.map(|frame| ink::of_speedy_entry(app.editor.document(), pages, &frame));
            ink.unwrap_or_default()
        },
    }),
    forget: |app| app.speedy.forget(),
    ..Feature::NONE
};

impl App {
    /// Whether keys and clicks belong to Speedy Entry.
    pub(crate) fn is_speedy(&self) -> bool {
        self.tool == Tool::SpeedyEntry && self.proof.is_none()
    }

    /// Takes the keys of this frame.
    fn press_speedy(&mut self, ctx: &Context) {
        for press in pressed(ctx, &mut self.letters, &self.preferences.shortcuts) {
            self.stay();
            match press {
                Press::Escape => self.pick_tool(Tool::Selection),
                Press::Stroke(stroke) => {
                    if matches!(stroke, SpeedyStroke::Move(_) | SpeedyStroke::Pitch(..)) {
                        // The crossbar chooses the notes now.
                        self.speedy.uses_midi = false;
                    }
                    let mut result = self.speedy.press(&mut self.editor, stroke);
                    if let (SpeedyStroke::Length(_), Ok(reaction)) = (stroke, &mut result)
                        && !self.speedy.held.is_empty()
                    {
                        // The keyboard was heard already.
                        reaction.heard = None;
                    }
                    self.react(result);
                }
            }
        }
    }

    /// A click moves the frame, the bar and the crossbar. The second one of a
    /// double-click adds a note there. One beside the staves closes the frame.
    fn click_speedy(&mut self, touch: Touch) {
        if !matches!(touch.gesture, Gesture::Click | Gesture::DoubleClick) {
            return;
        }
        let (document, pages) = (self.editor.document(), self.shown());
        let place = touch.spot.and_then(|spot| {
            let target = ink::target(document, pages, spot)?;
            let layer = self.speedy.frame().map_or(0, |frame| frame.layer);
            let entry = ink::entry_above_or_below(document, pages, spot, layer);
            Some((target, entry))
        });
        let result = match place {
            Some((target, entry)) if touch.gesture == Gesture::Click => self.speedy.click(
                &mut self.editor,
                target.staff,
                target.measure,
                entry,
                target.line,
            ),
            Some((_, Some(_))) => self.speedy.press(&mut self.editor, SpeedyStroke::AddNote),
            None if self.speedy.frame().is_some() => {
                self.speedy.press(&mut self.editor, SpeedyStroke::Leave)
            }
            _ => return,
        };
        self.react(result);
    }
}

#[cfg(test)]
mod tests {
    use melodia_model::NoteValue;

    use super::*;

    const NONE: Modifiers = Modifiers::NONE;
    const SHIFT: Modifiers = Modifiers::SHIFT;

    #[test]
    fn american_and_french_keyboards_have_finales_keys() {
        let quarter = SpeedyStroke::Length(NoteValue::Quarter);
        let change = SpeedyStroke::Change;
        let alt_gr = Modifiers::CTRL.plus(Modifiers::ALT);
        let alt_gr = alt_gr.plus(Modifiers::COMMAND);
        let all = [
            (Key::Num5, Key::Num5, NONE, quarter),
            // `(` and `-` on a French keyboard.
            (Key::Num5, Key::Num5, NONE, quarter),
            (
                Key::Minus,
                Key::Num6,
                NONE,
                SpeedyStroke::Length(NoteValue::Half),
            ),
            (Key::Quote, Key::Quote, NONE, SpeedyStroke::Voice),
            (
                Key::OpenBracket,
                Key::Num5,
                alt_gr,
                SpeedyStroke::PreviousMeasure,
            ),
            (
                Key::CloseBracket,
                Key::CloseBracket,
                NONE,
                SpeedyStroke::NextMeasure,
            ),
            (Key::Period, Key::Comma, SHIFT, change(Stroke::Dot)),
            (Key::Equals, Key::Equals, NONE, change(Stroke::Tie)),
            (Key::Plus, Key::Equals, SHIFT, change(Stroke::Semitones(1))),
            (
                Key::Num3,
                Key::Num3,
                Modifiers::COMMAND,
                SpeedyStroke::Tuplet(3),
            ),
            (
                Key::Num5,
                Key::Num5,
                Modifiers::ALT.plus(SHIFT),
                SpeedyStroke::Rest(NoteValue::Quarter),
            ),
        ];
        for (key, place, modifiers, wanted) in all {
            let press = meaning(key, Some(place), modifiers);
            assert_eq!(press, Some(Press::Stroke(wanted)), "{key:?}");
        }
        // Shortcuts of the program go on working.
        assert_eq!(meaning(Key::S, Some(Key::S), Modifiers::COMMAND), None);
    }

    #[test]
    fn letters_are_notes_with_caps_lock() {
        let mut letters = Letters::default();
        let note = |step, octaves| Some(SpeedyStroke::Pitch(step, octaves));
        assert_eq!(letters.stroke(Key::A), note(Step::C, 0));
        assert_eq!(letters.stroke(Key::U), note(Step::B, 1));
        // Now middle C is on the upper row.
        assert_eq!(letters.stroke(Key::I), None);
        assert_eq!(letters.stroke(Key::Q), note(Step::C, 0));
        assert_eq!(letters.stroke(Key::Z), note(Step::C, -2));
    }
}

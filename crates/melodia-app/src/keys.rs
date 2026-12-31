//! What the keys of Simple Entry mean, on American and French keyboards alike.
//!
//! Finale goes by the place of a digit key, not by what it types: the keys above
//! the letters add intervals on a French keyboard too, where they type `&` or
//! `é`. Letters and signs go by what is printed on the key.

use egui::{Context, Event, Key, Modifiers};
use melodia_edit::Stroke;
use melodia_model::{Alteration, NoteValue, Step};

use crate::shortcuts::Shortcuts;
use crate::tool::Tool;

/// The characters of the numeric keypad. egui cannot tell its keys from the
/// ones above the letters, so the desktop program sends them as [`KEYPAD`]
/// instead, in this order. The character still arrives as text.
pub const KEYPAD_CHARACTERS: &str = "0123456789+-*/.";

/// Keys that no keyboard has, for those on the numeric keypad.
pub const KEYPAD: [Key; 15] = [
    Key::F21,
    Key::F22,
    Key::F23,
    Key::F24,
    Key::F25,
    Key::F26,
    Key::F27,
    Key::F28,
    Key::F29,
    Key::F30,
    Key::F31,
    Key::F32,
    Key::F33,
    Key::F34,
    Key::F35,
];

/// The place of the asterisk among them.
const STAR: usize = 12;

/// The digits, and the lengths that Finale has on them.
pub(crate) const DIGITS: [Key; 10] = [
    Key::Num0,
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];
pub(crate) const LENGTHS: [NoteValue; 9] = [
    NoteValue::N128th,
    NoteValue::N64th,
    NoteValue::N32nd,
    NoteValue::N16th,
    NoteValue::Eighth,
    NoteValue::Quarter,
    NoteValue::Half,
    NoteValue::Whole,
    NoteValue::Breve,
];

/// What someone pressed while writing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Stroke(Stroke),
    /// Writes in another layer, counted from 0.
    Layer(usize),
    /// The next key is one of a tool, and writes what it has there.
    Wait(Tool),
    /// Lets go of what is selected, or of the tool.
    Escape,
}

/// Takes the keys that write music, if someone `writes`. After that, the keypad
/// types ordinary digits again.
pub(crate) fn pressed(ctx: &Context, writes: bool, shortcuts: &Shortcuts) -> Vec<Press> {
    ctx.input_mut(|input| {
        let mut all = Vec::new();
        input.events.retain_mut(|event| {
            let Event::Key {
                key,
                physical_key,
                pressed,
                repeat,
                modifiers,
            } = event
            else {
                return true;
            };
            if writes
                && *pressed
                && let Some(press) = shortcuts.meaning(*key, *physical_key, *modifiers)
            {
                // Only walking and moving go on while a key is held.
                if !*repeat || goes_on(press) {
                    all.push(press);
                }
                return false;
            }
            if let Some(index) = KEYPAD.iter().position(|own| own == key) {
                *key = match KEYPAD_CHARACTERS.as_bytes()[index] {
                    b'+' => Key::Plus,
                    b'-' => Key::Minus,
                    b'/' => Key::Slash,
                    b'.' => Key::Period,
                    b'*' => return false,
                    _ => DIGITS[index],
                };
            }
            true
        });
        all
    })
}

/// The digit of a key above the letters, by its place. The keypad does not
/// count.
pub(crate) fn digit(key: Key, physical: Option<Key>) -> Option<usize> {
    let place = physical.unwrap_or(key);
    // Without Num Lock, the keypad has arrows where its digits were.
    let digit = DIGITS.iter().position(|own| *own == place);
    digit.filter(|_| !moves(key) && !KEYPAD.contains(&key))
}

fn goes_on(press: Press) -> bool {
    matches!(
        press,
        Press::Stroke(
            Stroke::Move(_)
                | Stroke::MoveNote(_)
                | Stroke::Previous
                | Stroke::Next
                | Stroke::PreviousMeasure
                | Stroke::NextMeasure
                | Stroke::Above
                | Stroke::Below
                | Stroke::Semitones(_)
                | Stroke::Delete
        )
    )
}

pub(crate) fn meaning(key: Key, physical: Option<Key>, modifiers: Modifiers) -> Option<Press> {
    let (ctrl, alt, shift) = (modifiers.command, modifiers.alt, modifiers.shift);
    if let Some(index) = KEYPAD.iter().position(|own| *own == key) {
        if index == STAR && !(ctrl || alt || shift) {
            return Some(Press::Wait(Tool::Articulation));
        }
        return on_keypad(index, ctrl, alt, shift).map(Press::Stroke);
    }
    // On a French keyboard, AltGr+8 types this one.
    if key == Key::Backslash {
        return Some(Press::Stroke(Stroke::Respell));
    }
    let place = physical.unwrap_or(key);
    if let Some(digit) = digit(key, physical) {
        return on_digit(digit, ctrl, alt, shift);
    }
    let waits = match (key, alt) {
        (Key::A, true) => Some(Tool::Articulation),
        (Key::X, _) => Some(Tool::Expression),
        (Key::C, true) => Some(Tool::Clef),
        (Key::K, true) => Some(Tool::KeySignature),
        (Key::T, true) => Some(Tool::TimeSignature),
        _ => None,
    };
    if let Some(tool) = waits.filter(|_| !ctrl && !shift) {
        return Some(Press::Wait(tool));
    }
    let stroke = match (key, ctrl, alt) {
        (Key::Escape, false, false) => return Some(Press::Escape),
        (Key::Enter, false, false) if !shift => Stroke::Enter,
        (Key::Enter, true, false) => Stroke::AddCaret,
        (Key::Enter, false, _) => Stroke::Rest,
        (Key::Tab, false, false) if !shift => Stroke::Rest,
        (Key::Delete, false, false) => Stroke::Delete,
        (Key::Backspace, false, false) => Stroke::Leave,
        (Key::ArrowLeft, false, false) => Stroke::Previous,
        (Key::ArrowRight, false, false) => Stroke::Next,
        (Key::ArrowLeft, true, false) => Stroke::PreviousMeasure,
        (Key::ArrowRight, true, false) => Stroke::NextMeasure,
        (Key::ArrowUp, true, false) => Stroke::Above,
        (Key::ArrowDown, true, false) => Stroke::Below,
        (Key::ArrowUp | Key::ArrowDown, false, _) => {
            let steps = if shift { 7 } else { 1 };
            let steps = if key == Key::ArrowUp { steps } else { -steps };
            if alt {
                Stroke::MoveNote(steps)
            } else {
                Stroke::Move(steps)
            }
        }
        // `+` is Shift with `=` on American and French keyboards.
        (Key::Equals | Key::Plus, false, false) => Stroke::Accidental(if shift {
            Alteration::DOUBLE_SHARP
        } else {
            Alteration::SHARP
        }),
        (Key::Minus, true, false) if shift => Stroke::Courtesy,
        (Key::Minus, false, false) => Stroke::Accidental(if shift {
            Alteration::DOUBLE_FLAT
        } else {
            Alteration::FLAT
        }),
        // Where these need Shift, it says nothing more.
        (Key::Period, false, false) => Stroke::Dot,
        (Key::Slash, false, false) if !shift || place != Key::Slash => Stroke::Beam,
        (Key::Slash | Key::Questionmark, false, false) => Stroke::AutoBeam,
        (Key::E, false, true) => Stroke::Respell,
        (Key::G, false, true) => Stroke::Grace,
        (_, false, false) => letter(key, shift)?,
        _ => return None,
    };
    Some(Press::Stroke(stroke))
}

fn moves(key: Key) -> bool {
    matches!(
        key,
        Key::ArrowLeft
            | Key::ArrowRight
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
            | Key::Insert
    )
}

fn letter(key: Key, shift: bool) -> Option<Stroke> {
    let step = match key {
        Key::A => Step::A,
        Key::B => Step::B,
        Key::C => Step::C,
        Key::D => Step::D,
        Key::E => Step::E,
        Key::F => Step::F,
        Key::G => Step::G,
        _ => {
            return Some(match (key, shift) {
                (Key::T, false) => Stroke::Tie,
                (Key::T, true) => Stroke::TieBack,
                (Key::L, false) => Stroke::FlipStem,
                (Key::L, true) => Stroke::AutoStem,
                (Key::N, false) => Stroke::Accidental(Alteration::NATURAL),
                (Key::R, false) => Stroke::ToggleRest,
                (Key::H, false) => Stroke::Hide,
                _ => return None,
            });
        }
    };
    Some(if shift {
        Stroke::AddLetter(step)
    } else {
        Stroke::Letter(step)
    })
}

/// The keys above the letters.
fn on_digit(digit: usize, ctrl: bool, alt: bool, shift: bool) -> Option<Press> {
    let length = LENGTHS.get(digit).copied();
    let steps = i32::try_from(digit).ok()? - 1;
    Some(Press::Stroke(match (ctrl, alt, shift) {
        (false, false, false) => match digit {
            0 => Stroke::Rest,
            9 => Stroke::Tuplet,
            _ => Stroke::Interval(steps),
        },
        (false, false, true) if digit >= 2 => Stroke::Interval(-steps),
        (true, false, true) if digit == 9 => Stroke::Interval(steps),
        (false, true, false) => Stroke::ChangeLength(length?),
        (true, true, true) => Stroke::Length(length?),
        (false, true, true) if (1..=4).contains(&digit) => return Some(Press::Layer(digit - 1)),
        _ => return None,
    }))
}

fn on_keypad(index: usize, ctrl: bool, alt: bool, shift: bool) -> Option<Stroke> {
    if alt || shift {
        return None;
    }
    let length = LENGTHS.get(index).copied();
    Some(match (KEYPAD_CHARACTERS.as_bytes()[index], ctrl) {
        (b'0', false) => Stroke::Rest,
        (b'1'..=b'8', false) => Stroke::Length(length?),
        (b'1'..=b'8', true) => Stroke::RestOf(length?),
        (b'+', false) => Stroke::Semitones(1),
        (b'-', false) => Stroke::Semitones(-1),
        (b'/', false) => Stroke::Tie,
        (b'.', false) => Stroke::Dot,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers::NONE;
    const SHIFT: Modifiers = Modifiers::SHIFT;
    const ALT: Modifiers = Modifiers::ALT;

    fn stroke(key: Key, place: Key, modifiers: Modifiers) -> Option<Stroke> {
        match meaning(key, Some(place), modifiers)? {
            Press::Stroke(stroke) => Some(stroke),
            _ => None,
        }
    }

    #[test]
    fn an_american_keyboard_has_finales_keys() {
        let all = [
            (Key::A, NONE, Stroke::Letter(Step::A)),
            (Key::A, SHIFT, Stroke::AddLetter(Step::A)),
            (Key::Num3, NONE, Stroke::Interval(2)),
            (Key::Num3, SHIFT, Stroke::Interval(-2)),
            (Key::Num5, ALT, Stroke::ChangeLength(NoteValue::Quarter)),
            (Key::Equals, NONE, Stroke::Accidental(Alteration::SHARP)),
            (Key::Minus, NONE, Stroke::Accidental(Alteration::FLAT)),
            (Key::Slash, NONE, Stroke::Beam),
            (Key::Slash, SHIFT, Stroke::AutoBeam),
            (Key::Period, NONE, Stroke::Dot),
        ];
        for (key, modifiers, wanted) in all {
            assert_eq!(stroke(key, key, modifiers), Some(wanted), "{key:?}");
        }
        let layer = meaning(Key::Num2, None, ALT.plus(SHIFT));
        assert_eq!(layer, Some(Press::Layer(1)));
    }

    #[test]
    fn a_french_keyboard_has_them_too() {
        let double_sharp = Stroke::Accidental(Alteration::DOUBLE_SHARP);
        let all = [
            // A is where the American Q is.
            (Key::A, Key::Q, NONE, Stroke::Letter(Step::A)),
            // The keys with `'` and `-` are digits.
            (Key::Quote, Key::Num4, NONE, Stroke::Interval(3)),
            (Key::Minus, Key::Num6, NONE, Stroke::Interval(5)),
            (Key::Num6, Key::Num6, SHIFT, Stroke::Interval(-5)),
            // These need Shift there.
            (Key::Period, Key::Comma, SHIFT, Stroke::Dot),
            (Key::Slash, Key::Period, SHIFT, Stroke::Beam),
            (Key::Questionmark, Key::M, SHIFT, Stroke::AutoBeam),
            (Key::Plus, Key::Equals, SHIFT, double_sharp),
            (
                Key::Backslash,
                Key::Num8,
                Modifiers::CTRL.plus(ALT),
                Stroke::Respell,
            ),
        ];
        for (key, place, modifiers, wanted) in all {
            assert_eq!(stroke(key, place, modifiers), Some(wanted), "{key:?}");
        }
    }

    #[test]
    fn the_keypad_chooses_lengths() {
        let keypad = |character: char| {
            let index = KEYPAD_CHARACTERS.find(character).unwrap();
            KEYPAD[index]
        };
        let length = Stroke::Length(NoteValue::Quarter);
        let rest = Stroke::RestOf(NoteValue::Quarter);
        assert_eq!(stroke(keypad('5'), Key::Num5, NONE), Some(length));
        assert_eq!(
            stroke(keypad('5'), Key::Num5, Modifiers::COMMAND),
            Some(rest)
        );
        assert_eq!(stroke(keypad('/'), Key::Slash, NONE), Some(Stroke::Tie));
        // Without Num Lock.
        assert_eq!(
            stroke(Key::ArrowLeft, Key::Num4, NONE),
            Some(Stroke::Previous)
        );
        // Ctrl with + zooms.
        assert_eq!(stroke(keypad('+'), Key::Plus, Modifiers::COMMAND), None);
    }
}

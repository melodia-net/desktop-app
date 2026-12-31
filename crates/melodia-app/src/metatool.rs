//! Metatools: a key that is held while clicking writes what is assigned to it.

use std::collections::BTreeMap;

use egui::{Context, Event, Key};
use melodia_model::{ExpressionKind, KeySignature, LineKind, Mode, NoteValue, TimeSignature};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    expression,
    keys::{KEYPAD, digit},
    on_note::{self, OnNote},
    signing::{CLEFS, Notes, Signature, short},
    tool::{Shape, Tool},
};

/// What a key writes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Meaning {
    Signature(Signature),
    OnNote(OnNote),
    Expression(ExpressionKind),
    Line(LineKind),
}

/// What is on the keys, by the name of the tool and the key.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub(crate) struct Metatools(BTreeMap<String, Meaning>);

impl<'de> Deserialize<'de> for Metatools {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        // A key that another version understands differently must not cost
        // someone all their settings.
        let all = BTreeMap::<String, serde_json::Value>::deserialize(from)?;
        let read = |(id, value)| Some((id, serde_json::from_value(value).ok()?));
        Ok(Self(all.into_iter().filter_map(read).collect()))
    }
}

impl Metatools {
    fn id(tool: Tool, key: char) -> Option<String> {
        let tool = match tool {
            Tool::Clef => "clef",
            Tool::KeySignature => "key",
            Tool::TimeSignature => "time",
            Tool::Articulation => "articulation",
            Tool::Expression => "expression",
            Tool::SmartShape => "shape",
            _ => return None,
        };
        Some(format!("{tool} {key}"))
    }

    pub(crate) fn assign(&mut self, tool: Tool, key: char, meaning: Meaning) {
        if let Some(id) = Self::id(tool, key) {
            self.0.insert(id, meaning);
        }
    }

    pub(crate) fn get(&self, tool: Tool, key: char) -> Option<Meaning> {
        let own = Self::id(tool, key).and_then(|id| self.0.get(&id));
        own.cloned().or_else(|| usual(tool, key))
    }
}

/// What is on a key before someone assigns it: the same as in Finale.
fn usual(tool: Tool, key: char) -> Option<Meaning> {
    let place = |keys: &str| keys.chars().position(|one| one == key);
    match tool {
        Tool::Clef => {
            let clef = CLEFS.get(place("12345678BCA9 EF  H")?)?.0;
            Some(Meaning::Signature(Signature::Clef(clef)))
        }
        Tool::KeySignature => {
            let (mode, from_flats) = match place("UYTREWQ81234567") {
                Some(place) => (Mode::Major, place),
                None => (Mode::Minor, place("MNBVCXZASDFGHJK")?),
            };
            let fifths = i8::try_from(from_flats).ok()? - 7;
            let key = Signature::Key(KeySignature { fifths, mode }, Notes::UP);
            Some(Meaning::Signature(key))
        }
        Tool::TimeSignature => {
            let (counts, unit): (&[u16], _) = match key {
                '0' => (&[12], NoteValue::Quarter),
                '1'..='9' => (&[u16::from(key as u8 - b'0')], NoteValue::Quarter),
                'Q' => (&[1], NoteValue::Eighth),
                'W' => (&[2], NoteValue::Eighth),
                'E' => (&[3], NoteValue::Eighth),
                'R' => (&[4], NoteValue::Eighth),
                'T' => (&[3, 2], NoteValue::Eighth),
                'Y' => (&[6], NoteValue::Eighth),
                'U' => (&[4, 3], NoteValue::Eighth),
                'I' => (&[8], NoteValue::Eighth),
                'O' => (&[9], NoteValue::Eighth),
                'P' => (&[12], NoteValue::Eighth),
                'A' => (&[1], NoteValue::Half),
                'S' | 'X' => (&[2], NoteValue::Half),
                'D' => (&[3], NoteValue::Half),
                'F' => (&[4], NoteValue::Half),
                'C' => (&[4], NoteValue::Quarter),
                _ => return None,
            };
            let mut time = TimeSignature::new(counts[0], unit);
            time.parts[0].counts = counts.to_vec();
            if matches!(key, 'C' | 'X') {
                time.symbol = short(&time)?;
            }
            Some(Meaning::Signature(Signature::Time { time, rebar: true }))
        }
        Tool::Articulation => on_note::usual(key).map(Meaning::OnNote),
        Tool::Expression => expression::usual(key).map(Meaning::Expression),
        Tool::SmartShape => Shape::on_key(key).map(|shape| Meaning::Line(shape.kind())),
        _ => None,
    }
}

/// What a key does in these tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Open,
    Assign(char),
    /// The key goes down, and stays held.
    Hold(char),
}

/// The key that writes the same as the last time.
pub(crate) const AGAIN: char = '-';

/// The letter or digit of a key, `,`, `.` or [`AGAIN`]. Digits go by their place, as in
/// the other tools.
pub(crate) fn character(key: Key, physical: Option<Key>) -> Option<char> {
    if let Some(digit) = digit(key, physical) {
        return char::from_digit(u32::try_from(digit).ok()?, 10);
    }
    if key == Key::Minus || key == KEYPAD[11] {
        return Some(AGAIN);
    }
    // On a French keyboard, the full stop is over the semicolon.
    match key {
        Key::Comma => return Some(','),
        Key::Period | Key::Semicolon => return Some('.'),
        _ => {}
    }
    let mut name = key.name().chars();
    let letter = name.next().filter(|_| name.next().is_none())?;
    letter.is_ascii_uppercase().then_some(letter)
}

/// Takes the keys that these tools know, and keeps track of the one that is
/// held.
pub(crate) fn pressed(ctx: &Context, held: &mut Option<char>) -> Vec<Press> {
    ctx.input_mut(|input| {
        if !input.focused {
            *held = None;
        }
        let mut all = Vec::new();
        input.events.retain(|event| {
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
            if modifiers.command || modifiers.alt {
                return true;
            }
            if *key == Key::Enter && *pressed && !modifiers.shift {
                all.push(Press::Open);
                return false;
            }
            let Some(character) = character(*key, *physical_key) else {
                return true;
            };
            match (*pressed, modifiers.shift) {
                (false, _) if *held == Some(character) => *held = None,
                (false, _) => {}
                (true, _) if *repeat => {}
                (true, true) if character == AGAIN => {}
                (true, true) => all.push(Press::Assign(character)),
                (true, false) => {
                    *held = Some(character);
                    all.push(Press::Hold(character));
                }
            }
            false
        });
        all
    })
}

#[cfg(test)]
mod tests {
    use melodia_model::Fraction;

    use super::*;
    use crate::{signing::key_name, text::Text};

    #[test]
    fn the_usual_keys_are_those_of_finale() {
        let clef = |key| match usual(Tool::Clef, key) {
            Some(Meaning::Signature(Signature::Clef(clef))) => {
                CLEFS.iter().find(|one| one.0 == clef).unwrap().1
            }
            _ => "",
        };
        for (key, name) in [
            ('1', "clef-treble"),
            ('4', "clef-bass"),
            ('6', "clef-treble-low"),
            ('8', "clef-baritone"),
            ('9', "clef-french-violin"),
            ('A', "clef-baritone-c"),
            ('B', "clef-mezzo-soprano"),
            ('C', "clef-soprano"),
            ('F', "clef-bass-high"),
            ('H', "clef-tablature"),
            ('Z', ""),
        ] {
            assert_eq!(clef(key), name, "{key}");
        }
        let english = Text::new(&["en".to_owned()]);
        let name = |key| match usual(Tool::KeySignature, key) {
            Some(Meaning::Signature(Signature::Key(key, _))) => key_name(&english, key),
            _ => String::new(),
        };
        for (key, expected) in [
            ('8', "C major"),
            ('1', "G major"),
            ('Q', "F major"),
            ('U', "C flat major"),
            ('A', "A minor"),
            ('S', "E minor"),
            ('M', "A flat minor"),
            ('K', "A sharp minor"),
        ] {
            assert_eq!(name(key), expected, "{key}");
        }
        for (key, length) in [('3', (3, 4)), ('T', (5, 8)), ('X', (1, 1)), ('0', (3, 1))] {
            let meaning = usual(Tool::TimeSignature, key);
            let Some(Meaning::Signature(Signature::Time { time, .. })) = meaning else {
                panic!("{key} writes nothing");
            };
            assert_eq!(time.length(), Fraction::new(length.0, length.1), "{key}");
        }
    }

    #[test]
    fn a_strange_key_leaves_the_others() {
        let saved = r#"{"clef X": "Trumpet", "articulation Y": {"OnNote": {"Tremolo": 2}}}"#;
        let read: Metatools = serde_json::from_str(saved).unwrap();
        let tremolo = Meaning::OnNote(OnNote::Tremolo(2));
        assert_eq!(read.get(Tool::Articulation, 'Y'), Some(tremolo));
        assert_eq!(read.get(Tool::Clef, 'X'), None);
    }
}

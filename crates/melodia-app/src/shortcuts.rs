//! Which keys do what. Finale's shortcuts are built in. Someone can keep sets
//! of their own, which say only what differs from them.

use std::{collections::BTreeMap, fmt, str::FromStr};

use egui::{Key, Modifiers};
use serde::{Deserialize, Serialize};

use crate::{
    commands::{Does, find},
    keys::{DIGITS, KEYPAD, KEYPAD_CHARACTERS, digit},
};

/// Signs that no keyboard has on a digit key without AltGr.
const ALTGR_SIGNS: [Key; 7] = [
    Key::OpenBracket,
    Key::CloseBracket,
    Key::OpenCurlyBracket,
    Key::CloseCurlyBracket,
    Key::Backslash,
    Key::Pipe,
    Key::Backtick,
];
const SIGNS: [Key; 11] = [
    Key::Colon,
    Key::Comma,
    Key::Equals,
    Key::Exclamationmark,
    Key::Minus,
    Key::Period,
    Key::Plus,
    Key::Questionmark,
    Key::Quote,
    Key::Semicolon,
    Key::Slash,
];

/// A key on the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Button {
    /// Above the letters, by its place.
    Digit(usize),
    /// On the numeric keypad, by its place in [`KEYPAD`].
    Keypad(usize),
    /// By what is printed on it.
    Key(Key),
}

/// Keys that are pressed together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub(crate) struct Keys {
    pub(crate) ctrl: bool,
    pub(crate) alt: bool,
    pub(crate) shift: bool,
    pub(crate) button: Button,
}

impl Keys {
    /// The keys behind an event of egui, the same for every keyboard. A sign
    /// that needs Shift on this one is only the sign.
    pub(crate) fn of(key: Key, physical: Option<Key>, modifiers: Modifiers) -> Self {
        let mut keys = Self {
            ctrl: modifiers.command,
            alt: modifiers.alt,
            shift: modifiers.shift,
            button: Button::Key(key),
        };
        let is_elsewhere = physical.is_some_and(|place| place != key);
        if let Some(index) = KEYPAD.iter().position(|own| *own == key) {
            keys.button = Button::Keypad(index);
        } else if ALTGR_SIGNS.contains(&key) {
            if is_elsewhere {
                keys = Self::new(key);
            }
        } else if let Some(digit) = digit(key, physical) {
            keys.button = Button::Digit(digit);
        } else if key == Key::Plus && physical == Some(Key::Equals) {
            keys.button = Button::Key(Key::Equals);
        } else if SIGNS.contains(&key) && is_elsewhere {
            keys.shift = false;
        }
        keys
    }

    const fn new(key: Key) -> Self {
        Self {
            ctrl: false,
            alt: false,
            shift: false,
            button: Button::Key(key),
        }
    }

    /// Whether these also type something, or move in a text or a list.
    pub(crate) fn is_plain(self) -> bool {
        let is_function = matches!(self.button, Button::Key(key) if is_function(key));
        !self.ctrl && !self.alt && !is_function
    }

    /// What the built-in shortcuts do with these.
    fn usual<P: Does>(self) -> Option<P> {
        let modifiers = Modifiers {
            alt: self.alt,
            ctrl: self.ctrl,
            shift: self.shift,
            mac_cmd: false,
            command: self.ctrl,
        };
        let (key, place) = match self.button {
            Button::Digit(digit) => (DIGITS[digit], Some(DIGITS[digit])),
            Button::Keypad(index) => (KEYPAD[index], None),
            Button::Key(key) => (key, None),
        };
        P::usual(key, place, modifiers)
    }

    /// Simpler keys that say the same when they do the same.
    fn simpler(self) -> impl Iterator<Item = Self> {
        let is_plus = self.button == Button::Key(Key::Plus);
        let button = if is_plus {
            Button::Key(Key::Equals)
        } else {
            self.button
        };
        let all = [false, true].into_iter().flat_map(move |ctrl| {
            [false, true].into_iter().flat_map(move |alt| {
                [false, true].into_iter().map(move |shift| Self {
                    ctrl: self.ctrl && ctrl,
                    alt: self.alt && alt,
                    shift: self.shift && shift,
                    button,
                })
            })
        });
        all.filter(move |keys| *keys != self)
    }

    /// All that could be a shortcut.
    fn all() -> impl Iterator<Item = Self> {
        let digits = (0..DIGITS.len()).map(Button::Digit);
        let keypad = (0..KEYPAD.len()).map(Button::Keypad);
        let others = Key::ALL.iter().filter(|key| !DIGITS.contains(key));
        let others = others.filter(|key| !KEYPAD.contains(key) && !is_modifier(**key));
        let buttons = (others.map(|key| Button::Key(*key)))
            .chain(digits)
            .chain(keypad);
        buttons.flat_map(|button| {
            (0..8).map(move |bits| Self {
                ctrl: bits & 1 != 0,
                alt: bits & 2 != 0,
                shift: bits & 4 != 0,
                button,
            })
        })
    }
}

/// Whether a key is one of F1 to F20. The others stand for the keypad.
pub(crate) fn is_function(key: Key) -> bool {
    (Key::F1..=Key::F20).contains(&key)
}

/// Whether a key only changes what others do.
pub(crate) fn is_modifier(key: Key) -> bool {
    (Key::ShiftLeft..=Key::SuperRight).contains(&key)
        || (Key::CapsLock..=Key::ScrollLock).contains(&key)
}

impl fmt::Display for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (is_held, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ] {
            if is_held {
                f.write_str(name)?;
            }
        }
        match self.button {
            Button::Digit(digit) => write!(f, "{digit}"),
            Button::Keypad(index) => {
                let character = char::from(KEYPAD_CHARACTERS.as_bytes()[index]);
                write!(f, "Keypad {character}")
            }
            Button::Key(key) => f.write_str(key.name()),
        }
    }
}

impl From<Keys> for String {
    fn from(keys: Keys) -> Self {
        keys.to_string()
    }
}

impl FromStr for Keys {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut rest = text;
        let mut take = |name| {
            let after = rest.strip_prefix(name);
            rest = after.unwrap_or(rest);
            after.is_some()
        };
        let (ctrl, alt, shift) = (take("Ctrl+"), take("Alt+"), take("Shift+"));
        let button = if let Some(character) = rest.strip_prefix("Keypad ") {
            let is_one = |index: &usize| character.len() == 1 && *index < KEYPAD.len();
            KEYPAD_CHARACTERS
                .find(character)
                .filter(is_one)
                .map(Button::Keypad)
        } else if let [digit @ b'0'..=b'9'] = rest.as_bytes() {
            Some(Button::Digit(usize::from(digit - b'0')))
        } else {
            let key = Key::from_name(rest);
            key.filter(|key| !KEYPAD.contains(key)).map(Button::Key)
        };
        Ok(Self {
            ctrl,
            alt,
            shift,
            button: button.ok_or_else(|| format!("no keys: {text}"))?,
        })
    }
}

impl TryFrom<String> for Keys {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

/// Where a shortcut works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Place {
    /// Everywhere, unless the tool has another meaning for the keys.
    Program,
    Selection,
    SimpleEntry,
    SpeedyEntry,
}

impl Place {
    pub(crate) const ALL: [(Self, &'static str); 4] = [
        (Self::Program, "shortcuts-program"),
        (Self::Selection, "tool-selection"),
        (Self::SimpleEntry, "tool-simple-entry"),
        (Self::SpeedyEntry, "tool-speedy-entry"),
    ];
}

/// What keys do instead of what is built in: a command, by its identity in
/// `commands.rs`, or nothing.
type Changes = BTreeMap<Place, BTreeMap<Keys, Option<String>>>;

/// A set that someone made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Set {
    pub(crate) name: String,
    changes: Changes,
}

/// A file with a set, to share.
#[derive(Serialize, Deserialize)]
struct SetFile {
    /// Says what the file is, and which form it has.
    melodia_shortcuts: u32,
    #[serde(flatten)]
    set: Set,
}

const FORM: u32 = 1;
/// The ending of such files.
pub(crate) const ENDING: &str = "melodia-keys";
/// A set with every command there is stays far below it.
const LARGEST_FILE: usize = 1 << 20;

impl Set {
    pub(crate) fn write(&self) -> Vec<u8> {
        let set = self.clone();
        let file = SetFile {
            melodia_shortcuts: FORM,
            set,
        };
        serde_json::to_vec_pretty(&file).expect("shortcuts are plain data")
    }

    pub(crate) fn read(contents: &[u8]) -> Option<Self> {
        if contents.len() > LARGEST_FILE {
            return None;
        }
        let file: SetFile = serde_json::from_slice(contents).ok()?;
        (file.melodia_shortcuts == FORM).then_some(file.set)
    }
}

/// A set to choose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Chosen {
    #[default]
    Finale,
    /// For keyboards without a keypad, as Finale's own.
    Laptop,
    /// One of the sets that someone made.
    Own(usize),
}

/// All sets, and the one in use.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Shortcuts {
    pub(crate) chosen: Chosen,
    pub(crate) sets: Vec<Set>,
}

impl Shortcuts {
    pub(crate) fn all(&self) -> Vec<Chosen> {
        let own = (0..self.sets.len()).map(Chosen::Own);
        [Chosen::Finale, Chosen::Laptop]
            .into_iter()
            .chain(own)
            .collect()
    }

    fn changes(&self) -> Option<&Changes> {
        static LAPTOP: std::sync::LazyLock<Changes> = std::sync::LazyLock::new(laptop);
        match self.chosen {
            Chosen::Finale => None,
            Chosen::Laptop => Some(&LAPTOP),
            Chosen::Own(index) => self.sets.get(index).map(|set| &set.changes),
        }
    }

    /// What someone means who presses these keys.
    pub(crate) fn meaning<P: Does>(
        &self,
        key: Key,
        physical: Option<Key>,
        modifiers: Modifiers,
    ) -> Option<P> {
        let usual = P::usual(key, physical, modifiers);
        let Some(own) = self.changes().and_then(|changes| changes.get(&P::PLACE)) else {
            return usual;
        };
        let keys = Keys::of(key, physical, modifiers);
        let same = || {
            usual?;
            let mut simpler = keys.simpler().filter(|keys| keys.usual() == usual);
            simpler.find_map(|keys| own.get(&keys))
        };
        match own.get(&keys).or_else(same) {
            Some(Some(command)) => find(command),
            Some(None) => None,
            None => usual,
        }
    }

    /// Whether these keys do something else than usual, or nothing.
    pub(crate) fn is_changed(&self, place: Place, keys: Keys) -> bool {
        let own = self.changes().and_then(|changes| changes.get(&place));
        own.is_some_and(|own| own.contains_key(&keys))
    }

    /// All keys that do something, those that someone chose first.
    pub(crate) fn list<P: Does>(&self) -> Vec<(Keys, P)> {
        let own = self.changes().and_then(|changes| changes.get(&P::PLACE));
        let mut list = Vec::new();
        for (keys, command) in own.into_iter().flatten() {
            let command = command.as_deref().and_then(find);
            list.extend(command.map(|command| (*keys, command)));
        }
        let usual = Keys::all().filter_map(|keys| Some((keys, keys.usual::<P>()?)));
        list.extend(usual.filter(|(keys, does)| {
            // Anyone who presses more keys than needed still gets there.
            let is_first = keys.simpler().all(|other| other.usual() != Some(*does));
            is_first && own.is_none_or(|own| !own.contains_key(keys))
        }));
        list
    }

    /// Makes a copy of the set in use, and uses that.
    pub(crate) fn copy(&mut self, name: &str) {
        let changes = self.changes().cloned().unwrap_or_default();
        let name = name.to_owned();
        self.add(Set { name, changes });
    }

    /// Adds a set, and uses it. Another one may have the name already.
    pub(crate) fn add(&mut self, mut set: Set) {
        let base = set.name.clone();
        let mut number = 1;
        while self.sets.iter().any(|other| other.name == set.name) {
            number += 1;
            set.name = format!("{base} {number}");
        }
        self.sets.push(set);
        self.chosen = Chosen::Own(self.sets.len() - 1);
    }

    /// Takes away the set in use, unless it is built in.
    pub(crate) fn remove(&mut self) {
        if let Chosen::Own(index) = self.chosen
            && index < self.sets.len()
        {
            self.sets.remove(index);
            self.chosen = Chosen::Finale;
        }
    }

    pub(crate) fn own(&mut self) -> Option<&mut Set> {
        match self.chosen {
            Chosen::Own(index) => self.sets.get_mut(index),
            _ => None,
        }
    }

    /// Makes the set in use the same as the built-in one.
    pub(crate) fn reset(&mut self) {
        if let Some(set) = self.own() {
            set.changes.clear();
        }
    }

    pub(crate) fn is_as_built_in(&self) -> bool {
        let changes = self.changes();
        changes.is_none_or(|changes| changes.values().all(BTreeMap::is_empty))
    }

    /// Gives keys to a command, or to none. A set that is built in stays as it
    /// is, and a copy with this name takes its place.
    pub(crate) fn assign<P: Does>(&mut self, keys: Keys, command: Option<&str>, name: &str) {
        if self.own().is_none() {
            self.copy(name);
        }
        let Some(set) = self.own() else {
            return;
        };
        let changes = set.changes.entry(P::PLACE).or_default();
        if command.and_then(find::<P>) == keys.usual() {
            changes.remove(&keys);
        } else {
            changes.insert(keys, command.map(str::to_owned));
        }
    }
}

/// Finale's set for laptops: without a keypad, Alt with a digit chooses the
/// length of what comes next.
fn laptop() -> Changes {
    let digits = (0..=8).flat_map(|digit| {
        let keys = |ctrl, shift| Keys {
            ctrl,
            alt: true,
            shift,
            button: Button::Digit(digit),
        };
        [
            (keys(false, false), Some(format!("stroke-length:{digit}"))),
            (
                keys(true, true),
                Some(format!("stroke-change-length:{digit}")),
            ),
        ]
    });
    BTreeMap::from([(Place::SimpleEntry, digits.collect())])
}

#[cfg(test)]
mod tests {
    use egui::Modifiers as M;
    use melodia_edit::Stroke;
    use melodia_model::{Alteration, NoteValue};

    use super::*;
    use crate::{action::Action, commands::Named, keys::Press};

    fn does(shortcuts: &Shortcuts, key: Key, place: Key, modifiers: M) -> Option<Press> {
        shortcuts.meaning(key, Some(place), modifiers)
    }

    fn keys(text: &str) -> Keys {
        text.parse().unwrap()
    }

    #[test]
    fn keys_keep_their_names() {
        for keys in Keys::all() {
            assert_eq!(keys.to_string().parse(), Ok(keys));
        }
        assert!("Ctrl+Nonsense".parse::<Keys>().is_err());
        assert!("Keypad 12".parse::<Keys>().is_err());
        assert!("Keypad ".parse::<Keys>().is_err());
    }

    #[test]
    fn commands_have_different_identities() {
        fn check<P: Does + std::fmt::Debug>() {
            let all: Vec<Named<P>> = P::all();
            for (index, named) in all.iter().enumerate() {
                let id = named.id();
                assert_eq!(find::<P>(&id), Some(named.does), "{id}");
                assert!(all[..index].iter().all(|other| other.does != named.does));
            }
            // The list in the dialog has all that the keys do.
            for (keys, does) in Shortcuts::default().list::<P>() {
                let is_there = all.iter().any(|named| named.does == does);
                let is_fixed = keys.button == Button::Key(Key::Escape)
                    || matches!(keys.button, Button::Key(key) if is_function(key));
                assert!(is_there || is_fixed, "{keys}: {does:?}");
            }
        }
        check::<Action>();
        check::<crate::selecting::Press>();
        check::<Press>();
        check::<crate::speedy::Press>();
    }

    #[test]
    fn the_laptop_set_needs_no_keypad() {
        let laptop = Shortcuts {
            chosen: Chosen::Laptop,
            ..Shortcuts::default()
        };
        let quarter = NoteValue::Quarter;
        assert_eq!(
            does(&laptop, Key::Num5, Key::Num5, M::ALT),
            Some(Press::Stroke(Stroke::Length(quarter)))
        );
        // A French keyboard types ( with this key.
        assert_eq!(
            does(
                &laptop,
                Key::Num5,
                Key::Num5,
                M::ALT | M::COMMAND | M::SHIFT
            ),
            Some(Press::Stroke(Stroke::ChangeLength(quarter)))
        );
        assert_eq!(
            does(&laptop, Key::T, Key::T, M::NONE),
            Some(Press::Stroke(Stroke::Tie))
        );
    }

    #[test]
    fn a_change_makes_a_copy_and_works_on_every_keyboard() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.assign::<Press>(keys("Period"), None, "Mine");
        shortcuts.assign::<Press>(keys("J"), Some("note-dot"), "Mine");
        assert_eq!(shortcuts.sets.len(), 1);
        assert_eq!(shortcuts.chosen, Chosen::Own(0));
        let dot = Some(Press::Stroke(Stroke::Dot));
        assert_eq!(does(&shortcuts, Key::J, Key::J, M::NONE), dot);
        assert_eq!(does(&shortcuts, Key::Period, Key::Period, M::NONE), None);
        // The dot of a French keyboard needs Shift.
        assert_eq!(does(&shortcuts, Key::Period, Key::Comma, M::SHIFT), None);

        // Shift with - means something else than - alone.
        shortcuts.assign::<Press>(keys("Minus"), None, "Mine");
        let double_flat = Stroke::Accidental(Alteration::DOUBLE_FLAT);
        assert_eq!(
            does(&shortcuts, Key::Minus, Key::Minus, M::SHIFT),
            Some(Press::Stroke(double_flat))
        );

        // Back to what is built in leaves nothing behind.
        shortcuts.assign::<Press>(keys("Minus"), Some("note-flat"), "Mine");
        shortcuts.assign::<Press>(keys("Period"), Some("note-dot"), "Mine");
        shortcuts.assign::<Press>(keys("J"), None, "Mine");
        assert!(shortcuts.is_as_built_in());
    }

    #[test]
    fn sets_survive_a_file() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.assign::<Action>(keys("F5"), Some("tool-clef"), "Mine");
        shortcuts.assign::<Action>(keys("Ctrl+K"), None, "Mine");
        let written = shortcuts.sets[0].write();
        let read = Set::read(&written).unwrap();
        assert_eq!(read, shortcuts.sets[0]);
        // The name is taken.
        shortcuts.add(read);
        assert_eq!(shortcuts.sets[1].name, "Mine 2");
        assert_eq!(Set::read(b"{}"), None);
        assert_eq!(Set::read(b"\x00"), None);
    }
}

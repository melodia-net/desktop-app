//! The notes that a chord symbol stands for.

use std::collections::BTreeSet;

use melodia_model::{ChordNote, ChordSymbol};

/// The C under which the root of a chord is not played.
const LOWEST_ROOT: u8 = 48;
/// The same for its bass note, an octave below.
const LOWEST_BASS: u8 = 36;

/// The keys of a chord with a bass note below, lowest first. Nothing for "N.C.".
pub(crate) fn keys(symbol: &ChordSymbol) -> Vec<u8> {
    let Some(root) = symbol.root else {
        return Vec::new();
    };
    let bass = symbol.bass.unwrap_or(root);
    let root = LOWEST_ROOT + above_c(root);
    let mut keys = vec![LOWEST_BASS + above_c(bass)];
    keys.extend(tones(&symbol.suffix).into_iter().map(|tone| root + tone));
    keys
}

fn above_c(note: ChordNote) -> u8 {
    let quarters = note.step.semitones() * 2 + i32::from(note.alteration.in_quarter_tones());
    u8::try_from((quarters / 2).rem_euclid(12)).unwrap_or(0)
}

/// A chord that someone played, with its notes as keys of the lowest octave:
/// 0 is C and 11 is B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayedChord {
    /// The root.
    pub root: u8,
    /// What follows the root in a chord symbol.
    pub suffix: &'static str,
    /// The lowest note, if it is another one.
    pub bass: Option<u8>,
}

/// The chords that are recognized. Of two with the same notes, the first wins.
const KNOWN: [&str; 29] = [
    "",
    "m",
    "7",
    "maj7",
    "m7",
    "°",
    "ø7",
    "°7",
    "+",
    "6",
    "m6",
    "sus4",
    "sus2",
    "7sus4",
    "9",
    "m9",
    "maj9",
    "add9",
    "madd9",
    "7(b9)",
    "7(#9)",
    "7(b5)",
    "7(#5)",
    "m(maj7)",
    "13",
    "m11",
    "maj7(#11)",
    "7(#11)",
    "5",
];

/// Names a chord by the MIDI keys that were played. Nothing if they are no chord
/// that has a usual name.
#[must_use]
pub fn name_chord(keys: &[u8]) -> Option<PlayedChord> {
    let lowest = keys.iter().min()? % 12;
    let played: BTreeSet<u8> = keys.iter().map(|key| key % 12).collect();
    // The lowest note is the likeliest root.
    let others = played.iter().copied().filter(|key| *key != lowest);
    let roots: Vec<u8> = std::iter::once(lowest).chain(others).collect();
    let find = |without_fifth: bool| {
        roots.iter().find_map(|&root| {
            let is_it = |suffix: &&str| {
                let tones = tones(suffix);
                // Without its fifth, a triad could be anything.
                let leaves_out = |tone: u8| without_fifth && tone == 7 && tones.len() > 3;
                let own = tones.iter().filter(|tone| !leaves_out(**tone));
                let own: BTreeSet<u8> = own.map(|tone| (root + tone) % 12).collect();
                own == played
            };
            let suffix = KNOWN.into_iter().find(is_it)?;
            Some(PlayedChord {
                root,
                suffix,
                bass: (root != lowest).then_some(lowest),
            })
        })
    };
    find(false).or_else(|| find(true))
}

/// What a suffix adds up to, in semitones above the root.
struct Tones {
    third: Option<u8>,
    fifth: Option<u8>,
    seventh: Option<u8>,
    others: Vec<u8>,
    /// The seventh of the chord is a major one, if it has one.
    is_major: bool,
    is_diminished: bool,
}

/// The tones of a chord, in semitones above the root. What is not understood is
/// passed over.
fn tones(suffix: &str) -> Vec<u8> {
    let text = suffix
        .replace('♭', "b")
        .replace('♯', "#")
        .replace(['Δ', '△'], "maj7")
        .replace("Maj", "maj")
        .replace("MAJ", "maj");
    let mut tones = Tones {
        third: Some(4),
        fifth: Some(7),
        seventh: None,
        others: Vec::new(),
        is_major: false,
        is_diminished: false,
    };
    let mut rest = text.as_str();
    while let Some(letter) = rest.chars().next() {
        let is_start = rest.len() == text.len();
        rest = tones
            .take(rest, is_start)
            .unwrap_or(&rest[letter.len_utf8()..]);
    }
    let Tones {
        third,
        fifth,
        seventh,
        mut others,
        ..
    } = tones;
    others.extend([Some(0), third, fifth, seventh].into_iter().flatten());
    others.sort_unstable();
    others.dedup();
    others
}

impl Tones {
    /// Takes the next word of a suffix, and returns what is left.
    fn take<'a>(&mut self, text: &'a str, is_start: bool) -> Option<&'a str> {
        let after = |words: &[&str]| words.iter().find_map(|word| text.strip_prefix(word));
        if let Some(rest) = after(&["maj", "Ma", "ma", "M"])
            // This is a minor chord with an added tone.
            && !text.starts_with("madd")
        {
            self.is_major = true;
            return Some(rest);
        }
        if let Some(rest) = after(&["dim", "°", "o"]) {
            (self.third, self.fifth, self.is_diminished) = (Some(3), Some(6), true);
            return Some(rest);
        }
        if let Some(rest) = after(&["ø7", "ø", "Ø"]) {
            (self.third, self.fifth, self.seventh) = (Some(3), Some(6), Some(10));
            return Some(rest);
        }
        if let Some(rest) = after(&["min", "mi", "m"]) {
            self.third = Some(3);
            return Some(rest);
        }
        if let Some(rest) = after(&["aug"]) {
            self.fifth = Some(8);
            return Some(rest);
        }
        if let Some(rest) = after(&["sus"]) {
            let (sus, rest) = match rest.strip_prefix('2') {
                Some(rest) => (2, rest),
                None => (5, rest.strip_prefix('4').unwrap_or(rest)),
            };
            self.third = None;
            self.others.push(sus);
            return Some(rest);
        }
        if let Some(rest) = after(&["add"]) {
            let (degree, change, rest) = degree(rest)?;
            self.others.push(tone(degree, change)?);
            return Some(rest);
        }
        if let Some(rest) = after(&["omit", "no"]) {
            let (degree, _, rest) = degree(rest.trim_start())?;
            match degree {
                3 => self.third = None,
                5 => self.fifth = None,
                _ => {}
            }
            return Some(rest);
        }
        if let Some(rest) = after(&["alt"]) {
            (self.fifth, self.seventh) = (Some(8), Some(10));
            self.others.extend([13, 15]);
            return Some(rest);
        }
        if is_start && let Some(rest) = after(&["-"]) {
            self.third = Some(3);
            return Some(rest);
        }
        if is_start
            && let Some(rest) = after(&["+"])
            && !rest.starts_with("11")
        {
            self.fifth = Some(8);
            return Some(rest);
        }
        let (degree, change, rest) = degree(text)?;
        self.add(degree, change, is_start);
        Some(rest)
    }

    fn add(&mut self, degree: u8, change: i8, is_start: bool) {
        let seventh = match (self.is_major, self.is_diminished) {
            (true, _) => 11,
            (_, true) => 9,
            _ => 10,
        };
        match (degree, change) {
            // A power chord has no third.
            (5, 0) if is_start => self.third = None,
            (5, _) => self.fifth = tone(5, change),
            (6, _) => self.others.extend(tone(6, change)),
            (69, _) => self.others.extend([9, 14]),
            (7, 0) => self.seventh = Some(seventh),
            // An ordinary ninth and what is above it stand on a seventh.
            (9 | 11 | 13, 0) => {
                if !self.others.contains(&9) {
                    self.seventh = Some(seventh);
                }
                self.others.push(14);
                if degree == 11 {
                    self.others.push(17);
                } else if degree == 13 {
                    self.others.push(21);
                }
            }
            _ => self.others.extend(tone(degree, change)),
        }
    }
}

/// A degree with its accidental, such as `b9`, and what follows it.
fn degree(text: &str) -> Option<(u8, i8, &str)> {
    let (change, rest) = match text.chars().next()? {
        'b' | '-' => (-1, &text[1..]),
        '#' | '+' => (1, &text[1..]),
        _ => (0, text),
    };
    // The long ones first.
    let degrees = ["69", "13", "11", "9", "7", "6", "5", "4", "3", "2"];
    let digits = degrees.iter().find(|digits| rest.starts_with(**digits))?;
    Some((digits.parse().ok()?, change, &rest[digits.len()..]))
}

fn tone(degree: u8, change: i8) -> Option<u8> {
    let plain: u8 = match degree {
        2 => 2,
        3 => 4,
        4 => 5,
        5 => 7,
        6 => 9,
        7 => 11,
        9 => 14,
        11 => 17,
        13 => 21,
        _ => return None,
    };
    plain.checked_add_signed(change)
}

#[cfg(test)]
mod tests {
    use super::{name_chord, tones};

    #[test]
    fn played_chords_get_their_names() {
        for (keys, expected) in [
            (&[60, 64, 67][..], Some((0, "", None))),
            // The same an octave apart, and turned over.
            (&[36, 60, 64, 67, 72], Some((0, "", None))),
            (&[52, 60, 67], Some((0, "", Some(4)))),
            (&[57, 60, 64, 67], Some((9, "m7", None))),
            (&[60, 64, 67, 69], Some((0, "6", None))),
            (&[55, 59, 65], Some((7, "7", None))),
            (&[59, 62, 65, 68], Some((11, "°7", None))),
            (&[50, 57, 67], Some((2, "sus4", None))),
            (&[48, 58, 62, 64], Some((0, "9", None))),
            (&[60, 67], Some((0, "5", None))),
            (&[60], None),
            (&[60, 61, 62], None),
        ] {
            let name = name_chord(keys).map(|own| (own.root, own.suffix, own.bass));
            assert_eq!(name, expected, "{keys:?}");
        }
    }

    #[test]
    fn suffixes_are_understood() {
        for (suffix, expected) in [
            ("", &[0, 4, 7][..]),
            ("m", &[0, 3, 7]),
            ("-7", &[0, 3, 7, 10]),
            ("7", &[0, 4, 7, 10]),
            ("maj7", &[0, 4, 7, 11]),
            ("Maj9", &[0, 4, 7, 11, 14]),
            ("M7", &[0, 4, 7, 11]),
            ("△", &[0, 4, 7, 11]),
            ("m(maj7)", &[0, 3, 7, 11]),
            ("°", &[0, 3, 6]),
            ("dim7", &[0, 3, 6, 9]),
            ("ø7", &[0, 3, 6, 10]),
            ("m7(b5)", &[0, 3, 6, 10]),
            ("+", &[0, 4, 8]),
            ("+7", &[0, 4, 8, 10]),
            ("6", &[0, 4, 7, 9]),
            ("6/9", &[0, 4, 7, 9, 14]),
            ("m6", &[0, 3, 7, 9]),
            ("sus4", &[0, 5, 7]),
            ("7sus4", &[0, 5, 7, 10]),
            ("sus2", &[0, 2, 7]),
            ("add9", &[0, 4, 7, 14]),
            ("madd9", &[0, 3, 7, 14]),
            ("5", &[0, 7]),
            ("7(b9)", &[0, 4, 7, 10, 13]),
            ("7(♯9,b13)", &[0, 4, 7, 10, 15, 20]),
            ("7#11", &[0, 4, 7, 10, 18]),
            ("13", &[0, 4, 7, 10, 14, 21]),
            ("(no3)", &[0, 7]),
            ("what?", &[0, 4, 7]),
        ] {
            assert_eq!(tones(suffix), expected, "{suffix}");
        }
    }
}

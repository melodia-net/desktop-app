//! The instruments that Melodia knows, and ready-made ensembles. Their names are
//! in the translation files.

use std::{collections::HashMap, sync::OnceLock};

use melodia_model::{Clef, Family, Instrument, Interval, NewInstrument, Sound};

use crate::text::{LANGUAGES, Text};

/// An instrument, as it is before anyone changes it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Known {
    /// Its name in the translation files, after `instrument-`.
    pub(crate) key: &'static str,
    pub(crate) family: Family,
    clefs: &'static [Clef],
    /// The number of lines of each staff.
    lines: u8,
    /// From the sounding to the written pitch: steps and semitones.
    transposition: (i32, i32),
    /// A General MIDI program, or none for unpitched percussion.
    program: Option<u8>,
    /// The lowest and the highest sounding note of a good player, as MIDI keys.
    pub(crate) range: Option<(u8, u8)>,
}

impl Known {
    pub(crate) fn name(&self, text: &Text) -> String {
        text.get(&format!("instrument-{}", self.key))
    }

    /// The staves of an instrument, ready for a new score.
    pub(crate) fn for_score(&self, text: &Text, number: Option<usize>) -> NewInstrument {
        let numbered = |name: String| match number {
            Some(number) => format!("{name} {number}"),
            None => name,
        };
        let (steps, semitones) = self.transposition;
        NewInstrument {
            name: numbered(self.name(text)),
            short_name: numbered(text.get(&format!("instrument-{}-short", self.key))),
            clefs: self.clefs.to_vec(),
            lines: self.lines,
            transposition: Interval { steps, semitones },
            sound: self.program.map_or(Sound::Percussion, Sound::Program),
            family: self.family,
        }
    }

    pub(crate) fn staves(&self) -> usize {
        self.clefs.len()
    }
}

/// Finds an instrument by its key.
pub(crate) fn find(key: &str) -> Option<&'static Known> {
    INSTRUMENTS.iter().find(|known| known.key == key)
}

type Names = HashMap<String, Vec<&'static Known>>;

/// The names in all languages, in small letters. Scores come from everywhere.
fn names() -> &'static Names {
    static NAMES: OnceLock<Names> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names = Names::new();
        for language in LANGUAGES {
            let text = Text::new(&[language.code.to_owned()]);
            for known in INSTRUMENTS {
                let name = known.name(&text).to_lowercase();
                names.entry(name).or_default().push(known);
            }
        }
        names
    })
}

/// The known instrument that one in a score is, going by its name and its
/// sound. The model does not tell, because files from elsewhere do not.
pub(crate) fn guess(text: &Text, instrument: &Instrument) -> Option<&'static Known> {
    let has_sound = |known: &&&Known| match instrument.sound {
        Sound::Program(program) => known.program == Some(program),
        Sound::Percussion => known.program.is_none(),
        Sound::Unset => false,
    };
    let name = instrument.name.to_plain().to_lowercase();
    let name = name.trim().trim_end_matches(|c: char| c.is_ascii_digit());
    let name = name.trim_end();
    if let Some(all) = names().get(name) {
        // An alto sings in English, and is also a viola in French.
        let is_here = |known: &&&Known| known.name(text).to_lowercase() == name;
        let best = all.iter().find(has_sound);
        let best = best.or_else(|| all.iter().find(is_here));
        return best.or(all.first()).copied();
    }
    let Interval { steps, semitones } = instrument.transposition;
    let mut all = INSTRUMENTS.iter();
    all.find(|known| {
        known.program.is_some() && has_sound(&known) && known.transposition == (steps, semitones)
    })
}

/// The number of each instrument that is there more than once, such as Violin 1
/// and Violin 2.
pub(crate) fn numbers(all: &[&Known]) -> Vec<Option<usize>> {
    let count = |some: &[&Known], key| some.iter().filter(|known| known.key == key).count();
    let number = |(index, known): (usize, &&Known)| {
        (count(all, known.key) > 1).then(|| count(&all[..=index], known.key))
    };
    all.iter().enumerate().map(number).collect()
}

pub(crate) const FAMILIES: [(Family, &str); 6] = [
    (Family::Woodwind, "family-woodwind"),
    (Family::Brass, "family-brass"),
    (Family::Percussion, "family-percussion"),
    (Family::Keyboard, "family-keyboard"),
    (Family::Voice, "family-voice"),
    (Family::Strings, "family-strings"),
];

/// A treble clef that sounds an octave lower.
const TENOR_VOICE: Clef = Clef {
    octave: -1,
    ..Clef::TREBLE
};

/// An ensemble: its name in the translation files, after `ensemble-`, and the
/// keys of its instruments.
pub(crate) type Ensemble = (&'static str, &'static [&'static str]);

/// Ensembles under a heading.
pub(crate) const ENSEMBLES: &[(&str, &[Ensemble])] = &[
    (
        "ensembles-solo",
        &[
            ("piano", &["piano"]),
            ("voice-piano", &["voice", "piano"]),
            ("violin-piano", &["violin", "piano"]),
            ("flute-piano", &["flute", "piano"]),
            ("guitar", &["guitar"]),
            ("organ", &["organ"]),
            ("melody", &["voice"]),
        ],
    ),
    (
        "ensembles-chamber",
        &[
            ("string-quartet", &["violin", "violin", "viola", "cello"]),
            ("piano-trio", &["violin", "cello", "piano"]),
            (
                "piano-quintet",
                &["violin", "violin", "viola", "cello", "piano"],
            ),
            (
                "wind-quintet",
                &["flute", "oboe", "clarinet-b-flat", "horn", "bassoon"],
            ),
            (
                "brass-quintet",
                &[
                    "trumpet-b-flat",
                    "trumpet-b-flat",
                    "horn",
                    "trombone",
                    "tuba",
                ],
            ),
            (
                "saxophone-quartet",
                &[
                    "soprano-saxophone",
                    "alto-saxophone",
                    "tenor-saxophone",
                    "baritone-saxophone",
                ],
            ),
        ],
    ),
    (
        "ensembles-choir",
        &[
            ("mixed-choir", &["soprano", "alto", "tenor", "bass"]),
            (
                "mixed-choir-piano",
                &["soprano", "alto", "tenor", "bass", "piano"],
            ),
            ("equal-choir", &["soprano", "soprano", "alto"]),
        ],
    ),
    (
        "ensembles-large",
        &[
            (
                "string-orchestra",
                &["violin", "violin", "viola", "cello", "double-bass"],
            ),
            (
                "chamber-orchestra",
                &[
                    "flute",
                    "oboe",
                    "clarinet-b-flat",
                    "bassoon",
                    "horn",
                    "horn",
                    "trumpet-c",
                    "timpani",
                    "violin",
                    "violin",
                    "viola",
                    "cello",
                    "double-bass",
                ],
            ),
            (
                "orchestra",
                &[
                    "piccolo",
                    "flute",
                    "flute",
                    "oboe",
                    "oboe",
                    "clarinet-b-flat",
                    "clarinet-b-flat",
                    "bassoon",
                    "bassoon",
                    "horn",
                    "horn",
                    "horn",
                    "horn",
                    "trumpet-c",
                    "trumpet-c",
                    "trombone",
                    "trombone",
                    "bass-trombone",
                    "tuba",
                    "timpani",
                    "snare-drum",
                    "cymbals",
                    "harp",
                    "violin",
                    "violin",
                    "viola",
                    "cello",
                    "double-bass",
                ],
            ),
            (
                "concert-band",
                &[
                    "piccolo",
                    "flute",
                    "oboe",
                    "bassoon",
                    "clarinet-b-flat",
                    "clarinet-b-flat",
                    "clarinet-b-flat",
                    "bass-clarinet",
                    "alto-saxophone",
                    "alto-saxophone",
                    "tenor-saxophone",
                    "baritone-saxophone",
                    "trumpet-b-flat",
                    "trumpet-b-flat",
                    "trumpet-b-flat",
                    "horn",
                    "horn",
                    "trombone",
                    "trombone",
                    "euphonium",
                    "tuba",
                    "timpani",
                    "snare-drum",
                    "bass-drum",
                    "cymbals",
                ],
            ),
            (
                "big-band",
                &[
                    "alto-saxophone",
                    "alto-saxophone",
                    "tenor-saxophone",
                    "tenor-saxophone",
                    "baritone-saxophone",
                    "trumpet-b-flat",
                    "trumpet-b-flat",
                    "trumpet-b-flat",
                    "trumpet-b-flat",
                    "trombone",
                    "trombone",
                    "trombone",
                    "bass-trombone",
                    "guitar",
                    "piano",
                    "bass-guitar",
                    "drum-set",
                ],
            ),
            (
                "rock-band",
                &[
                    "voice",
                    "electric-guitar",
                    "electric-guitar",
                    "bass-guitar",
                    "drum-set",
                ],
            ),
        ],
    ),
];

/// In the order of an orchestral score.
pub(crate) const INSTRUMENTS: &[Known] = &[
    Known {
        key: "piccolo",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (-7, -12),
        program: Some(72),
        range: Some((74, 108)),
    },
    Known {
        key: "flute",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(73),
        range: Some((60, 96)),
    },
    Known {
        key: "recorder",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (-7, -12),
        program: Some(74),
        range: Some((72, 98)),
    },
    Known {
        key: "oboe",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(68),
        range: Some((58, 91)),
    },
    Known {
        key: "english-horn",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (4, 7),
        program: Some(69),
        range: Some((52, 81)),
    },
    Known {
        key: "clarinet-e-flat",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (-2, -3),
        program: Some(71),
        range: Some((55, 98)),
    },
    Known {
        key: "clarinet-b-flat",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (1, 2),
        program: Some(71),
        range: Some((50, 94)),
    },
    Known {
        key: "clarinet-a",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (2, 3),
        program: Some(71),
        range: Some((49, 93)),
    },
    Known {
        key: "bass-clarinet",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (8, 14),
        program: Some(71),
        range: Some((38, 77)),
    },
    Known {
        key: "bassoon",
        family: Family::Woodwind,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(70),
        range: Some((34, 75)),
    },
    Known {
        key: "contrabassoon",
        family: Family::Woodwind,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (7, 12),
        program: Some(70),
        range: Some((22, 58)),
    },
    Known {
        key: "soprano-saxophone",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (1, 2),
        program: Some(64),
        range: Some((56, 88)),
    },
    Known {
        key: "alto-saxophone",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (5, 9),
        program: Some(65),
        range: Some((49, 81)),
    },
    Known {
        key: "tenor-saxophone",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (8, 14),
        program: Some(66),
        range: Some((44, 76)),
    },
    Known {
        key: "baritone-saxophone",
        family: Family::Woodwind,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (12, 21),
        program: Some(67),
        range: Some((36, 69)),
    },
    Known {
        key: "horn",
        family: Family::Brass,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (4, 7),
        program: Some(60),
        range: Some((34, 77)),
    },
    Known {
        key: "trumpet-b-flat",
        family: Family::Brass,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (1, 2),
        program: Some(56),
        range: Some((52, 82)),
    },
    Known {
        key: "trumpet-c",
        family: Family::Brass,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(56),
        range: Some((54, 84)),
    },
    Known {
        key: "cornet",
        family: Family::Brass,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (1, 2),
        program: Some(56),
        range: Some((52, 82)),
    },
    Known {
        key: "flugelhorn",
        family: Family::Brass,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (1, 2),
        program: Some(56),
        range: Some((52, 82)),
    },
    Known {
        key: "trombone",
        family: Family::Brass,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(57),
        range: Some((40, 72)),
    },
    Known {
        key: "bass-trombone",
        family: Family::Brass,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(57),
        range: Some((34, 67)),
    },
    Known {
        key: "euphonium",
        family: Family::Brass,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(58),
        range: Some((34, 70)),
    },
    Known {
        key: "tuba",
        family: Family::Brass,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(58),
        range: Some((28, 58)),
    },
    Known {
        key: "timpani",
        family: Family::Percussion,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(47),
        range: Some((40, 57)),
    },
    Known {
        key: "snare-drum",
        family: Family::Percussion,
        clefs: &[Clef::PERCUSSION],
        lines: 1,
        transposition: (0, 0),
        program: None,
        range: None,
    },
    Known {
        key: "bass-drum",
        family: Family::Percussion,
        clefs: &[Clef::PERCUSSION],
        lines: 1,
        transposition: (0, 0),
        program: None,
        range: None,
    },
    Known {
        key: "cymbals",
        family: Family::Percussion,
        clefs: &[Clef::PERCUSSION],
        lines: 1,
        transposition: (0, 0),
        program: None,
        range: None,
    },
    Known {
        key: "triangle",
        family: Family::Percussion,
        clefs: &[Clef::PERCUSSION],
        lines: 1,
        transposition: (0, 0),
        program: None,
        range: None,
    },
    Known {
        key: "drum-set",
        family: Family::Percussion,
        clefs: &[Clef::PERCUSSION],
        lines: 5,
        transposition: (0, 0),
        program: None,
        range: None,
    },
    Known {
        key: "glockenspiel",
        family: Family::Percussion,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (-14, -24),
        program: Some(9),
        range: Some((79, 108)),
    },
    Known {
        key: "xylophone",
        family: Family::Percussion,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (-7, -12),
        program: Some(13),
        range: Some((65, 108)),
    },
    Known {
        key: "vibraphone",
        family: Family::Percussion,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(11),
        range: Some((53, 89)),
    },
    Known {
        key: "marimba",
        family: Family::Percussion,
        clefs: &[Clef::TREBLE, Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(12),
        range: Some((45, 96)),
    },
    Known {
        key: "tubular-bells",
        family: Family::Percussion,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(14),
        range: Some((60, 77)),
    },
    Known {
        key: "piano",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE, Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(0),
        range: Some((21, 108)),
    },
    Known {
        key: "harpsichord",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE, Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(6),
        range: Some((29, 89)),
    },
    Known {
        key: "organ",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE, Clef::BASS, Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(19),
        range: Some((36, 96)),
    },
    Known {
        key: "celesta",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE, Clef::BASS],
        lines: 5,
        transposition: (-7, -12),
        program: Some(8),
        range: Some((60, 108)),
    },
    Known {
        key: "accordion",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE, Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(21),
        range: Some((41, 93)),
    },
    Known {
        key: "harp",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE, Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(46),
        range: Some((23, 103)),
    },
    Known {
        key: "guitar",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (7, 12),
        program: Some(24),
        range: Some((40, 83)),
    },
    Known {
        key: "electric-guitar",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (7, 12),
        program: Some(27),
        range: Some((40, 86)),
    },
    Known {
        key: "bass-guitar",
        family: Family::Keyboard,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (7, 12),
        program: Some(33),
        range: Some((28, 67)),
    },
    Known {
        key: "ukulele",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(24),
        range: Some((60, 81)),
    },
    Known {
        key: "mandolin",
        family: Family::Keyboard,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(25),
        range: Some((55, 88)),
    },
    Known {
        key: "voice",
        family: Family::Voice,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(52),
        range: Some((57, 81)),
    },
    Known {
        key: "soprano",
        family: Family::Voice,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(52),
        range: Some((60, 84)),
    },
    Known {
        key: "mezzo-soprano",
        family: Family::Voice,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(52),
        range: Some((57, 81)),
    },
    Known {
        key: "alto",
        family: Family::Voice,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(52),
        range: Some((53, 77)),
    },
    Known {
        key: "tenor",
        family: Family::Voice,
        clefs: &[TENOR_VOICE],
        lines: 5,
        transposition: (0, 0),
        program: Some(52),
        range: Some((48, 72)),
    },
    Known {
        key: "baritone",
        family: Family::Voice,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(52),
        range: Some((43, 67)),
    },
    Known {
        key: "bass",
        family: Family::Voice,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(52),
        range: Some((40, 64)),
    },
    Known {
        key: "violin",
        family: Family::Strings,
        clefs: &[Clef::TREBLE],
        lines: 5,
        transposition: (0, 0),
        program: Some(40),
        range: Some((55, 103)),
    },
    Known {
        key: "viola",
        family: Family::Strings,
        clefs: &[Clef::ALTO],
        lines: 5,
        transposition: (0, 0),
        program: Some(41),
        range: Some((48, 91)),
    },
    Known {
        key: "cello",
        family: Family::Strings,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (0, 0),
        program: Some(42),
        range: Some((36, 76)),
    },
    Known {
        key: "double-bass",
        family: Family::Strings,
        clefs: &[Clef::BASS],
        lines: 5,
        transposition: (7, 12),
        program: Some(43),
        range: Some((28, 67)),
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use melodia_model::Document;

    #[test]
    fn everything_is_known_and_named() {
        for language in ["en", "fr"] {
            let text = Text::new(&[language.to_owned()]);
            for known in INSTRUMENTS {
                for name in [known.name(&text), known.for_score(&text, None).short_name] {
                    assert!(!name.contains("instrument-"), "{name} in {language}");
                }
            }
            for (heading, ensembles) in ENSEMBLES {
                assert_ne!(text.get(heading), *heading);
                for (name, keys) in *ensembles {
                    let name = format!("ensemble-{name}");
                    assert_ne!(text.get(&name), name);
                    assert!(keys.iter().all(|key| find(key).is_some()), "{name}");
                }
            }
        }
    }

    #[test]
    fn instruments_from_elsewhere_are_known() {
        let text = Text::new(&["fr".to_owned()]);
        let guessed = |name: &str, sound| {
            let mut document = Document::with_instrument(name, &[Clef::TREBLE], 1);
            let instrument = &mut document.pieces[0].instruments[0];
            instrument.sound = sound;
            guess(&text, instrument).map(|known| known.key)
        };
        assert_eq!(guessed("Violin 2", Sound::Unset), Some("violin"));
        assert_eq!(guessed(" flûte ", Sound::Unset), Some("flute"));
        assert_eq!(guessed("Alto", Sound::Program(41)), Some("viola"));
        assert_eq!(guessed("Alto", Sound::Program(52)), Some("alto"));
        assert_eq!(guessed("Solo", Sound::Program(68)), Some("oboe"));
        assert_eq!(guessed("Solo", Sound::Unset), None);
        assert_eq!(guessed("", Sound::Percussion), None);
    }

    #[test]
    fn instruments_stay_with_their_family() {
        assert!(INSTRUMENTS.is_sorted_by_key(|known| known.family));
    }

    #[test]
    fn only_several_of_a_kind_are_numbered() {
        let all = ["violin", "violin", "viola"].map(|key| find(key).expect("known"));
        assert_eq!(numbers(&all), [Some(1), Some(2), None]);
    }
}

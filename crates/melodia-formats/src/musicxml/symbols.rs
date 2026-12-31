//! The names of music symbols, by which MusicXML has them in texts.
//!
//! These are the ones that texts in scores use, from the SMuFL standard.

/// The name of a symbol, by its SMuFL code point.
pub(super) fn symbol_name(symbol: char) -> Option<&'static str> {
    let found = SYMBOLS.binary_search_by_key(&symbol, |&(code, _)| code);
    found.ok().map(|index| SYMBOLS[index].1)
}

/// The SMuFL code point of a symbol, by its name.
pub(super) fn symbol(name: &str) -> Option<char> {
    let mut symbols = SYMBOLS.iter();
    symbols
        .find(|(_, known)| *known == name)
        .map(|&(code, _)| code)
}

/// In order of their code points.
const SYMBOLS: [(char, &str); 80] = [
    ('\u{E047}', "segno"),
    ('\u{E048}', "coda"),
    ('\u{E094}', "timeSigParensLeft"),
    ('\u{E095}', "timeSigParensRight"),
    ('\u{E0F5}', "noteheadParenthesisLeft"),
    ('\u{E0F6}', "noteheadParenthesisRight"),
    ('\u{E1D2}', "noteWhole"),
    ('\u{E1D3}', "noteHalfUp"),
    ('\u{E1D4}', "noteHalfDown"),
    ('\u{E1D5}', "noteQuarterUp"),
    ('\u{E1D6}', "noteQuarterDown"),
    ('\u{E1D7}', "note8thUp"),
    ('\u{E1D8}', "note8thDown"),
    ('\u{E1D9}', "note16thUp"),
    ('\u{E1DA}', "note16thDown"),
    ('\u{E1E7}', "augmentationDot"),
    ('\u{E260}', "accidentalFlat"),
    ('\u{E261}', "accidentalNatural"),
    ('\u{E262}', "accidentalSharp"),
    ('\u{E263}', "accidentalDoubleSharp"),
    ('\u{E264}', "accidentalDoubleFlat"),
    ('\u{E4C0}', "fermataAbove"),
    ('\u{E4C1}', "fermataBelow"),
    ('\u{E4CE}', "breathMarkComma"),
    ('\u{E4D1}', "caesura"),
    ('\u{E520}', "dynamicPiano"),
    ('\u{E521}', "dynamicMezzo"),
    ('\u{E522}', "dynamicForte"),
    ('\u{E523}', "dynamicRinforzando"),
    ('\u{E524}', "dynamicSforzando"),
    ('\u{E525}', "dynamicZ"),
    ('\u{E526}', "dynamicNiente"),
    ('\u{E527}', "dynamicPPPPPP"),
    ('\u{E528}', "dynamicPPPPP"),
    ('\u{E529}', "dynamicPPPP"),
    ('\u{E52A}', "dynamicPPP"),
    ('\u{E52B}', "dynamicPP"),
    ('\u{E52C}', "dynamicMP"),
    ('\u{E52D}', "dynamicMF"),
    ('\u{E52E}', "dynamicPF"),
    ('\u{E52F}', "dynamicFF"),
    ('\u{E530}', "dynamicFFF"),
    ('\u{E531}', "dynamicFFFF"),
    ('\u{E532}', "dynamicFFFFF"),
    ('\u{E533}', "dynamicFFFFFF"),
    ('\u{E534}', "dynamicFortePiano"),
    ('\u{E535}', "dynamicForzando"),
    ('\u{E536}', "dynamicSforzando1"),
    ('\u{E537}', "dynamicSforzandoPiano"),
    ('\u{E538}', "dynamicSforzandoPianissimo"),
    ('\u{E539}', "dynamicSforzato"),
    ('\u{E53A}', "dynamicSforzatoPiano"),
    ('\u{E53B}', "dynamicSforzatoFF"),
    ('\u{E53C}', "dynamicRinforzando1"),
    ('\u{E53D}', "dynamicRinforzando2"),
    ('\u{E566}', "ornamentTrill"),
    ('\u{E567}', "ornamentTurn"),
    ('\u{E56D}', "ornamentMordent"),
    ('\u{E5E5}', "brassMuteClosed"),
    ('\u{E5E6}', "brassMuteHalfClosed"),
    ('\u{E5E7}', "brassMuteOpen"),
    ('\u{E610}', "stringsDownBow"),
    ('\u{E612}', "stringsUpBow"),
    ('\u{E614}', "stringsHarmonic"),
    ('\u{E650}', "keyboardPedalPed"),
    ('\u{E655}', "keyboardPedalUp"),
    ('\u{E656}', "keyboardPedalHalf"),
    ('\u{ECA0}', "metNoteDoubleWhole"),
    ('\u{ECA2}', "metNoteWhole"),
    ('\u{ECA3}', "metNoteHalfUp"),
    ('\u{ECA4}', "metNoteHalfDown"),
    ('\u{ECA5}', "metNoteQuarterUp"),
    ('\u{ECA6}', "metNoteQuarterDown"),
    ('\u{ECA7}', "metNote8thUp"),
    ('\u{ECA8}', "metNote8thDown"),
    ('\u{ECA9}', "metNote16thUp"),
    ('\u{ECAA}', "metNote16thDown"),
    ('\u{ECAB}', "metNote32ndUp"),
    ('\u{ECAC}', "metNote32ndDown"),
    ('\u{ECB7}', "metAugmentationDot"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_found_both_ways() {
        assert!(SYMBOLS.is_sorted_by_key(|&(code, _)| code));
        assert_eq!(symbol_name('\u{E520}'), Some("dynamicPiano"));
        assert_eq!(symbol("dynamicPiano"), Some('\u{E520}'));
        assert_eq!(symbol_name('p'), None);
    }
}

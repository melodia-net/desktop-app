//! Code points of the music symbols that Melodia draws.
//!
//! The names are those of the SMuFL standard.
#![allow(missing_docs, reason = "SMuFL describes each symbol")]

macro_rules! symbols {
    ($($name:ident = $code:literal;)*) => {
        $(pub const $name: char = $code;)*

        #[cfg(test)]
        pub(crate) const ALL: &[(&str, char)] = &[$((stringify!($name), $name)),*];
    };
}

symbols! {
    BRACE = '\u{E000}';
    BRACKET_TOP = '\u{E003}';
    BRACKET_BOTTOM = '\u{E004}';
    REPEAT_DOT = '\u{E044}';
    SEGNO = '\u{E047}';
    CODA = '\u{E048}';
    G_CLEF = '\u{E050}';
    G_CLEF_15MB = '\u{E051}';
    G_CLEF_8VB = '\u{E052}';
    G_CLEF_8VA = '\u{E053}';
    G_CLEF_15MA = '\u{E054}';
    C_CLEF = '\u{E05C}';
    F_CLEF = '\u{E062}';
    F_CLEF_15MB = '\u{E063}';
    F_CLEF_8VB = '\u{E064}';
    F_CLEF_8VA = '\u{E065}';
    F_CLEF_15MA = '\u{E066}';
    UNPITCHED_CLEF = '\u{E069}';
    TAB_CLEF = '\u{E06D}';
    TIME_0 = '\u{E080}';
    TIME_COMMON = '\u{E08A}';
    TIME_CUT = '\u{E08B}';
    TIME_PLUS = '\u{E08C}';
    NOTEHEAD_DOUBLE_WHOLE = '\u{E0A0}';
    NOTEHEAD_WHOLE = '\u{E0A2}';
    NOTEHEAD_HALF = '\u{E0A3}';
    NOTEHEAD_BLACK = '\u{E0A4}';
    NOTEHEAD_X_WHOLE = '\u{E0A7}';
    NOTEHEAD_X_HALF = '\u{E0A8}';
    NOTEHEAD_X_BLACK = '\u{E0A9}';
    NOTEHEAD_TRIANGLE_WHOLE = '\u{E0BB}';
    NOTEHEAD_TRIANGLE_HALF = '\u{E0BD}';
    NOTEHEAD_TRIANGLE_BLACK = '\u{E0BE}';
    NOTEHEAD_DIAMOND_WHOLE = '\u{E0D8}';
    NOTEHEAD_DIAMOND_HALF = '\u{E0D9}';
    NOTEHEAD_DIAMOND_BLACK = '\u{E0DB}';
    NOTEHEAD_SLASH = '\u{E101}';
    NOTEHEAD_SLASH_WHOLE = '\u{E102}';
    NOTEHEAD_SLASH_HALF = '\u{E103}';
    REPEAT_1_BAR = '\u{E500}';
    REPEAT_2_BARS = '\u{E501}';
    MET_NOTE_WHOLE = '\u{ECA2}';
    MET_NOTE_HALF = '\u{ECA3}';
    MET_NOTE_QUARTER = '\u{ECA5}';
    MET_NOTE_8TH = '\u{ECA7}';
    MET_NOTE_16TH = '\u{ECA9}';
    MET_AUGMENTATION_DOT = '\u{ECB7}';
    AUGMENTATION_DOT = '\u{E1E7}';
    TREMOLO_1 = '\u{E220}';
    FLAG_8TH_UP = '\u{E240}';
    FLAG_8TH_DOWN = '\u{E241}';
    ACCIDENTAL_FLAT = '\u{E260}';
    ACCIDENTAL_NATURAL = '\u{E261}';
    ACCIDENTAL_SHARP = '\u{E262}';
    ACCIDENTAL_DOUBLE_SHARP = '\u{E263}';
    ACCIDENTAL_DOUBLE_FLAT = '\u{E264}';
    ACCIDENTAL_PAREN_LEFT = '\u{E26A}';
    ACCIDENTAL_PAREN_RIGHT = '\u{E26B}';
    ACCIDENTAL_QUARTER_FLAT = '\u{E280}';
    ACCIDENTAL_THREE_QUARTER_FLAT = '\u{E281}';
    ACCIDENTAL_QUARTER_SHARP = '\u{E282}';
    ACCIDENTAL_THREE_QUARTER_SHARP = '\u{E283}';
    ACCENT_ABOVE = '\u{E4A0}';
    ACCENT_BELOW = '\u{E4A1}';
    STACCATO_ABOVE = '\u{E4A2}';
    STACCATO_BELOW = '\u{E4A3}';
    TENUTO_ABOVE = '\u{E4A4}';
    TENUTO_BELOW = '\u{E4A5}';
    STACCATISSIMO_ABOVE = '\u{E4A6}';
    STACCATISSIMO_BELOW = '\u{E4A7}';
    MARCATO_ABOVE = '\u{E4AC}';
    MARCATO_BELOW = '\u{E4AD}';
    PORTATO_ABOVE = '\u{E4B2}';
    PORTATO_BELOW = '\u{E4B3}';
    FERMATA_ABOVE = '\u{E4C0}';
    FERMATA_BELOW = '\u{E4C1}';
    FERMATA_SHORT_ABOVE = '\u{E4C4}';
    FERMATA_SHORT_BELOW = '\u{E4C5}';
    FERMATA_LONG_ABOVE = '\u{E4C6}';
    FERMATA_LONG_BELOW = '\u{E4C7}';
    BREATH_MARK = '\u{E4CE}';
    CAESURA = '\u{E4D1}';
    REST_LONGA = '\u{E4E1}';
    REST_DOUBLE_WHOLE = '\u{E4E2}';
    REST_WHOLE = '\u{E4E3}';
    REST_HALF = '\u{E4E4}';
    REST_QUARTER = '\u{E4E5}';
    REST_8TH = '\u{E4E6}';
    OTTAVA = '\u{E510}';
    OTTAVA_ALTA = '\u{E511}';
    OTTAVA_BASSA = '\u{E51C}';
    QUINDICESIMA_ALTA = '\u{E515}';
    QUINDICESIMA_BASSA = '\u{E51D}';
    DYNAMIC_PIANO = '\u{E520}';
    DYNAMIC_FORTE = '\u{E522}';
    DYNAMIC_NIENTE = '\u{E526}';
    DYNAMIC_PPP = '\u{E52A}';
    DYNAMIC_PP = '\u{E52B}';
    DYNAMIC_MP = '\u{E52C}';
    DYNAMIC_MF = '\u{E52D}';
    DYNAMIC_FF = '\u{E52F}';
    DYNAMIC_FFF = '\u{E530}';
    DYNAMIC_FP = '\u{E534}';
    DYNAMIC_FZ = '\u{E535}';
    DYNAMIC_SF = '\u{E536}';
    DYNAMIC_SFP = '\u{E537}';
    DYNAMIC_SFPP = '\u{E538}';
    DYNAMIC_SFZ = '\u{E539}';
    DYNAMIC_SFFZ = '\u{E53B}';
    DYNAMIC_RF = '\u{E53C}';
    DYNAMIC_RFZ = '\u{E53D}';
    TRILL = '\u{E566}';
    TURN = '\u{E567}';
    TURN_INVERTED = '\u{E568}';
    SHORT_TRILL = '\u{E56C}';
    MORDENT = '\u{E56D}';
    UP_BOW = '\u{E612}';
    DOWN_BOW = '\u{E610}';
    HARMONIC = '\u{E614}';
    PLUCKED_LEFT_HAND = '\u{E633}';
    PEDAL = '\u{E650}';
    PEDAL_UP = '\u{E655}';
    TUPLET_0 = '\u{E880}';
    TUPLET_COLON = '\u{E88A}';
    WIGGLE_TRILL = '\u{EAA4}';
    WIGGLE_ARPEGGIO_UP = '\u{EAA9}';
    ARROWHEAD_UP = '\u{EB78}';
    ARROWHEAD_DOWN = '\u{EB7C}';
    CHORD_FLAT = '\u{ED60}';
    CHORD_SHARP = '\u{ED62}';
    CHORD_DOUBLE_SHARP = '\u{ED63}';
    CHORD_DOUBLE_FLAT = '\u{ED64}';
}

/// The nth symbol of a family that follows its first one, such as a digit.
#[must_use]
pub fn nth(first: char, index: u32) -> char {
    char::from_u32(first as u32 + index).unwrap_or(first)
}

/// Whether a character is a music symbol instead of a letter.
#[must_use]
pub const fn is_symbol(c: char) -> bool {
    matches!(c, '\u{E000}'..='\u{F8FF}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Font, FontId};

    #[test]
    fn bravura_has_every_symbol() {
        let bravura = Font::get(FontId::Bravura);
        for &(name, symbol) in ALL {
            assert!(bravura.glyph(symbol).is_some(), "{name}");
        }
    }
}

//! What the symbols of a music font mean, by their SMuFL names.

use melodia_model::{
    ArpeggioDirection, ArticulationKind, Duration, Dynamic, FermataLength, NoteHead, NoteValue,
    Tuplet, TupletBracket, TupletNumber,
};

use crate::exchange::Symbol;

/// What an articulation in Finale is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    /// One mark, or two that share a symbol.
    Articulations(Vec<ArticulationKind>),
    /// Strokes through the stem.
    Tremolo(u8),
}

pub(super) fn mark(symbol: &Symbol) -> Option<Mark> {
    use ArticulationKind as Kind;
    if symbol.glyph.is_empty() {
        // Fingerings are often plain digits in a text font.
        let character = char::from_u32(symbol.char)?;
        let fingering = character.is_ascii_digit().then(|| character.to_string())?;
        return Some(Mark::Articulations(vec![Kind::Fingering(fingering)]));
    }
    let name = symbol.glyph.as_str();
    let bare = name
        .strip_suffix("Above")
        .or_else(|| name.strip_suffix("Below"))
        .unwrap_or(name);
    let single = match bare {
        "articStaccato" | "augmentationDot" | "repeatDot" => Kind::Staccato,
        "articStaccatissimo" | "articStaccatissimoWedge" | "articStaccatissimoStroke" => {
            Kind::Staccatissimo
        }
        "articTenuto" => Kind::Tenuto,
        "articAccent" => Kind::Accent,
        "articMarcato" => Kind::Marcato,
        "articTenutoStaccato" => Kind::Portato,
        "articAccentStaccato" => return pair(Kind::Accent, Kind::Staccato),
        "articMarcatoStaccato" => return pair(Kind::Marcato, Kind::Staccato),
        "articMarcatoTenuto" => return pair(Kind::Marcato, Kind::Tenuto),
        "articTenutoAccent" => return pair(Kind::Accent, Kind::Tenuto),
        "fermata" => Kind::Fermata(FermataLength::Normal),
        "fermataShort" | "fermataVeryShort" => Kind::Fermata(FermataLength::Short),
        "fermataLong" | "fermataVeryLong" => Kind::Fermata(FermataLength::Long),
        "ornamentTrill" => Kind::Trill,
        "ornamentShortTrill" => Kind::ShortTrill,
        "ornamentMordent" => Kind::Mordent,
        "ornamentTurn" => Kind::Turn,
        "ornamentTurnInverted" | "ornamentTurnSlash" => Kind::InvertedTurn,
        "arpeggioVerticalSegment" | "arpeggiato" => Kind::Arpeggio(ArpeggioDirection::Unmarked),
        "arpeggiatoUp" | "wiggleArpeggiatoUp" => Kind::Arpeggio(ArpeggioDirection::Up),
        "arpeggiatoDown" | "wiggleArpeggiatoDown" => Kind::Arpeggio(ArpeggioDirection::Down),
        "stringsUpBow" | "stringsUpBowTurned" => Kind::UpBow,
        "stringsDownBow" | "stringsDownBowTurned" => Kind::DownBow,
        "stringsHarmonic" => Kind::Harmonic,
        "pluckedLeftHandPizzicato" | "brassMuteClosed" => Kind::Plus,
        _ if name.starts_with("breathMark") => Kind::BreathMark,
        _ if name.starts_with("caesura") => Kind::Caesura,
        _ => {
            if let Some(strokes) = name.strip_prefix("tremolo") {
                return strokes.parse().ok().map(Mark::Tremolo);
            }
            let digit = name.strip_prefix("fingering");
            match digit.filter(|digit| digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit()) {
                Some(digit) => Kind::Fingering(digit.to_owned()),
                None => Kind::Symbol(char::from_u32(symbol.code).filter(|&code| code != '\0')?),
            }
        }
    };
    Some(Mark::Articulations(vec![single]))
}

#[expect(clippy::unnecessary_wraps, reason = "it ends a function that can fail")]
fn pair(first: ArticulationKind, second: ArticulationKind) -> Option<Mark> {
    // From the nearest to the note outwards.
    Some(Mark::Articulations(vec![second, first]))
}

pub(super) fn note_head(symbol: &Symbol) -> Option<NoteHead> {
    let name = symbol.glyph.as_str();
    let is = |part: &str| name.contains(part);
    match name {
        "noteheadBlack" | "noteheadHalf" | "noteheadWhole" | "noteheadDoubleWhole" => {
            Some(NoteHead::Normal)
        }
        // An empty place in the font is how Finale hides a notehead.
        "" => char::from_u32(symbol.char)
            .filter(|character| character.is_whitespace())
            .map(|_| NoteHead::Hidden),
        _ if is("noteheadX") || is("noteheadPlus") => Some(NoteHead::Cross),
        _ if is("noteheadDiamond") => Some(NoteHead::Diamond),
        _ if is("noteheadTriangle") => Some(NoteHead::Triangle),
        _ if is("noteheadSlash") || is("noteheadSlashed") => Some(NoteHead::Slash),
        _ => None,
    }
}

/// The letters of a dynamic, as far as a symbol is one.
pub(super) fn dynamic_letters(glyph: &str) -> Option<String> {
    Some(match glyph.strip_prefix("dynamic")? {
        "Piano" => "p".to_owned(),
        "Mezzo" => "m".to_owned(),
        "Forte" => "f".to_owned(),
        "Rinforzando" => "r".to_owned(),
        "Sforzando" => "s".to_owned(),
        "Z" => "z".to_owned(),
        "Niente" => "n".to_owned(),
        "FortePiano" => "fp".to_owned(),
        "Forzando" => "fz".to_owned(),
        "Sforzando1" => "sf".to_owned(),
        "SforzandoPiano" => "sfp".to_owned(),
        "SforzandoPianissimo" => "sfpp".to_owned(),
        "Sforzato" => "sfz".to_owned(),
        "SforzatoFF" => "sffz".to_owned(),
        "Rinforzando1" => "rf".to_owned(),
        "Rinforzando2" => "rfz".to_owned(),
        // "PP" to "PPPPPP", "MP", "MF" and "FF" to "FFFFFF".
        letters if letters.len() > 1 && letters.chars().all(|c| "PMF".contains(c)) => {
            letters.to_lowercase()
        }
        _ => return None,
    })
}

pub(super) fn dynamic(letters: &str) -> Option<Dynamic> {
    use Dynamic as D;
    Some(match letters {
        "n" => D::Niente,
        "pppppp" => D::Pppppp,
        "ppppp" => D::Ppppp,
        "pppp" => D::Pppp,
        "ppp" => D::Ppp,
        "pp" => D::Pp,
        "p" => D::P,
        "mp" => D::Mp,
        "mf" => D::Mf,
        "f" => D::F,
        "ff" => D::Ff,
        "fff" => D::Fff,
        "ffff" => D::Ffff,
        "fffff" => D::Fffff,
        "ffffff" => D::Ffffff,
        "fp" => D::Fp,
        "fz" => D::Fz,
        "sf" => D::Sf,
        "sfz" => D::Sfz,
        "sffz" => D::Sffz,
        "sfp" => D::Sfp,
        "sfpp" => D::Sfpp,
        "rf" => D::Rf,
        "rfz" => D::Rfz,
        _ => return None,
    })
}

/// The note value of a small note in a metronome mark.
pub(super) fn metronome_note(glyph: &str) -> Option<NoteValue> {
    let name = glyph
        .strip_prefix("metNote")
        .or_else(|| glyph.strip_prefix("note"))?;
    Some(match name.trim_end_matches("Up").trim_end_matches("Down") {
        "DoubleWhole" | "DoubleWholeSquare" => NoteValue::Breve,
        "Whole" => NoteValue::Whole,
        "Half" => NoteValue::Half,
        "Quarter" => NoteValue::Quarter,
        "8th" => NoteValue::Eighth,
        "16th" => NoteValue::N16th,
        "32nd" => NoteValue::N32nd,
        "64th" => NoteValue::N64th,
        _ => return None,
    })
}

/// The written value of a length in 1/4096 of a whole note, and whether it is
/// exact.
pub(super) fn duration(edu: i64) -> (Duration, bool) {
    let length = melodia_model::Fraction::new(edu.max(0), super::EDU_PER_WHOLE);
    if let Some(duration) = Duration::from_length(length) {
        return (duration, true);
    }
    let values = NoteValue::ALL.into_iter().rev();
    let nearest = values
        .filter(|value| value.length() <= length)
        .max()
        .unwrap_or(NoteValue::N4096th);
    (nearest.into(), false)
}

/// An odd duration, such as Finale's rounded triplets in notes that are only
/// played: the next longer value, and a hidden tuplet that makes it last
/// exactly as long as in Finale.
pub(super) fn squeezed(edu: i64) -> Option<(Duration, Tuplet)> {
    let length = melodia_model::Fraction::new(edu, super::EDU_PER_WHOLE);
    let written = NoteValue::ALL
        .into_iter()
        .find(|value| value.length() > length)?;
    let count = u16::try_from(edu).ok().filter(|&count| count > 0)?;
    let tuplet = Tuplet {
        normal_unit: NoteValue::N4096th.into(),
        number: TupletNumber::Hidden,
        bracket: TupletBracket::Hidden,
        ..Tuplet::new(1, count, written)
    };
    Some((written.into(), tuplet))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn symbol(glyph: &str, code: u32) -> Symbol {
        Symbol {
            char: u32::from('1'),
            glyph: glyph.to_owned(),
            code,
            ..Symbol::default()
        }
    }

    #[test]
    fn marks_are_known_by_their_symbols() {
        use ArticulationKind as Kind;
        let kinds = |glyph, code| match mark(&symbol(glyph, code)) {
            Some(Mark::Articulations(kinds)) => kinds,
            other => panic!("{other:?}"),
        };
        assert_eq!(kinds("articAccentBelow", 1), [Kind::Accent]);
        assert_eq!(
            kinds("articAccentStaccatoAbove", 1),
            [Kind::Staccato, Kind::Accent]
        );
        assert_eq!(kinds("", 0), [Kind::Fingering("1".to_owned())]);
        assert_eq!(kinds("fingering3", 1), [Kind::Fingering("3".to_owned())]);
        assert_eq!(kinds("brassScoop", 0xE5D0), [Kind::Symbol('\u{E5D0}')]);
        assert_eq!(mark(&symbol("tremolo3", 1)), Some(Mark::Tremolo(3)));
        assert_eq!(mark(&symbol("someUnknownGlyph", 0)), None);
    }

    #[test]
    fn dynamics_are_known_by_their_letters() {
        let read = |glyphs: &[&str]| {
            let letters: Option<String> =
                glyphs.iter().map(|glyph| dynamic_letters(glyph)).collect();
            dynamic(&letters?)
        };
        assert_eq!(read(&["dynamicMF"]), Some(Dynamic::Mf));
        assert_eq!(
            read(&["dynamicSforzando", "dynamicForte", "dynamicZ"]),
            Some(Dynamic::Sfz)
        );
        assert_eq!(read(&["dynamicPiano"; 3]), Some(Dynamic::Ppp));
        assert_eq!(read(&["dynamicCrescendoHairpin"]), None);
    }

    #[test]
    fn odd_note_values_become_the_nearest_one() {
        assert_eq!(
            duration(1536),
            (Duration::dotted(NoteValue::Quarter, 1), true)
        );
        assert_eq!(duration(1025), (NoteValue::Quarter.into(), false));
        assert_eq!(duration(-5), (NoteValue::N4096th.into(), false));
    }
}

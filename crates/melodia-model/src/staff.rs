use serde::{Deserialize, Serialize};

use crate::{
    Fraction, GroupId, InstrumentId, Interval, MeasureId, StaffId, StaffStyleId, Text, is_default,
};

/// An instrument or voice, with one staff or more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instrument {
    /// Its identity.
    pub id: InstrumentId,
    /// The name before the first system.
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: Text,
    /// The name before later systems.
    #[serde(default, skip_serializing_if = "is_default")]
    pub short_name: Text,
    /// From the sounding to the written pitch: a whole tone up for a B flat
    /// clarinet, an octave up for a guitar.
    #[serde(default, skip_serializing_if = "is_default")]
    pub transposition: Interval,
    /// What it sounds like.
    #[serde(default, skip_serializing_if = "is_default")]
    pub sound: Sound,
    /// How it is mixed with the others.
    #[serde(default, skip_serializing_if = "is_default")]
    pub mix: Mix,
    /// Its staves, from top to bottom. They are next to each other in
    /// [`Piece::staves`](crate::Piece::staves).
    #[serde(default, skip_serializing_if = "is_default")]
    pub staves: Vec<StaffId>,
}

/// The sound of an instrument.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    /// A General MIDI program, counted from 0. Program 0 is a grand piano.
    Program(u8),
    /// General MIDI percussion, where each key is another instrument.
    Percussion,
    /// No sound chosen, which plays as a piano.
    #[default]
    Unset,
}

/// How loud an instrument is among the others, and where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mix {
    /// From 0 to 100. [`Self::VOLUME`] is as loud as the music says.
    pub volume: u8,
    /// From -100 at the left to 100 at the right.
    pub pan: i8,
    /// How much the room gives back, from 0 to 100. [`Self::REVERB`] is usual.
    pub reverb: u8,
    /// Whether it stays silent.
    pub muted: bool,
    /// Whether only this one and others like it are heard.
    pub solo: bool,
}

impl Mix {
    /// The usual volume. It leaves room for a soloist.
    pub const VOLUME: u8 = 80;
    /// The usual reverb.
    pub const REVERB: u8 = 50;
}

impl Default for Mix {
    fn default() -> Self {
        Self {
            volume: Self::VOLUME,
            pan: 0,
            reverb: Self::REVERB,
            muted: false,
            solo: false,
        }
    }
}

/// One staff of the score.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Staff {
    /// Its identity.
    pub id: StaffId,
    /// The clef at the start.
    pub clef: Clef,
    /// How it looks and what it shows.
    pub attributes: StaffAttributes,
    /// Where a staff style changes that. Later ones win.
    #[serde(default, skip_serializing_if = "is_default")]
    pub styles: Vec<StyleRegion>,
}

impl Staff {
    /// Creates an ordinary five-line staff.
    #[must_use]
    pub fn new(id: StaffId, clef: Clef) -> Self {
        Self {
            id,
            clef,
            attributes: StaffAttributes::default(),
            styles: Vec::new(),
        }
    }
}

/// How a staff looks and what it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a separate choice in the staff's settings"
)]
pub struct StaffAttributes {
    /// The number of lines. Usually 5.
    pub lines: u8,
    /// Size in percent of the document's staff size.
    pub size: u16,
    /// How the music is written out.
    pub notation: Notation,
    /// Shows clefs.
    pub clefs: bool,
    /// Shows key signatures. Without them every altered note has an accidental.
    pub key_signatures: bool,
    /// Shows time signatures.
    pub time_signatures: bool,
    /// Shows barlines.
    pub barlines: bool,
    /// Shows stems, with their flags and beams.
    pub stems: bool,
    /// Shows rests in empty measures.
    pub rests: bool,
    /// Shows measure numbers, also when it isn't the top staff.
    pub measure_numbers: bool,
    /// Transposes differently from the instrument, as after a change of
    /// instrument.
    pub transposition: Option<Interval>,
}

impl Default for StaffAttributes {
    fn default() -> Self {
        Self {
            lines: 5,
            size: 100,
            notation: Notation::Standard,
            clefs: true,
            key_signatures: true,
            time_signatures: true,
            barlines: true,
            stems: true,
            rests: true,
            measure_numbers: false,
            transposition: None,
        }
    }
}

/// How the music on a staff is written out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notation {
    /// As notes.
    #[default]
    Standard,
    /// As a slash on every beat.
    Slashes,
    /// As the rhythm only, with slashes for noteheads.
    Rhythm,
    /// As the sign that repeats the measure before.
    RepeatOneMeasure,
    /// As the sign that repeats the two measures before.
    RepeatTwoMeasures,
    /// As nothing.
    Blank,
}

/// A named set of staff attributes that can be applied to any region.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaffStyle {
    /// Its identity.
    pub id: StaffStyleId,
    /// Its name in menus.
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    /// What it changes. The rest stays as it is.
    pub changes: StaffAttributeChanges,
}

macro_rules! changes {
    ($($(#[$doc:meta])* $name:ident: $kind:ty,)*) => {
        /// The attributes that a staff style changes.
        #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct StaffAttributeChanges {
            $($(#[$doc])* #[serde(default, skip_serializing_if = "is_default")] pub $name: Option<$kind>,)*
        }

        impl StaffAttributeChanges {
            /// Applies the changes that are set.
            pub fn apply(&self, attributes: &mut StaffAttributes) {
                $(if let Some(value) = self.$name {
                    attributes.$name = value.into();
                })*
            }
        }
    };
}

changes! {
    /// The number of lines.
    lines: u8,
    /// Size in percent.
    size: u16,
    /// How the music is written out.
    notation: Notation,
    /// Shows clefs.
    clefs: bool,
    /// Shows key signatures.
    key_signatures: bool,
    /// Shows time signatures.
    time_signatures: bool,
    /// Shows barlines.
    barlines: bool,
    /// Shows stems, with their flags and beams.
    stems: bool,
    /// Shows rests in empty measures.
    rests: bool,
    /// Shows measure numbers, also when it isn't the top staff.
    measure_numbers: bool,
    /// Transposes differently from the instrument.
    transposition: Interval,
}

/// A region of a staff with a staff style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleRegion {
    /// The style.
    pub style: StaffStyleId,
    /// Where it starts.
    pub start: (MeasureId, Fraction),
    /// Where it ends. This moment is no longer part of it.
    pub end: (MeasureId, Fraction),
}

/// Staves that are joined at the left, or by their barlines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaffGroup {
    /// Its identity.
    pub id: GroupId,
    /// The first staff, at the top.
    pub first: StaffId,
    /// The last staff, at the bottom.
    pub last: StaffId,
    /// What joins them at the left.
    #[serde(default, skip_serializing_if = "is_default")]
    pub symbol: GroupSymbol,
    /// Barlines run through the space between the staves.
    #[serde(default, skip_serializing_if = "is_default")]
    pub joined_barlines: bool,
    /// The name before the first system.
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: Text,
    /// The name before later systems.
    #[serde(default, skip_serializing_if = "is_default")]
    pub short_name: Text,
    /// The first and last measure of the systems that have it, when it is not
    /// there in the whole piece. A system counts by its first measure.
    #[serde(default, skip_serializing_if = "is_default")]
    pub measures: Option<(MeasureId, MeasureId)>,
}

impl StaffGroup {
    /// Creates a group without a name, whose barlines are not joined.
    #[must_use]
    pub fn new(id: GroupId, first: StaffId, last: StaffId, symbol: GroupSymbol) -> Self {
        Self {
            id,
            first,
            last,
            symbol,
            joined_barlines: false,
            name: Text::default(),
            short_name: Text::default(),
            measures: None,
        }
    }
}

/// What joins a group of staves at the left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupSymbol {
    /// Nothing.
    #[default]
    None,
    /// The curly brace of a piano.
    Brace,
    /// The heavy bracket of an orchestral family.
    Bracket,
    /// The thin square line of a subgroup.
    Square,
}

/// A clef: its sign, its line and its octave.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clef {
    /// The sign.
    pub sign: ClefSign,
    /// The line it marks, counted from 1 at the bottom.
    pub line: i8,
    /// Octaves that a small 8 or 15 moves the sound: -1 for a tenor voice.
    pub octave: i8,
}

/// The sign of a clef.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClefSign {
    /// The G clef.
    G,
    /// The F clef.
    F,
    /// The C clef.
    C,
    /// Unpitched percussion.
    Percussion,
    /// Tablature.
    Tab,
}

impl Clef {
    /// The treble clef.
    pub const TREBLE: Self = Self::new(ClefSign::G, 2);
    /// The bass clef.
    pub const BASS: Self = Self::new(ClefSign::F, 4);
    /// The alto clef.
    pub const ALTO: Self = Self::new(ClefSign::C, 3);
    /// The tenor clef.
    pub const TENOR: Self = Self::new(ClefSign::C, 4);
    /// Unpitched percussion.
    pub const PERCUSSION: Self = Self::new(ClefSign::Percussion, 3);

    /// Creates a clef that sounds as written.
    #[must_use]
    pub const fn new(sign: ClefSign, line: i8) -> Self {
        Self {
            sign,
            line,
            octave: 0,
        }
    }

    /// The bottom line of a five-line staff, in steps above C0. It is E4, or
    /// 30, for the treble clef.
    #[must_use]
    pub const fn bottom_line(self) -> i32 {
        let on_line = match self.sign {
            ClefSign::G => 32,
            ClefSign::F => 24,
            ClefSign::C => 28,
            // As in the treble clef.
            ClefSign::Percussion | ClefSign::Tab => return 30,
        };
        on_line + self.octave as i32 * 7 - (self.line as i32 - 1) * 2
    }
}

/// A clef that takes effect within or at the end of a measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClefChange {
    /// Time since the start of the measure. At 0 it is drawn before the barline.
    pub at: Fraction,
    /// The new clef.
    pub clef: Clef,
    /// Not printed, though it still applies.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clefs_place_the_bottom_line() {
        assert_eq!(Clef::TREBLE.bottom_line(), 30); // E4
        assert_eq!(Clef::BASS.bottom_line(), 18); // G2
        assert_eq!(Clef::ALTO.bottom_line(), 24); // F3
        assert_eq!(Clef::TENOR.bottom_line(), 22); // D3
        let tenor_voice = Clef {
            octave: -1,
            ..Clef::TREBLE
        };
        assert_eq!(tenor_voice.bottom_line(), 23); // E3
    }

    #[test]
    fn a_staff_style_changes_only_what_it_sets() {
        let mut attributes = StaffAttributes {
            size: 75,
            ..StaffAttributes::default()
        };
        let style = StaffAttributeChanges {
            notation: Some(Notation::Slashes),
            stems: Some(false),
            ..StaffAttributeChanges::default()
        };
        style.apply(&mut attributes);
        assert_eq!(attributes.notation, Notation::Slashes);
        assert!(!attributes.stems);
        assert_eq!(attributes.size, 75);
        assert!(attributes.clefs);
    }
}

use serde::{Deserialize, Serialize};

use crate::{Length, LyricLine, LyricPlace, PageTextKind, StaffStyle, is_default};

/// The look of a document: fonts, sizes, thicknesses and distances.
///
/// Lengths are at full size, where the space between two staff lines is 24
/// EVPU. They shrink and grow with the staff.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Styles {
    /// The style these come from, when several files share one.
    pub shared: Option<SharedStyle>,
    /// The SMuFL font for all music symbols.
    pub music_font: String,
    /// The font for text that has none of its own.
    pub text_font: String,
    /// The look of each kind of text.
    pub texts: TextStyles,
    /// How lyrics are numbered and placed.
    pub lyrics: LyricStyle,
    /// Thicknesses and distances.
    pub engraving: Engraving,
    /// How far notes are apart.
    pub spacing: Spacing,
    /// Staff styles that can be applied to any region.
    pub staff_styles: Vec<StaffStyle>,
}

/// Says which shared style a document follows.
///
/// The document keeps its own complete copy, so it opens anywhere. When the
/// shared style has a higher revision, the copy can be renewed.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedStyle {
    /// A unique name that never changes.
    #[serde(default, skip_serializing_if = "is_default")]
    pub key: String,
    /// The name that people see.
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    /// Goes up with every change.
    pub revision: u32,
}

/// How lyrics are numbered and placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LyricStyle {
    /// Writes its number before the first word of every verse.
    pub number_verses: bool,
    /// The same for choruses.
    pub number_choruses: bool,
    /// The same for sections.
    pub number_sections: bool,
    /// Where syllables are under their notes.
    pub place: LyricPlace,
    /// Where syllables are that are held by more notes.
    pub held_place: LyricPlace,
    /// How far all lyrics are under their automatic height, or above it when
    /// negative.
    #[serde(skip_serializing_if = "is_default")]
    pub lower: Length,
}

impl Default for LyricStyle {
    fn default() -> Self {
        Self {
            number_verses: false,
            number_choruses: false,
            number_sections: false,
            place: LyricPlace::CENTRED,
            held_place: LyricPlace::LEFT,
            lower: Length::ZERO,
        }
    }
}

impl LyricStyle {
    /// Whether the first word of a line gets its number.
    #[must_use]
    pub const fn numbers(&self, line: LyricLine) -> bool {
        match line {
            LyricLine::Verse(_) => self.number_verses,
            LyricLine::Chorus(_) => self.number_choruses,
            LyricLine::Section(_) => self.number_sections,
        }
    }
}

impl Default for Styles {
    fn default() -> Self {
        Self {
            shared: None,
            music_font: "Bravura".to_owned(),
            text_font: "Libertinus Serif".to_owned(),
            texts: TextStyles::default(),
            lyrics: LyricStyle::default(),
            engraving: Engraving::default(),
            spacing: Spacing::default(),
            staff_styles: Vec::new(),
        }
    }
}

/// How one kind of text looks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextLook {
    /// A font other than the document's.
    #[serde(default, skip_serializing_if = "is_default")]
    pub family: Option<String>,
    /// Size of the letters.
    pub size: Length,
    /// Bold.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bold: bool,
    /// Italic.
    #[serde(default, skip_serializing_if = "is_default")]
    pub italic: bool,
    /// Keeps its size when the staff is smaller or larger.
    #[serde(default, skip_serializing_if = "is_default")]
    pub fixed_size: bool,
}

impl TextLook {
    const fn new(points: i32) -> Self {
        Self {
            family: None,
            // A point is 1/72 inch, which is 4 EVPU.
            size: Length::from_evpu(points * 4),
            bold: false,
            italic: false,
            fixed_size: false,
        }
    }

    fn bold(self) -> Self {
        Self { bold: true, ..self }
    }

    fn italic(self) -> Self {
        Self {
            italic: true,
            ..self
        }
    }

    fn fixed(self) -> Self {
        Self {
            fixed_size: true,
            ..self
        }
    }
}

/// How each kind of text looks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[expect(missing_docs, reason = "each is named after the text it is for")]
pub struct TextStyles {
    pub title: TextLook,
    pub subtitle: TextLook,
    pub composer: TextLook,
    pub lyricist: TextLook,
    pub copyright: TextLook,
    pub page_number: TextLook,
    pub running_head: TextLook,
    pub page_text: TextLook,
    pub instrument_name: TextLook,
    pub measure_number: TextLook,
    pub tempo: TextLook,
    pub expressive: TextLook,
    pub technique: TextLook,
    pub rehearsal_mark: TextLook,
    pub lyrics: TextLook,
    pub chord_symbol: TextLook,
    pub fingering: TextLook,
    pub tuplet: TextLook,
    pub navigation: TextLook,
    pub ending: TextLook,
}

impl Default for TextStyles {
    fn default() -> Self {
        Self {
            title: TextLook::new(22).fixed(),
            subtitle: TextLook::new(14).fixed(),
            composer: TextLook::new(11).fixed(),
            lyricist: TextLook::new(11).fixed(),
            copyright: TextLook::new(8).fixed(),
            page_number: TextLook::new(11).fixed(),
            running_head: TextLook::new(10).fixed(),
            page_text: TextLook::new(11).fixed(),
            instrument_name: TextLook::new(12),
            measure_number: TextLook::new(9).italic(),
            tempo: TextLook::new(14).bold(),
            expressive: TextLook::new(12).italic(),
            technique: TextLook::new(12),
            rehearsal_mark: TextLook::new(16).bold(),
            lyrics: TextLook::new(12),
            chord_symbol: TextLook::new(13),
            fingering: TextLook::new(9),
            tuplet: TextLook::new(10).italic(),
            navigation: TextLook::new(12).italic(),
            ending: TextLook::new(11),
        }
    }
}

impl TextStyles {
    /// The look of a text on the page.
    #[must_use]
    pub const fn page(&self, kind: PageTextKind) -> &TextLook {
        match kind {
            PageTextKind::Title => &self.title,
            PageTextKind::Subtitle => &self.subtitle,
            PageTextKind::Composer => &self.composer,
            PageTextKind::Lyricist => &self.lyricist,
            PageTextKind::Copyright => &self.copyright,
            PageTextKind::PageNumber => &self.page_number,
            PageTextKind::RunningHead => &self.running_head,
            PageTextKind::Other => &self.page_text,
        }
    }
}

/// Thicknesses and distances of everything that is drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[expect(missing_docs, reason = "most names say it all")]
pub struct Engraving {
    pub staff_line: Length,
    pub ledger_line: Length,
    /// How far a ledger line sticks out on each side of the notehead.
    pub ledger_extension: Length,
    pub stem: Length,
    /// The usual length of a stem, from the notehead.
    pub stem_length: Length,
    /// The shortest stem, used for notes far outside the staff.
    pub stem_shortest: Length,
    pub beam: Length,
    /// The white between two beams.
    pub beam_gap: Length,
    /// The most a beam may rise or fall.
    pub beam_max_rise: Length,
    pub thin_barline: Length,
    pub thick_barline: Length,
    /// The white between two lines of a barline.
    pub barline_gap: Length,
    /// The white between a barline and the dots of a repeat.
    pub repeat_dot_gap: Length,
    /// Thickness of a slur in the middle.
    pub slur_middle: Length,
    /// Thickness of a slur at its ends.
    pub slur_end: Length,
    /// Thickness of a tie in the middle.
    pub tie_middle: Length,
    /// Thickness of a tie at its ends.
    pub tie_end: Length,
    pub hairpin: Length,
    /// The opening of a hairpin at its wide end.
    pub hairpin_opening: Length,
    pub tuplet_bracket: Length,
    pub octave_line: Length,
    pub ending_line: Length,
    pub bracket: Length,
    /// The white between an accidental and its notehead.
    pub accidental_gap: Length,
    /// The white between a notehead and its first dot.
    pub dot_gap: Length,
    /// Size of grace notes in percent.
    pub grace_size: u16,
    /// Size of clefs that change within a line, in percent.
    pub small_clef_size: u16,
    /// Distance between the top lines of two staves of one instrument.
    pub staff_distance: Length,
    /// Distance between the top lines of two staves of different instruments.
    pub instrument_distance: Length,
    /// The least white between two systems.
    pub system_gap: Length,
    /// The least white that is kept between things that must not touch.
    pub clearance: Length,
}

impl Default for Engraving {
    fn default() -> Self {
        // Hundredths of a staff space, the unit in which engravers think.
        let spaces = |hundredths| Length::from_evpu(24).scale(hundredths, 100);
        Self {
            staff_line: spaces(11),
            ledger_line: spaces(17),
            ledger_extension: spaces(35),
            stem: spaces(11),
            stem_length: spaces(350),
            stem_shortest: spaces(250),
            beam: spaces(50),
            beam_gap: spaces(25),
            beam_max_rise: spaces(150),
            thin_barline: spaces(14),
            thick_barline: spaces(50),
            barline_gap: spaces(40),
            repeat_dot_gap: spaces(25),
            slur_middle: spaces(28),
            slur_end: spaces(9),
            tie_middle: spaces(21),
            tie_end: spaces(9),
            hairpin: spaces(13),
            hairpin_opening: spaces(150),
            tuplet_bracket: spaces(13),
            octave_line: spaces(13),
            ending_line: spaces(14),
            bracket: spaces(45),
            accidental_gap: spaces(22),
            dot_gap: spaces(45),
            grace_size: 62,
            small_clef_size: 72,
            staff_distance: spaces(950),
            instrument_distance: spaces(1050),
            system_gap: spaces(600),
            clearance: spaces(40),
        }
    }
}

/// How far notes are apart, before a line is stretched to fill the page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Spacing {
    /// Space from a quarter note to the next note.
    pub quarter: Length,
    /// How much more space a note gets that is twice as long, in percent. 200
    /// would be in proportion to the time.
    pub ratio: u16,
    /// The least white between two notes that follow each other.
    pub note_gap: Length,
    /// White after a barline, before the first note.
    pub after_barline: Length,
    /// White before a barline, after the space of the last note.
    pub before_barline: Length,
    /// How full the last line must be, in percent, to be stretched as well.
    pub fill_last_line: u16,
}

impl Default for Spacing {
    fn default() -> Self {
        let spaces = |hundredths| Length::from_evpu(24).scale(hundredths, 100);
        Self {
            quarter: spaces(400),
            ratio: 150,
            note_gap: spaces(35),
            after_barline: spaces(130),
            before_barline: spaces(30),
            fill_last_line: 60,
        }
    }
}

//! What the helper program writes: a Finale score as JSON.
//!
//! `reader/src/score.cpp` writes these same names. Raise [`FORMAT`] in both
//! places when the meaning of something changes.
//!
//! Unless a field says otherwise, distances are in EVPU (1/288 inch) and grow
//! to the right and upwards, times are fractions of a whole note, and staff
//! positions count half spaces upwards from the top line.

use melodia_model::Fraction;
use serde::Deserialize;

/// The version of this exchange format.
pub(crate) const FORMAT: u32 = 1;

/// A moment or length in musical time.
///
/// The limits keep damaged files from overflowing the arithmetic. They are far
/// beyond any music.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(try_from = "[i64; 2]")]
pub(crate) struct Time(pub Fraction);

impl TryFrom<[i64; 2]> for Time {
    type Error = &'static str;

    fn try_from([top, bottom]: [i64; 2]) -> Result<Self, Self::Error> {
        const LIMIT: i64 = 1 << 30;
        if top.abs() > LIMIT || !(1..=LIMIT).contains(&bottom) {
            return Err("musical time out of range");
        }
        Ok(Self(Fraction::new(top, bottom)))
    }
}

/// To the right, then upwards.
pub(crate) type Offset = [i64; 2];

macro_rules! exchange {
    ($($(#[$doc:meta])* struct $name:ident { $($(#[$field_doc:meta])* $field:ident: $kind:ty,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, Default, Deserialize)]
        #[serde(default)]
        pub(crate) struct $name { $($(#[$field_doc])* pub $field: $kind,)* }
    )*};
}

exchange! {
    /// The whole file.
    struct Score {
        format: u32,
        source: Source,
        info: Info,
        options: Options,
        clefs: Vec<Clef>,
        staves: Vec<Staff>,
        /// The staves of each instrument, from top to bottom.
        instruments: Vec<Vec<i64>>,
        staff_styles: Vec<StaffStyle>,
        groups: Vec<Group>,
        measures: Vec<Measure>,
        cells: Vec<Cell>,
        articulations: Vec<Articulation>,
        expressions: Vec<Expression>,
        shapes: Vec<Shape>,
        chords: Vec<Chord>,
        measure_texts: Vec<MeasureText>,
        number_regions: Vec<NumberRegion>,
        parts: Vec<Part>,
        left_out: LeftOut,
        messages: Vec<Message>,
    }
    /// How often the file has something that is nowhere else in this answer.
    struct LeftOut { adjustments: usize, pictures: usize, ossias: usize, }
    /// The programs that made the file.
    struct Source { created: Program, modified: Program, }
    struct Program { version: [i64; 2], year: i64, }
    struct Info {
        title: String,
        subtitle: String,
        composer: String,
        arranger: String,
        lyricist: String,
        copyright: String,
        description: String,
    }
    struct Options {
        music_font: String,
        /// Shows transposing instruments as written instead of as they sound.
        written_pitch: bool,
        facing_pages: bool,
        lines: Lines,
        texts: TextLooks,
    }
    /// The document's thicknesses and distances, in 1/64 EVPU. 0 is not known.
    struct Lines {
        staff_line: i64,
        ledger_line: i64,
        ledger_extension: i64,
        stem: i64,
        stem_length: i64,
        beam: i64,
        /// From the top of one beam to the top of the next.
        beam_step: i64,
        beam_max_rise: i64,
        thin_barline: i64,
        thick_barline: i64,
        barline_gap: i64,
        repeat_dot_gap: i64,
        ending_line: i64,
        /// Between the middle control points of a slur's two edges.
        slur_edges: i64,
        slur_end: i64,
        tie_edges: i64,
        tie_end: i64,
        hairpin: i64,
        hairpin_opening: i64,
        /// Octave lines and other lines.
        shape_line: i64,
        tuplet_bracket: i64,
        accidental_gap: i64,
        dot_gap: i64,
        note_gap: i64,
        after_barline: i64,
        before_barline: i64,
        /// A note of this length, in 1/1024 of a quarter note, ...
        reference_edu: i64,
        /// ... gets this space, ...
        reference_width: i64,
        /// ... and one that is twice as long gets this many percent of it.
        spacing_percent: i64,
        grace_percent: i64,
        small_clef_percent: i64,
    }
    /// The fonts of words, where they are not music fonts.
    struct TextLooks {
        chord: Option<TextLook>,
        ending: Option<TextLook>,
        repeat: Option<TextLook>,
        staff_name: Option<TextLook>,
        lyric: Option<TextLook>,
        tempo: Option<TextLook>,
        expressive: Option<TextLook>,
        technique: Option<TextLook>,
        rehearsal: Option<TextLook>,
    }
    struct TextLook {
        font: String,
        /// In points.
        size: i64,
        bold: bool,
        italic: bool,
        absolute: bool,
    }
    struct Clef {
        kind: String,
        octave: i64,
        blank: bool,
        /// Staff position of middle C.
        middle_c: i64,
        /// Staff position of the clef.
        position: i64,
    }
    struct Staff {
        id: i64,
        name: Vec<Run>,
        /// Finale's automatic number, as in "Violin 1".
        name_number: String,
        name_number_first: bool,
        short_name: Vec<Run>,
        hide_name: bool,
        /// "up" or "down" when all stems go one way.
        stems: Option<String>,
        clef: Option<usize>,
        lines: Option<i64>,
        line_positions: Option<Vec<i64>>,
        transposition: Option<Transposition>,
        notation: Option<String>,
        alternate: Option<String>,
        hide_lines: Option<bool>,
        hide_barlines: Option<bool>,
        hide_clefs: Option<bool>,
        hide_keys: Option<bool>,
        hide_times: Option<bool>,
        hide_rests: Option<bool>,
        hide_measure_numbers: Option<bool>,
        hide_stems: Option<bool>,
        hide_ties: Option<bool>,
        hide_dots: Option<bool>,
        hide_chords: Option<bool>,
        hide_lyrics: Option<bool>,
        blank_measures: Option<bool>,
    }
    /// From the sounding to the written pitch.
    struct Transposition {
        steps: i64,
        /// Semitones added to the major or perfect interval of that many steps.
        alteration: i64,
        /// The clef that is written, when it differs.
        clef: Option<usize>,
    }
    struct StaffStyle {
        staff: i64,
        name: String,
        from_measure: i64,
        from: Time,
        to_measure: i64,
        /// The start of the last entry covered. To the end of the measure when
        /// not set.
        to: Option<Time>,
        staff_name: Option<Vec<Run>>,
        #[serde(flatten)]
        look: Staff,
    }
    struct Group {
        from_staff: i64,
        to_staff: i64,
        from_measure: Option<i64>,
        to_measure: Option<i64>,
        name: Vec<Run>,
        short_name: Vec<Run>,
        bracket: String,
        barlines: String,
        barline: Option<String>,
    }
    struct Key {
        none: bool,
        fifths: Option<i64>,
        /// 0 for major and 1 for minor.
        mode: i64,
    }
    struct Signature { symbol: String, parts: Vec<SignaturePart>, }
    struct SignaturePart {
        beats: Vec<[i64; 2]>,
        /// In 1/1024 of a quarter note.
        units: Vec<i64>,
    }
    struct Measure {
        id: i64,
        /// From barline to barline, without the signatures at its start and
        /// before the system is stretched.
        width: i64,
        /// Empty time at the start, which is how Finale used to write pickups.
        pickup_spacer: Option<Time>,
        key: Key,
        time: Signature,
        /// The time signature that is printed instead.
        shown_time: Option<Signature>,
        show_key: Option<bool>,
        show_time: Option<bool>,
        barline: String,
        left_barline: Option<String>,
        repeat_start: bool,
        repeat_end: bool,
        repeat_times: i64,
        uncounted: bool,
        ending: Option<Ending>,
        jumps: Vec<Jump>,
    }
    struct Ending {
        text: String,
        measures: i64,
        open: bool,
        hidden: bool,
        passes: Vec<i64>,
    }
    struct Jump {
        text: String,
        font: String,
        size: i64,
        glyphs: Option<Vec<(String, u32)>>,
        action: String,
        hidden: bool,
    }
    struct NumberRegion {
        from_measure: i64,
        /// The first measure after it.
        to_measure: i64,
        first_number: i64,
        prefix: String,
        suffix: String,
        /// Counts A, B, C.
        letters: bool,
        hidden: bool,
        at_system_start: bool,
        every: Option<i64>,
        on_top: bool,
        on_bottom: bool,
        /// Not on staves that would show them otherwise.
        only_there: bool,
        /// From the top line of the staff, at the start of the measure.
        offset: Option<Offset>,
        font: String,
        /// In points.
        size: i64,
        bold: bool,
        italic: bool,
        /// The size is as printed, whatever the size of the staff.
        absolute: bool,
    }
    /// One staff in one measure.
    struct Cell {
        staff: i64,
        measure: i64,
        key: Option<Key>,
        time: Option<Signature>,
        clefs: Vec<ClefChange>,
        layers: Vec<Layer>,
    }
    struct ClefChange { clef: usize, at: Time, show: Option<bool>, }
    struct Layer {
        /// From 1 to 4.
        layer: usize,
        entries: Vec<Entry>,
        tuplets: Vec<Tuplet>,
    }
    struct Entry {
        id: i64,
        /// In 1/1024 of a quarter note.
        edu: i64,
        at: Time,
        lasts: Time,
        voice2: bool,
        hidden: bool,
        /// Counts the grace notes before a note, from 1.
        grace: Option<i64>,
        slash: bool,
        dx: i64,
        percent: Option<i64>,
        stem: Option<String>,
        beam_left: bool,
        beam_right: bool,
        /// The first beam that is broken before this entry.
        beam_break: Option<i64>,
        notes: Vec<Note>,
        rest: bool,
        whole_measure: bool,
        rest_position: Option<i64>,
        articulations: Vec<ArticulationUse>,
        lyrics: Vec<Lyric>,
    }
    struct Note {
        id: i64,
        /// Step from C, octave and semitones, as it sounds.
        pitch: [i64; 3],
        /// The same as it is written, when that differs.
        written: Option<[i64; 3]>,
        tie: bool,
        tie_side: Option<String>,
        tie_to_nothing: bool,
        tie_from_nothing: bool,
        accidental: Option<bool>,
        parentheses: bool,
        /// The staff it is drawn on, when that is another one.
        staff: Option<i64>,
        head: Option<Symbol>,
        dx: i64,
        dy: i64,
    }
    /// A character of a music font.
    struct Symbol {
        char: u32,
        font: String,
        /// Its name in SMuFL, the standard for music fonts.
        glyph: String,
        /// Its SMuFL code, when every font has it.
        code: u32,
    }
    struct Tuplet {
        /// The entries it covers, counted from 0.
        first: usize,
        last: usize,
        number: i64,
        number_edu: i64,
        in_place_of: i64,
        in_place_of_edu: i64,
        hidden: bool,
        /// Two notes that alternate quickly.
        tremolo: bool,
        shows: String,
        bracket: String,
        bracket_when: String,
        side: String,
        offset: Option<Offset>,
    }
    struct ArticulationUse {
        def: i64,
        hidden: bool,
        offset: Option<Offset>,
        above: Option<bool>,
        alternate: bool,
    }
    struct Articulation {
        id: i64,
        main: Option<Symbol>,
        alternate: Option<Symbol>,
    }
    struct Lyric {
        kind: String,
        number: i64,
        text: String,
        hyphen_after: bool,
        extends_to: Option<i64>,
        shown_number: String,
        offset: Option<Offset>,
    }
    struct Expression {
        measure: i64,
        /// Zero or less for the top or bottom staff of the system.
        staff: i64,
        at: Time,
        offset: Option<Offset>,
        hidden: bool,
        in_parts: Vec<MarkInPart>,
        /// Shown on several staves by a list.
        staff_list: Option<i64>,
        only_in: Option<String>,
        kind: String,
        text: Vec<Run>,
        horizontal: String,
        vertical: String,
        /// The offset that belongs to the kind of mark.
        default_offset: Offset,
        /// The same from a note, where that reaches further.
        entry_offset: i64,
        enclosure: Option<String>,
        /// The lines of a drawing: both ends and the thickness, in 1/64 EVPU.
        strokes: Vec<[i64; 5]>,
    }
    /// What a linked part changes about a mark.
    struct MarkInPart { part: i64, offset: Offset, hidden: bool, }
    /// A slur, hairpin or other line.
    struct Shape {
        kind: String,
        start: ShapeEnd,
        end: ShapeEnd,
        /// The ends hold on to notes, not to places on the staff.
        on_notes: bool,
        hidden: bool,
        end_hook: bool,
        side: Option<String>,
        curve: Option<[i64; 4]>,
        curve_before_break: Option<[i64; 4]>,
        curve_after_break: Option<[i64; 4]>,
        in_parts: Vec<ShapeInPart>,
        line: Option<CustomLine>,
    }
    /// What a linked part changes about a line. A curve of zeros has the shape
    /// that Finale gives it.
    struct ShapeInPart { part: i64, start: Offset, end: Offset, curve: [i64; 4], }
    struct ShapeEnd {
        staff: i64,
        measure: i64,
        at: Time,
        entry: Option<i64>,
        offset: Option<Offset>,
    }
    struct CustomLine {
        style: String,
        symbol: Option<Symbol>,
        start_text: Vec<Run>,
        continued_text: Vec<Run>,
        end_text: Vec<Run>,
        center_text: Vec<Run>,
        end_hook_64ths: Option<i64>,
    }
    struct Chord {
        staff: i64,
        measure: i64,
        at: Time,
        /// Step from C and semitones, as it sounds.
        root: Option<[i64; 2]>,
        bass: Option<[i64; 2]>,
        suffix: Vec<ChordPart>,
        fretboard: bool,
        offset: Option<Offset>,
    }
    struct ChordPart { sign: String, number: Option<i64>, symbol: Option<Symbol>, }
    struct MeasureText {
        staff: i64,
        measure: i64,
        at: Time,
        offset: Offset,
        hidden: bool,
        text: Vec<Run>,
    }
    /// The score, which is number 0, or a linked part.
    struct Part {
        id: i64,
        name: String,
        /// Whether its pages were ever laid out.
        layout_known: bool,
        staves: Vec<i64>,
        pages: Vec<Page>,
        systems: Vec<System>,
        texts: Vec<PageText>,
        /// Measures with another width than in the score: number and width.
        widths: Vec<[i64; 2]>,
    }
    /// All in 1/64 EVPU, as printed.
    struct Page {
        width: i64,
        height: i64,
        left: i64,
        top: i64,
        right: i64,
        bottom: i64,
        /// The number of its first system.
        first_system: Option<i64>,
    }
    /// Distances are in 1/64 EVPU, as printed.
    struct System {
        id: i64,
        from_measure: i64,
        percent: i64,
        left: i64,
        right: i64,
        /// From the margin, or from the system above, to the top line.
        above: i64,
        /// From the bottom line to where the next system may begin.
        below: i64,
        /// Staff, distance from the top line of the system, and size in percent.
        staves: Vec<[i64; 3]>,
    }
    struct PageText {
        from_page: i64,
        /// All later pages when not set.
        to_page: Option<i64>,
        /// "odd" or "even" when it is not on all of them.
        pages: Option<String>,
        /// The size of the page's contents, which offsets and letters follow.
        percent: Option<i64>,
        horizontal: String,
        offset: Offset,
        right_page_horizontal: Option<String>,
        vertical: String,
        justify: String,
        /// In percent, or nothing where it is a distance.
        line_spacing: i64,
        from_page_edge_x: bool,
        from_page_edge_y: bool,
        hidden: bool,
        text: Vec<Run>,
    }
    /// Text in one font. Automatic values are names between `\x01` and `\x02`.
    struct Run {
        text: String,
        font: String,
        /// In points.
        size: i64,
        bold: bool,
        italic: bool,
        underline: bool,
        /// In EVPU.
        raise: i64,
        /// In thousandths of the size.
        tracking: i64,
        /// The size is as printed, whatever the size of the page or staff.
        absolute: bool,
        hidden: bool,
        /// For a music font, the SMuFL name and code of each character.
        glyphs: Option<Vec<(String, u32)>>,
    }
    struct Message { text: String, }
}

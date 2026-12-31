use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use harfrust::{Buffer, ShapeOptions, ShaperFont};
use kurbo::BezPath;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

/// The fonts that come with Melodia.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[expect(missing_docs, reason = "the names say it all")]
pub enum FontId {
    /// Music symbols, for a page with weight.
    Bravura,
    /// Music symbols as in Finale.
    FinaleMaestro,
    Serif,
    SerifItalic,
    SerifBold,
    SerifBoldItalic,
}

impl FontId {
    /// All fonts.
    pub const ALL: [Self; 6] = [
        Self::Bravura,
        Self::FinaleMaestro,
        Self::Serif,
        Self::SerifItalic,
        Self::SerifBold,
        Self::SerifBoldItalic,
    ];

    /// The music font with a name, or the one that looks most like it.
    #[must_use]
    pub fn music(name: &str) -> Self {
        match name {
            "Finale Maestro" | "Finale Engraver" | "Finale Legacy" => Self::FinaleMaestro,
            _ => Self::Bravura,
        }
    }

    /// The text font in a style.
    #[must_use]
    pub const fn serif(bold: bool, italic: bool) -> Self {
        match (bold, italic) {
            (false, false) => Self::Serif,
            (false, true) => Self::SerifItalic,
            (true, false) => Self::SerifBold,
            (true, true) => Self::SerifBoldItalic,
        }
    }

    const fn data(self) -> &'static [u8] {
        match self {
            Self::Bravura => include_bytes!("../fonts/bravura/Bravura.otf"),
            Self::FinaleMaestro => include_bytes!("../fonts/finale-maestro/FinaleMaestro.otf"),
            Self::Serif => include_bytes!("../fonts/libertinus/LibertinusSerif-Regular.otf"),
            Self::SerifItalic => include_bytes!("../fonts/libertinus/LibertinusSerif-Italic.otf"),
            Self::SerifBold => include_bytes!("../fonts/libertinus/LibertinusSerif-Bold.otf"),
            Self::SerifBoldItalic => {
                include_bytes!("../fonts/libertinus/LibertinusSerif-BoldItalic.otf")
            }
        }
    }
}

/// The number of a glyph in its font.
pub type GlyphId = u16;

/// The box around a glyph, in font units. Upwards is positive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it all")]
pub struct Bounds {
    pub left: i32,
    pub bottom: i32,
    pub right: i32,
    pub top: i32,
}

/// A symbol with its measures, in font units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Glyph {
    /// Its number in the font.
    pub id: GlyphId,
    /// How far the next glyph is.
    pub advance: i32,
    /// The box around it.
    pub bounds: Bounds,
}

/// A glyph of a shaped text, in font units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shaped {
    /// Its number in the font.
    pub id: GlyphId,
    /// Distance from the start of the text.
    pub x: i32,
    /// Distance above the baseline.
    pub y: i32,
    /// Where its character starts in the text, in bytes.
    pub cluster: u32,
}

/// Points on a music symbol where other things attach or fit in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Anchor {
    /// The lower right corner of a stem that goes up from a notehead.
    StemUp,
    /// The upper left corner of a stem that goes down from a notehead.
    StemDown,
    /// Where the free end of a stem meets a flag.
    FlagStem,
    /// The empty corner at the upper right.
    CutOutNE,
    /// The empty corner at the upper left.
    CutOutNW,
    /// The empty corner at the lower right.
    CutOutSE,
    /// The empty corner at the lower left.
    CutOutSW,
    /// The start of the slash through a grace note's flag.
    SlashStart,
    /// The end of the slash through a grace note's flag.
    SlashEnd,
}

/// A font with quick access to its glyphs.
pub struct Font {
    data: &'static [u8],
    shaping: harfrust::Font,
    units_per_em: i32,
    ascent: i32,
    descent: i32,
    glyphs: Mutex<HashMap<char, Option<Glyph>>>,
    bounds: Mutex<HashMap<GlyphId, Bounds>>,
    texts: Mutex<HashMap<String, (Vec<Shaped>, i32)>>,
    anchors: HashMap<(char, Anchor), (i32, i32)>,
}

impl Font {
    /// One of the fonts that come with Melodia.
    #[must_use]
    pub fn get(id: FontId) -> &'static Self {
        static FONTS: [OnceLock<Font>; 6] = [const { OnceLock::new() }; 6];
        FONTS[id as usize].get_or_init(|| Self::load(id))
    }

    fn load(id: FontId) -> Self {
        let data = id.data();
        let font = FontRef::new(data).expect("built-in font");
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        let mut loaded = Self {
            data,
            shaping: harfrust::Font::new(data, 0).expect("built-in font"),
            units_per_em: i32::from(metrics.units_per_em),
            ascent: whole(metrics.ascent),
            descent: -whole(metrics.descent),
            glyphs: Mutex::default(),
            texts: Mutex::default(),
            bounds: Mutex::default(),
            anchors: HashMap::new(),
        };
        loaded.anchors = match id {
            FontId::Bravura => read_anchors(loaded.units_per_em),
            FontId::FinaleMaestro => loaded.find_anchors(),
            _ => HashMap::new(),
        };
        loaded
    }

    /// Finds where stems meet noteheads from the shapes, for a font that does
    /// not tell: at the outermost points on both sides.
    fn find_anchors(&self) -> HashMap<(char, Anchor), (i32, i32)> {
        let mut anchors = HashMap::new();
        for symbol in NOTEHEADS.filter_map(char::from_u32) {
            let Some(glyph) = self.glyph(symbol) else {
                continue;
            };
            let outline = self.outline(glyph.id);
            let ends = outline
                .elements()
                .iter()
                .filter_map(|part| part.end_point());
            let ends: Vec<_> = ends.collect();
            let right = ends.iter().max_by(|a, b| a.x.total_cmp(&b.x));
            let left = ends.iter().min_by(|a, b| a.x.total_cmp(&b.x));
            #[expect(clippy::cast_possible_truncation, reason = "font units are small")]
            let whole = |point: &kurbo::Point| (point.x.round() as i32, point.y.round() as i32);
            if let (Some(left), Some(right)) = (left, right) {
                anchors.insert((symbol, Anchor::StemUp), whole(right));
                anchors.insert((symbol, Anchor::StemDown), whole(left));
            }
        }
        // The slash through a flag is a line of our own, so it can be the same.
        let slashes = read_anchors(self.units_per_em).into_iter();
        anchors
            .extend(slashes.filter(|((_, anchor), _)| {
                matches!(anchor, Anchor::SlashStart | Anchor::SlashEnd)
            }));
        anchors
    }

    /// The font file.
    #[must_use]
    pub const fn data(&self) -> &'static [u8] {
        self.data
    }

    /// Font units in the size of the font. A staff is that high in music fonts.
    #[must_use]
    pub const fn units_per_em(&self) -> i32 {
        self.units_per_em
    }

    /// The height of the letters above the baseline.
    #[must_use]
    pub const fn ascent(&self) -> i32 {
        self.ascent
    }

    /// The depth of the letters below the baseline.
    #[must_use]
    pub const fn descent(&self) -> i32 {
        self.descent
    }

    /// The symbol for a character, if the font has it.
    #[must_use]
    pub fn glyph(&self, symbol: char) -> Option<Glyph> {
        let mut glyphs = self.glyphs.lock().ok()?;
        *glyphs.entry(symbol).or_insert_with(|| {
            let font = self.font();
            let id = font.charmap().map(symbol)?;
            let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
            Some(Glyph {
                id: u16::try_from(id.to_u32()).ok()?,
                advance: whole(metrics.advance_width(id)?),
                bounds: self.bounds(u16::try_from(id.to_u32()).ok()?),
            })
        })
    }

    /// An attachment point of a symbol: its distance to the right and upwards.
    #[must_use]
    pub fn anchor(&self, symbol: char, anchor: Anchor) -> Option<(i32, i32)> {
        self.anchors.get(&(symbol, anchor)).copied()
    }

    /// The outline of a glyph in font units, upwards positive.
    #[must_use]
    pub fn outline(&self, glyph: GlyphId) -> BezPath {
        let mut pen = Pen(BezPath::new());
        if let Some(outline) = self.font().outline_glyphs().get(glyph.into()) {
            let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
            // A glyph that can't be drawn stays empty. Built-in fonts have none.
            let drawn = outline.draw(settings, &mut pen);
            debug_assert!(drawn.is_ok(), "{drawn:?}");
        }
        pen.0
    }

    /// The box around a glyph.
    #[must_use]
    pub fn bounds(&self, glyph: GlyphId) -> Bounds {
        let Ok(mut known) = self.bounds.lock() else {
            return self.measure(glyph);
        };
        *known.entry(glyph).or_insert_with(|| self.measure(glyph))
    }

    fn measure(&self, glyph: GlyphId) -> Bounds {
        let outline = self.outline(glyph);
        if outline.elements().is_empty() {
            return Bounds::default();
        }
        // Only basic arithmetic, so the result is the same everywhere.
        let bounds = kurbo::Shape::bounding_box(&outline);
        #[expect(clippy::cast_possible_truncation, reason = "font units are small")]
        Bounds {
            left: bounds.x0.floor() as i32,
            bottom: bounds.y0.floor() as i32,
            right: bounds.x1.ceil() as i32,
            top: bounds.y1.ceil() as i32,
        }
    }

    /// Turns text into glyphs with kerning and ligatures. Returns them with the
    /// width of the text.
    #[must_use]
    pub fn shape(&self, text: &str) -> (Vec<Shaped>, i32) {
        // Scores say the same again and again: names, numbers, "cresc.".
        let known = |texts: &HashMap<String, _>| texts.get(text).cloned();
        if let Ok(texts) = self.texts.lock()
            && let Some(shaped) = known(&texts)
        {
            return shaped;
        }
        let shaped = self.shape_anew(text);
        if let Ok(mut texts) = self.texts.lock() {
            if texts.len() >= KEPT_TEXTS {
                texts.clear();
            }
            texts.insert(text.to_owned(), shaped.clone());
        }
        shaped
    }

    fn shape_anew(&self, text: &str) -> (Vec<Shaped>, i32) {
        let font = ShaperFont::new(&self.shaping).with_scale(self.units_per_em);
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        if harfrust::shape(&font, &mut buffer, ShapeOptions::default()).is_err() {
            return (Vec::new(), 0);
        }
        let mut x = 0;
        let glyphs = buffer
            .glyph_infos()
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, position)| {
                let shaped = Shaped {
                    id: u16::try_from(info.glyph_id).unwrap_or(0),
                    x: x + position.x_offset,
                    y: position.y_offset,
                    cluster: info.cluster,
                };
                x += position.x_advance;
                shaped
            })
            .collect();
        (glyphs, x)
    }

    fn font(&self) -> FontRef<'static> {
        FontRef::new(self.data).expect("built-in font")
    }
}

/// How many shaped texts a font remembers.
const KEPT_TEXTS: usize = 5000;

/// The noteheads in SMuFL, the standard for music fonts.
const NOTEHEADS: std::ops::RangeInclusive<u32> = 0xE0A0..=0xE0FF;

/// Font files store whole numbers, though the library returns decimals.
#[expect(clippy::cast_possible_truncation, reason = "font units are small")]
fn whole(value: f32) -> i32 {
    value.round() as i32
}

fn read_anchors(units_per_em: i32) -> HashMap<(char, Anchor), (i32, i32)> {
    let table = include_str!("../fonts/bravura/anchors.tsv");
    let rows = table.lines().filter(|line| !line.starts_with('#'));
    rows.filter_map(|row| {
        let mut cells = row.split('\t');
        let symbol = char::from_u32(u32::from_str_radix(cells.next()?, 16).ok()?)?;
        let anchor = match cells.next()? {
            "stemUpSE" => Anchor::StemUp,
            "stemDownNW" => Anchor::StemDown,
            "stemUpNW" | "stemDownSW" => Anchor::FlagStem,
            "cutOutNE" => Anchor::CutOutNE,
            "cutOutNW" => Anchor::CutOutNW,
            "cutOutSE" => Anchor::CutOutSE,
            "cutOutSW" => Anchor::CutOutSW,
            "graceNoteSlashSW" | "graceNoteSlashNW" => Anchor::SlashStart,
            "graceNoteSlashNE" | "graceNoteSlashSE" => Anchor::SlashEnd,
            _ => return None,
        };
        // A staff space is a quarter of the font's size.
        let mut length = || Some(cells.next()?.parse::<i32>().ok()? * units_per_em / 4000);
        Some(((symbol, anchor), (length()?, length()?)))
    })
    .collect()
}

struct Pen(BezPath);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((x, y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to((cx0, cy0), (x, y));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to((cx0, cy0), (cx1, cy1), (x, y));
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smufl;

    #[test]
    fn a_notehead_is_one_staff_space_high() {
        let font = Font::get(FontId::Bravura);
        let head = font.glyph(smufl::NOTEHEAD_BLACK).unwrap();
        let space = font.units_per_em() / 4;
        assert_eq!(head.bounds.top - head.bounds.bottom, space);
        assert_eq!(head.advance, head.bounds.right);
        let stem = font.anchor(smufl::NOTEHEAD_BLACK, Anchor::StemUp).unwrap();
        assert_eq!(stem.0, head.bounds.right);
    }

    #[test]
    fn text_is_kerned() {
        let font = Font::get(FontId::Serif);
        let width = |text| font.shape(text).1;
        assert!(width("AV") < width("A") + width("V"));
        assert_eq!(font.shape("").1, 0);
    }

    #[test]
    fn every_font_loads() {
        for id in FontId::ALL {
            let font = Font::get(id);
            assert!(font.ascent() > 0 && font.descent() > 0, "{id:?}");
        }
    }

    #[test]
    fn stems_meet_the_noteheads_of_a_font_without_a_table() {
        let font = Font::get(FontId::FinaleMaestro);
        let head = font.glyph(smufl::NOTEHEAD_BLACK).unwrap();
        let up = font.anchor(smufl::NOTEHEAD_BLACK, Anchor::StemUp).unwrap();
        let down = font.anchor(smufl::NOTEHEAD_BLACK, Anchor::StemDown);
        let down = down.unwrap();
        assert!((up.0 - head.bounds.right).abs() <= 1 && up.1 > 0, "{up:?}");
        assert!(
            (down.0 - head.bounds.left).abs() <= 1 && down.1 < 0,
            "{down:?}"
        );
        assert_eq!(FontId::music("Finale Maestro"), FontId::FinaleMaestro);
        assert_eq!(FontId::music("Unknown"), FontId::Bravura);
    }
}

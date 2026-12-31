use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    Element, Handle, LayoutId, Length, MarkId, MeasureId, PieceId, StaffId, Text, is_default,
};

/// One way of putting the document on pages: the full score or a linked part.
///
/// All layouts show the same music. What differs between them is stored here:
/// the staves, the page format, the breaks and everything moved by hand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    /// Its identity.
    pub id: LayoutId,
    /// The name, such as "Score" or "Violin I".
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: Text,
    /// Paper, margins and size.
    pub page: PageFormat,
    /// The number of the first page.
    pub first_page_number: i32,
    /// How page numbers are written.
    #[serde(default, skip_serializing_if = "is_default")]
    pub number_style: NumberStyle,
    /// Shows every instrument as it sounds instead of as it is written.
    #[serde(default, skip_serializing_if = "is_default")]
    pub concert_pitch: bool,
    /// Shows at least this many empty measures in a row as one long rest, as is
    /// usual in parts. Not at all when not set.
    #[serde(default, skip_serializing_if = "is_default")]
    pub join_rests: Option<u16>,
    /// How each piece is laid out. A piece that is missing uses the defaults.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pieces: BTreeMap<PieceId, PieceLayout>,
    /// Pages left empty after the music.
    #[serde(default, skip_serializing_if = "is_default")]
    pub blank_pages_after: u16,
    /// Text on the pages, such as the title and page numbers.
    #[serde(default, skip_serializing_if = "is_default")]
    pub texts: Vec<PageText>,
    /// What was moved by hand in this layout. A part first looks here, then in
    /// the score, which is always the first layout.
    #[serde(default, skip_serializing_if = "is_default")]
    pub adjustments: Adjustments,
    /// Expressions and texts that this layout does not show, such as a tempo mark
    /// that the score repeats above the strings. They still count in playback.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden_marks: BTreeSet<MarkId>,
}

impl Layout {
    /// Creates a layout with all staves and automatic breaks.
    #[must_use]
    pub fn new(id: LayoutId, name: impl Into<Text>) -> Self {
        Self {
            id,
            name: name.into(),
            page: PageFormat::default(),
            first_page_number: 1,
            number_style: NumberStyle::default(),
            concert_pitch: false,
            join_rests: None,
            pieces: BTreeMap::new(),
            blank_pages_after: 0,
            texts: Vec::new(),
            adjustments: Adjustments::default(),
            hidden_marks: BTreeSet::new(),
        }
    }
}

/// How page numbers are written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberStyle {
    /// 1, 2, 3.
    #[default]
    Arabic,
    /// i, ii, iii, as in the front matter of a book.
    Roman,
    /// I, II, III.
    LargeRoman,
}

impl NumberStyle {
    /// Writes a number. Roman figures only go from 1 to 3999, so others stay
    /// as they are.
    #[must_use]
    pub fn write(self, number: i32) -> String {
        const FIGURES: [(i32, &str); 13] = [
            (1000, "m"),
            (900, "cm"),
            (500, "d"),
            (400, "cd"),
            (100, "c"),
            (90, "xc"),
            (50, "l"),
            (40, "xl"),
            (10, "x"),
            (9, "ix"),
            (5, "v"),
            (4, "iv"),
            (1, "i"),
        ];
        if self == Self::Arabic || !(1..4000).contains(&number) {
            return number.to_string();
        }
        let mut left = number;
        let mut written = String::new();
        for (value, figure) in FIGURES {
            while left >= value {
                written.push_str(figure);
                left -= value;
            }
        }
        if self == Self::LargeRoman {
            written.make_ascii_uppercase();
        }
        written
    }
}

/// How one piece is laid out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PieceLayout {
    /// The staves that are shown, from top to bottom. All of them when not set.
    #[serde(default, skip_serializing_if = "is_default")]
    pub staves: Option<Vec<StaffId>>,
    /// Settings for the systems that start at these measures.
    #[serde(default, skip_serializing_if = "is_default")]
    pub systems: BTreeMap<MeasureId, SystemSettings>,
    /// Widths of measures at full size, from barline to barline. The clef, key
    /// and time signature at the start of a measure come on top. The measures of
    /// a system are stretched in proportion until they fill it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub measure_widths: BTreeMap<MeasureId, Length>,
    /// Leaves out this piece.
    #[serde(default, skip_serializing_if = "is_default")]
    pub excluded: bool,
}

/// Settings for the system that starts at a measure. What is not set is
/// automatic.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemSettings {
    /// Whether a system must start at this measure.
    #[serde(default, skip_serializing_if = "is_default")]
    pub start: SystemStart,
    /// Pages left empty before this system, which then starts a page.
    #[serde(default, skip_serializing_if = "is_default")]
    pub blank_pages: u16,
    /// Keeps the measures up to the next set start on this system.
    #[serde(default, skip_serializing_if = "is_default")]
    pub locked: bool,
    /// Space between the left margin and the system.
    #[serde(default, skip_serializing_if = "is_default")]
    pub indent_left: Option<Length>,
    /// Space between the system and the right margin.
    #[serde(default, skip_serializing_if = "is_default")]
    pub indent_right: Option<Length>,
    /// Distance from the bottom line of the system above, or from the top
    /// margin, to the top line of this one.
    #[serde(default, skip_serializing_if = "is_default")]
    pub distance: Option<Length>,
    /// Size in percent, on top of the page's.
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Option<u16>,
    /// Settings for single staves.
    #[serde(default, skip_serializing_if = "is_default")]
    pub staves: BTreeMap<StaffId, SystemStaff>,
}

/// Whether a system must start at a measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemStart {
    /// Only if it works out that way.
    #[default]
    Auto,
    /// Always.
    System,
    /// Always, on a new page.
    Page,
}

/// Settings for one staff in one system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemStaff {
    /// Distance from the top line of the system's first staff to this one's.
    #[serde(default, skip_serializing_if = "is_default")]
    pub distance: Option<Length>,
    /// Size in percent, on top of the system's and the staff's own.
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Option<u16>,
    /// Shows or hides the staff here.
    #[serde(default, skip_serializing_if = "is_default")]
    pub visible: Option<bool>,
}

/// Paper size, margins and the size of the music.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PageFormat {
    /// Width of the paper.
    pub width: Length,
    /// Height of the paper.
    pub height: Length,
    /// Margins of all pages, or of right pages when `left_pages` is set.
    pub margins: Margins,
    /// Margins of left pages, when they differ.
    pub left_pages: Option<Margins>,
    /// The top margin of the first page, when it differs.
    pub first_page_top: Option<Length>,
    /// Size of the music in percent. A staff is 96 EVPU high at 100%.
    pub size: u16,
    /// Space before the first system of a piece.
    pub first_indent: Length,
}

/// Space kept free at the edges of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(missing_docs, reason = "the names say it all")]
pub struct Margins {
    pub top: Length,
    pub bottom: Length,
    pub left: Length,
    pub right: Length,
}

impl Margins {
    /// The same margin on all four sides.
    #[must_use]
    pub const fn all(margin: Length) -> Self {
        Self {
            top: margin,
            bottom: margin,
            left: margin,
            right: margin,
        }
    }
}

impl Default for PageFormat {
    /// A4 portrait with 15 mm margins and staves 7 mm high.
    fn default() -> Self {
        Self {
            width: Length::from_mm(210),
            height: Length::from_mm(297),
            margins: Margins::all(Length::from_mm(15)),
            left_pages: None,
            first_page_top: None,
            size: 83,
            first_indent: Length::ZERO,
        }
    }
}

/// Text in a fixed place on one page or more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageText {
    /// Its identity.
    pub id: MarkId,
    /// The text.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: Text,
    /// What it is, which decides its default style.
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: PageTextKind,
    /// The first page it is on, counted from 1.
    pub first_page: u32,
    /// The last page it is on. All later pages when not set.
    #[serde(default, skip_serializing_if = "is_default")]
    pub last_page: Option<u32>,
    /// Leaves out the left or the right pages in between.
    #[serde(default, skip_serializing_if = "is_default")]
    pub only_on: Option<PageHand>,
    /// The side of the page.
    #[serde(default, skip_serializing_if = "is_default")]
    pub side: PageSide,
    /// Whether it is at the bottom of the page instead of the top.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bottom: bool,
    /// Measured from the edge of the paper instead of the margin.
    #[serde(default, skip_serializing_if = "is_default")]
    pub from_edge: bool,
    /// Distance from there, to the right and downwards.
    pub offset: Offset,
}

/// What a page text is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum PageTextKind {
    Title,
    Subtitle,
    Composer,
    Lyricist,
    Copyright,
    PageNumber,
    RunningHead,
    #[default]
    Other,
}

/// The pages on one side of an open book. Pages with an even number are left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum PageHand {
    Left,
    Right,
}

/// Where a text is across the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageSide {
    /// At the left.
    #[default]
    Left,
    /// In the middle.
    Centre,
    /// At the right.
    Right,
    /// At the binding: right on left pages.
    Inside,
    /// Away from the binding: left on left pages.
    Outside,
}

/// A distance to the right and downwards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(missing_docs, reason = "the names say it all")]
pub struct Offset {
    pub x: Length,
    pub y: Length,
}

/// Everything that was moved by hand.
///
/// Each move is measured from where automatic layout puts the thing, at full
/// size. So it survives a new layout, and removing it resets the thing.
///
/// The control points of slurs and ties are different: they are measured from
/// the ends of the curve, after those were moved. So a curve that was shaped by
/// hand keeps its shape, whatever the automatic one would be. The shape of
/// segment 0 is for a curve that is not split over systems.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "Vec<Move>", from = "Vec<Move>")]
pub struct Adjustments(BTreeMap<(Element, Handle), Offset>);

/// An adjustment as it is saved.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Move {
    element: Element,
    #[serde(default, skip_serializing_if = "is_default")]
    handle: Handle,
    by: Offset,
}

impl From<Adjustments> for Vec<Move> {
    fn from(adjustments: Adjustments) -> Self {
        let moves = adjustments.0.into_iter();
        moves
            .map(|((element, handle), by)| Move {
                element,
                handle,
                by,
            })
            .collect()
    }
}

impl From<Vec<Move>> for Adjustments {
    fn from(moves: Vec<Move>) -> Self {
        let moves = moves.into_iter();
        Self(
            moves
                .map(|one| ((one.element, one.handle), one.by))
                .collect(),
        )
    }
}

impl Adjustments {
    /// How far something was moved, if it was.
    #[must_use]
    pub fn get(&self, element: Element, handle: Handle) -> Option<Offset> {
        self.0.get(&(element, handle)).copied()
    }

    /// Moves something. An offset of zero is kept: in a linked part it means
    /// that the score's move does not apply.
    pub fn set(&mut self, element: Element, handle: Handle, offset: Offset) {
        self.0.insert((element, handle), offset);
    }

    /// Puts something back where automatic layout has it, and says how far it
    /// was moved.
    pub fn reset(&mut self, element: Element, handle: Handle) -> Option<Offset> {
        self.0.remove(&(element, handle))
    }

    /// All moves, in a fixed order.
    pub fn iter(&self) -> impl Iterator<Item = (Element, Handle, Offset)> {
        self.0
            .iter()
            .map(|(&(element, handle), &offset)| (element, handle, offset))
    }
}

#[cfg(test)]
mod tests {
    use super::NumberStyle;

    #[test]
    fn page_numbers_in_roman_figures() {
        let written = [1, 4, 9, 14, 40, 1999, 3999].map(|number| NumberStyle::Roman.write(number));
        let wanted = ["i", "iv", "ix", "xiv", "xl", "mcmxcix", "mmmcmxcix"];
        assert_eq!(written, wanted);
        assert_eq!(NumberStyle::LargeRoman.write(12), "XII");
        assert_eq!(NumberStyle::Arabic.write(12), "12");
        assert_eq!(NumberStyle::Roman.write(0), "0");
        assert_eq!(NumberStyle::Roman.write(-3), "-3");
    }
}

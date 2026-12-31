use std::collections::BTreeMap;

use crate::{Element, Handle, LayoutId, Length, MarkId, MeasureId, PieceId, StaffId, Text};

/// One way of putting the document on pages: the full score or a linked part.
///
/// All layouts show the same music. What differs between them is stored here:
/// the staves, the page format, the breaks and everything moved by hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// Its identity.
    pub id: LayoutId,
    /// The name, such as "Score" or "Violin I".
    pub name: Text,
    /// Paper, margins and size.
    pub page: PageFormat,
    /// The number of the first page.
    pub first_page_number: i32,
    /// Shows every instrument as it sounds instead of as it is written.
    pub concert_pitch: bool,
    /// How each piece is laid out. A piece that is missing uses the defaults.
    pub pieces: BTreeMap<PieceId, PieceLayout>,
    /// Text on the pages, such as the title and page numbers.
    pub texts: Vec<PageText>,
    /// What was moved by hand in this layout. A part first looks here, then in
    /// the score, which is always the first layout.
    pub adjustments: Adjustments,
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
            concert_pitch: false,
            pieces: BTreeMap::new(),
            texts: Vec::new(),
            adjustments: Adjustments::default(),
        }
    }
}

/// How one piece is laid out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PieceLayout {
    /// The staves that are shown, from top to bottom. All of them when not set.
    pub staves: Option<Vec<StaffId>>,
    /// Settings for the systems that start at these measures.
    pub systems: BTreeMap<MeasureId, SystemSettings>,
    /// Widths of measures set by hand, at full size.
    pub measure_widths: BTreeMap<MeasureId, Length>,
    /// Leaves out this piece.
    pub excluded: bool,
}

/// Settings for the system that starts at a measure. What is not set is
/// automatic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemSettings {
    /// Whether a system must start at this measure.
    pub start: SystemStart,
    /// Keeps the measures up to the next set start on this system.
    pub locked: bool,
    /// Space between the left margin and the system.
    pub indent_left: Option<Length>,
    /// Space between the system and the right margin.
    pub indent_right: Option<Length>,
    /// Distance from the bottom line of the system above, or from the top
    /// margin, to the top line of this one.
    pub distance: Option<Length>,
    /// Size in percent, on top of the page's.
    pub size: Option<u16>,
    /// Settings for single staves.
    pub staves: BTreeMap<StaffId, SystemStaff>,
}

/// Whether a system must start at a measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SystemStaff {
    /// Distance from the top line of the system's first staff to this one's.
    pub distance: Option<Length>,
    /// Shows or hides the staff here.
    pub visible: Option<bool>,
}

/// Paper size, margins and the size of the music.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageText {
    /// Its identity.
    pub id: MarkId,
    /// The text.
    pub text: Text,
    /// What it is, which decides its default style.
    pub kind: PageTextKind,
    /// The first page it is on, counted from 1.
    pub first_page: u32,
    /// The last page it is on. All later pages when not set.
    pub last_page: Option<u32>,
    /// The side of the page.
    pub side: PageSide,
    /// Whether it is at the bottom of the page instead of the top.
    pub bottom: bool,
    /// Measured from the edge of the paper instead of the margin.
    pub from_edge: bool,
    /// Distance from there, to the right and downwards.
    pub offset: Offset,
}

/// What a page text is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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

/// Where a text is across the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it all")]
pub struct Offset {
    pub x: Length,
    pub y: Length,
}

/// Everything that was moved by hand.
///
/// Each move is measured from where automatic layout puts the thing, at full
/// size. So it survives a new layout, and removing it resets the thing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adjustments(BTreeMap<(Element, Handle), Offset>);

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

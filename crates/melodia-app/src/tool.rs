//! The tools and what the palettes offer.

use melodia_model::NoteValue;

use crate::{
    action::Action,
    icon::{self, Icon},
};

/// What someone can pick in a palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Tool(Tool),
    Duration(Duration),
    Modifier(Modifier),
    Shape(Shape),
    /// A rest of this length.
    Rest(Duration),
    /// The same as in a menu.
    Action(Action),
}

/// How a button looks now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    Off,
    On,
    /// It has nothing to work on.
    Disabled,
}

/// A button in a palette.
pub(crate) struct Item {
    pub(crate) choice: Choice,
    /// The key of its name in the translation files.
    pub(crate) name: &'static str,
    pub(crate) icon: Icon,
}

impl Item {
    /// Whether it does something in a real score yet.
    pub(crate) fn is_ready(&self) -> bool {
        matches!(
            self.choice,
            Choice::Tool(
                Tool::Selection
                    | Tool::KeySignature
                    | Tool::TimeSignature
                    | Tool::Clef
                    | Tool::SmartShape
                    | Tool::Articulation
                    | Tool::Expression
                    | Tool::SimpleEntry
                    | Tool::Lyrics
                    | Tool::Chord
                    | Tool::SpeedyEntry
                    | Tool::Resize
                    | Tool::PageLayout
                    | Tool::HandGrabber
                    | Tool::Zoom
            ) | Choice::Duration(_)
                | Choice::Modifier(_)
                | Choice::Rest(_)
                | Choice::Action(_)
                | Choice::Shape(_)
        )
    }
}

macro_rules! choices {
    ($(#[$doc:meta])* $kind:ident, $items:ident: $($choice:ident $name:literal $icon:ident,)+) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum $kind { $($choice,)+ }

        pub(crate) const $items: &[Item] = &[$(Item {
            choice: Choice::$kind($kind::$choice),
            name: $name,
            icon: icon::$icon,
        },)+];
    };
}

choices! {
    /// The tools of the main palette, with Finale's names and order.
    Tool, TOOLS:
    Selection "tool-selection" SELECTION,
    Staff "tool-staff" STAFF,
    KeySignature "tool-key-signature" KEY_SIGNATURE,
    TimeSignature "tool-time-signature" TIME_SIGNATURE,
    Clef "tool-clef" CLEF,
    Measure "tool-measure" MEASURE,
    SimpleEntry "tool-simple-entry" SIMPLE_ENTRY,
    SpeedyEntry "tool-speedy-entry" SPEEDY_ENTRY,
    HyperScribe "tool-hyperscribe" HYPERSCRIBE,
    Tuplet "tool-tuplet" TUPLET,
    SmartShape "tool-smart-shape" SMART_SHAPE,
    Articulation "tool-articulation" ARTICULATION,
    Expression "tool-expression" EXPRESSION,
    Repeat "tool-repeat" REPEAT,
    Lyrics "tool-lyrics" LYRICS,
    Chord "tool-chord" CHORD,
    Text "tool-text" TEXT,
    Resize "tool-resize" RESIZE,
    PageLayout "tool-page-layout" PAGE_LAYOUT,
    HandGrabber "tool-hand-grabber" HAND,
    Zoom "tool-zoom" ZOOM,
}

choices! {
    /// Note lengths, longest first.
    Duration, DURATIONS:
    DoubleWhole "note-double-whole" DOUBLE_WHOLE,
    Whole "note-whole" WHOLE,
    Half "note-half" HALF,
    Quarter "note-quarter" QUARTER,
    Eighth "note-eighth" EIGHTH,
    Sixteenth "note-sixteenth" SIXTEENTH,
    ThirtySecond "note-thirty-second" THIRTY_SECOND,
    SixtyFourth "note-sixty-fourth" SIXTY_FOURTH,
}

choices! {
    /// What Simple Entry adds to a note.
    Modifier, MODIFIERS:
    Dot "note-dot" AUGMENTATION_DOT,
    Rest "note-rest" REST,
    Sharp "note-sharp" SHARP,
    Flat "note-flat" FLAT,
    Natural "note-natural" NATURAL,
    Tie "note-tie" TIE,
    Tuplet "note-tuplet" TUPLET,
    GraceNote "note-grace" GRACE_NOTE,
    Eraser "note-eraser" ERASER,
}

macro_rules! items {
    ($(#[$doc:meta])* $items:ident, $kind:ident: $($choice:expr, $name:literal $icon:ident,)+) => {
        $(#[$doc])*
        pub(crate) const $items: &[Item] = &[$(Item {
            choice: Choice::$kind($choice),
            name: $name,
            icon: icon::$icon,
        },)+];
    };
}

items! {
    /// Rests, longest first.
    RESTS, Rest:
    Duration::DoubleWhole, "rest-double-whole" DOUBLE_WHOLE_REST,
    Duration::Whole, "rest-whole" WHOLE_REST,
    Duration::Half, "rest-half" HALF_REST,
    Duration::Quarter, "rest-quarter" REST,
    Duration::Eighth, "rest-eighth" EIGHTH_REST,
    Duration::Sixteenth, "rest-sixteenth" SIXTEENTH_REST,
    Duration::ThirtySecond, "rest-thirty-second" THIRTY_SECOND_REST,
    Duration::SixtyFourth, "rest-sixty-fourth" SIXTY_FOURTH_REST,
}

items! {
    FILE, Action:
    Action::New, "file-new" NEW,
    Action::Open, "file-open" OPEN,
    Action::Save, "file-save" SAVE,
    Action::Print, "file-print" PRINT,
}

items! {
    EDIT, Action:
    Action::Undo, "edit-undo" UNDO,
    Action::Redo, "edit-redo" REDO,
    Action::Cut, "edit-cut" CUT,
    Action::Copy, "edit-copy" COPY,
    Action::Paste, "edit-paste" PASTE,
    Action::Insert, "edit-insert" INSERT,
}

items! {
    VIEW, Action:
    Action::SwitchView, "view-scroll" SCROLL_VIEW,
    Action::ZoomOut, "view-zoom-out" ZOOM_OUT,
    Action::ZoomIn, "view-zoom-in" ZOOM,
    Action::FitPage, "view-fit-page" FIT_PAGE,
    Action::FitWidth, "view-fit-width" FIT_WIDTH,
}

choices! {
    /// What the Smart Shape tool draws.
    Shape, SHAPES:
    Slur "shape-slur" SHAPE_SLUR,
    DashedSlur "shape-dashed-slur" SHAPE_DASHED_SLUR,
    Crescendo "shape-crescendo" SHAPE_CRESCENDO,
    Diminuendo "shape-diminuendo" SHAPE_DIMINUENDO,
    Octave "shape-octave" SHAPE_OCTAVE,
    TwoOctaves "shape-two-octaves" SHAPE_TWO_OCTAVES,
    Trill "shape-trill" SHAPE_TRILL,
    TrillExtension "shape-trill-extension" SHAPE_TRILL_EXTENSION,
    Glissando "shape-glissando" SHAPE_GLISSANDO,
    Pedal "shape-pedal" SHAPE_PEDAL,
    Line "shape-line" SHAPE_LINE,
    DashedLine "shape-dashed-line" SHAPE_DASHED_LINE,
    Bracket "shape-bracket" SHAPE_BRACKET,
    DashedBracket "shape-dashed-bracket" SHAPE_DASHED_BRACKET,
    CrescendoWords "shape-crescendo-words" SHAPE_CRESCENDO_WORDS,
    DiminuendoWords "shape-diminuendo-words" SHAPE_DIMINUENDO_WORDS,
    Slower "shape-slower" SHAPE_SLOWER,
    Faster "shape-faster" SHAPE_FASTER,
}

impl Tool {
    /// The key of the text that says what the tool does, or its name.
    pub(crate) fn hint(self) -> &'static str {
        match self {
            Self::Selection => "hint-selection",
            Self::Clef => "hint-clef",
            Self::KeySignature => "hint-key-signature",
            Self::TimeSignature => "hint-time-signature",
            Self::SmartShape => "hint-smart-shape",
            Self::Articulation => "hint-articulation",
            Self::Expression => "hint-expression",
            Self::SimpleEntry => "hint-simple-entry",
            Self::Lyrics => "hint-lyrics",
            Self::Chord => "hint-chord",
            Self::SpeedyEntry => "hint-speedy-entry",
            Self::Resize => "hint-resize",
            Self::PageLayout => "hint-page-layout",
            Self::HandGrabber => "hint-hand-grabber",
            Self::Zoom => "hint-zoom",
            tool => TOOLS
                .iter()
                .find(|item| item.choice == Choice::Tool(tool))
                .map_or("tool-selection", |item| item.name),
        }
    }
}

impl Duration {
    pub(crate) const fn value(self) -> NoteValue {
        match self {
            Self::DoubleWhole => NoteValue::Breve,
            Self::Whole => NoteValue::Whole,
            Self::Half => NoteValue::Half,
            Self::Quarter => NoteValue::Quarter,
            Self::Eighth => NoteValue::Eighth,
            Self::Sixteenth => NoteValue::N16th,
            Self::ThirtySecond => NoteValue::N32nd,
            Self::SixtyFourth => NoteValue::N64th,
        }
    }
}

//! The tools and what the palettes offer.

use crate::icon::{self, Icon};

/// What someone can pick in a palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Tool(Tool),
    Duration(Duration),
    Modifier(Modifier),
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
            Choice::Tool(Tool::Selection | Tool::HandGrabber | Tool::Zoom)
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

/// What is picked now.
pub(crate) struct Selected {
    pub(crate) tool: Tool,
    pub(crate) duration: Duration,
    modifiers: Vec<Modifier>,
}

impl Default for Selected {
    fn default() -> Self {
        Self {
            tool: Tool::Selection,
            duration: Duration::Quarter,
            modifiers: Vec::new(),
        }
    }
}

impl Selected {
    /// The key of the text that says what the tool does, or its name.
    pub(crate) fn tool_hint(&self) -> &'static str {
        match self.tool {
            Tool::HandGrabber => "hint-hand-grabber",
            Tool::Zoom => "hint-zoom",
            tool => TOOLS
                .iter()
                .find(|item| item.choice == Choice::Tool(tool))
                .map_or("tool-selection", |item| item.name),
        }
    }

    pub(crate) fn has(&self, choice: Choice) -> bool {
        match choice {
            Choice::Tool(tool) => self.tool == tool,
            Choice::Duration(duration) => self.duration == duration,
            Choice::Modifier(modifier) => self.modifiers.contains(&modifier),
        }
    }

    pub(crate) fn pick(&mut self, choice: Choice) {
        match choice {
            Choice::Tool(tool) => self.tool = tool,
            Choice::Duration(duration) => self.duration = duration,
            Choice::Modifier(modifier) => {
                if self.has(choice) {
                    self.modifiers.retain(|other| *other != modifier);
                } else {
                    self.modifiers.push(modifier);
                }
            }
        }
    }
}

//! Everything that keys can do, with names for the shortcut editor. The
//! identities are in people's shortcut sets, so they stay as they are.

use egui::{Key, Modifiers};
use fluent_bundle::FluentArgs;
use melodia_edit::{Extend, SpeedyStroke, Stroke};
use melodia_model::{Alteration, NoteValue, Step};

use crate::{
    action::Action,
    feature,
    keys::{self, LENGTHS},
    selecting,
    shortcuts::{Keys, Place},
    speedy,
    text::Text,
    tool::{TOOLS, Tool},
};

/// What keys do in one place.
pub(crate) trait Does: Copy + PartialEq + 'static {
    const PLACE: Place;

    /// What the built-in keys do.
    fn usual(key: Key, physical: Option<Key>, modifiers: Modifiers) -> Option<Self>;

    /// Everything that someone can choose keys for.
    fn all() -> Vec<Named<Self>>;

    /// Keys that nobody can take from it.
    fn fixed_keys(self) -> Option<Keys> {
        None
    }
}

/// What tells commands with the same name apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Detail {
    None,
    Number(i32),
    /// A length, by its place in [`LENGTHS`].
    Length(usize),
    Step(Step),
}

/// A command with its name.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Named<P> {
    /// The key of its name in the translation files.
    key: &'static str,
    detail: Detail,
    pub(crate) does: P,
}

impl<P> Named<P> {
    fn new(key: &'static str, detail: Detail, does: P) -> Self {
        Self { key, detail, does }
    }

    fn map<Q>(self, map: impl FnOnce(P) -> Q) -> Named<Q> {
        Named::new(self.key, self.detail, map(self.does))
    }

    pub(crate) fn id(&self) -> String {
        let key = self.key;
        match self.detail {
            Detail::None => key.to_owned(),
            Detail::Number(number) => format!("{key}:{number}"),
            Detail::Length(index) => format!("{key}:{index}"),
            Detail::Step(step) => format!("{key}:{step:?}"),
        }
    }

    pub(crate) fn name(&self, text: &Text) -> String {
        let mut values = FluentArgs::new();
        values.set("app", crate::NAME);
        match self.detail {
            Detail::None => {}
            Detail::Number(number) => values.set("number", number),
            Detail::Length(index) => values.set("note", text.get(LENGTH_NAMES[index])),
            Detail::Step(step) => values.set("note", text.get(step_name(step))),
        }
        let name = text.get_with(self.key, &values);
        name.trim_end_matches('…').to_owned()
    }
}

/// The command with an identity.
pub(crate) fn find<P: Does>(id: &str) -> Option<P> {
    let all = P::all();
    let found = all.into_iter().find(|named| named.id() == id);
    found.map(|named| named.does)
}

/// The names of [`LENGTHS`].
const LENGTH_NAMES: [&str; LENGTHS.len()] = [
    "note-hundred-twenty-eighth",
    "note-sixty-fourth",
    "note-thirty-second",
    "note-sixteenth",
    "note-eighth",
    "note-quarter",
    "note-half",
    "note-whole",
    "note-double-whole",
];

fn step_name(step: Step) -> &'static str {
    match step {
        Step::C => "pitch-c",
        Step::D => "pitch-d",
        Step::E => "pitch-e",
        Step::F => "pitch-f",
        Step::G => "pitch-g",
        Step::A => "pitch-a",
        Step::B => "pitch-b",
    }
}

fn one<P>(key: &'static str, does: P) -> Named<P> {
    Named::new(key, Detail::None, does)
}

fn numbers<P>(
    key: &'static str,
    numbers: impl IntoIterator<Item = i32>,
    does: impl Fn(i32) -> P,
) -> impl Iterator<Item = Named<P>> {
    let numbers = numbers.into_iter();
    numbers.map(move |number| Named::new(key, Detail::Number(number), does(number)))
}

fn lengths<P>(key: &'static str, does: impl Fn(NoteValue) -> P) -> impl Iterator<Item = Named<P>> {
    let all = LENGTHS.iter().enumerate();
    all.map(move |(index, value)| Named::new(key, Detail::Length(index), does(*value)))
}

fn steps<P>(key: &'static str, does: impl Fn(Step) -> P) -> impl Iterator<Item = Named<P>> {
    let all = [
        Step::A,
        Step::B,
        Step::C,
        Step::D,
        Step::E,
        Step::F,
        Step::G,
    ];
    all.into_iter()
        .map(move |step| Named::new(key, Detail::Step(step), does(step)))
}

impl Does for Action {
    const PLACE: Place = Place::Program;

    fn usual(key: Key, _: Option<Key>, modifiers: Modifiers) -> Option<Self> {
        Self::usual(key, modifiers)
    }

    fn fixed_keys(self) -> Option<Keys> {
        Self::fixed_keys(self)
    }

    fn all() -> Vec<Named<Self>> {
        let tools = TOOLS.iter().filter(|item| item.is_ready());
        let tools = tools.filter_map(|item| match item.choice {
            crate::tool::Choice::Tool(tool) => Some(one(item.name, Self::Tool(tool))),
            _ => None,
        });
        let zooms = numbers("shortcuts-zoom", 1..=3, |number| {
            Self::Zoom(usize::try_from(number - 1).unwrap_or_default())
        });
        let own = feature::actions().map(Self::Own);
        let actions = Self::ALL.iter().copied().chain(own);
        let actions = actions.map(|action| one(action.name(), action));
        actions.chain(zooms).chain(tools).collect()
    }
}

impl Does for selecting::Press {
    const PLACE: Place = Place::Selection;

    fn usual(key: Key, physical: Option<Key>, modifiers: Modifiers) -> Option<Self> {
        selecting::meaning(key, physical, modifiers)
    }

    fn all() -> Vec<Named<Self>> {
        let actions = [
            Action::Clear,
            Action::DeleteMeasures,
            Action::StepDown,
            Action::StepUp,
            Action::OctaveDown,
            Action::OctaveUp,
            Action::MeasuresUp,
            Action::MeasuresDown,
            Action::LockSystems,
            Action::UnlockSystems,
        ];
        let actions = actions.map(|action| one(action.name(), Self::Run(action)));
        let extends = [
            ("extend-left", Extend::Left),
            ("extend-right", Extend::Right),
            ("extend-measure-left", Extend::MeasureLeft),
            ("extend-measure-right", Extend::MeasureRight),
            ("extend-start", Extend::Start),
            ("extend-end", Extend::End),
            ("extend-up", Extend::Up),
            ("extend-down", Extend::Down),
            ("extend-top", Extend::Top),
            ("extend-bottom", Extend::Bottom),
        ];
        let extends = extends.map(|(key, extend)| one(key, Self::Extend(extend)));
        actions.into_iter().chain(extends).collect()
    }
}

/// What both ways of writing do to a note.
fn changes() -> impl Iterator<Item = Named<Stroke>> {
    let all = [
        ("note-dot", Stroke::Dot),
        ("note-sharp", Stroke::Accidental(Alteration::SHARP)),
        ("note-flat", Stroke::Accidental(Alteration::FLAT)),
        ("note-natural", Stroke::Accidental(Alteration::NATURAL)),
        (
            "stroke-double-sharp",
            Stroke::Accidental(Alteration::DOUBLE_SHARP),
        ),
        (
            "stroke-double-flat",
            Stroke::Accidental(Alteration::DOUBLE_FLAT),
        ),
        ("stroke-raise", Stroke::Semitones(1)),
        ("stroke-lower", Stroke::Semitones(-1)),
        ("stroke-courtesy", Stroke::Courtesy),
        ("stroke-parentheses", Stroke::Parentheses),
        ("context-respell", Stroke::Respell),
        ("stroke-tie", Stroke::Tie),
        ("stroke-tie-back", Stroke::TieBack),
        ("note-grace", Stroke::Grace),
        ("context-rest", Stroke::ToggleRest),
        ("context-flip-stem", Stroke::FlipStem),
        ("stroke-auto-stem", Stroke::AutoStem),
        ("context-beam", Stroke::Beam),
        ("stroke-auto-beam", Stroke::AutoBeam),
        ("context-hide", Stroke::Hide),
    ];
    all.into_iter().map(|(key, stroke)| one(key, stroke))
}

impl Does for keys::Press {
    const PLACE: Place = Place::SimpleEntry;

    fn usual(key: Key, physical: Option<Key>, modifiers: Modifiers) -> Option<Self> {
        keys::meaning(key, physical, modifiers)
    }

    fn all() -> Vec<Named<Self>> {
        let writing = [
            one("stroke-enter", Stroke::Enter),
            one("stroke-add-caret", Stroke::AddCaret),
            one("stroke-rest", Stroke::Rest),
            one("stroke-tuplet", Stroke::Tuplet),
        ];
        let moving = [
            one("stroke-caret-up", Stroke::Move(1)),
            one("stroke-caret-down", Stroke::Move(-1)),
            one("stroke-caret-octave-up", Stroke::Move(7)),
            one("stroke-caret-octave-down", Stroke::Move(-7)),
            one("stroke-note-up", Stroke::MoveNote(1)),
            one("stroke-note-down", Stroke::MoveNote(-1)),
            one("stroke-note-octave-up", Stroke::MoveNote(7)),
            one("stroke-note-octave-down", Stroke::MoveNote(-7)),
            one("stroke-previous", Stroke::Previous),
            one("stroke-next", Stroke::Next),
            one("stroke-previous-measure", Stroke::PreviousMeasure),
            one("stroke-next-measure", Stroke::NextMeasure),
            one("stroke-above", Stroke::Above),
            one("stroke-below", Stroke::Below),
        ];
        let ending = [
            one("stroke-delete", Stroke::Delete),
            one("stroke-leave", Stroke::Leave),
        ];
        let strokes = (writing.into_iter())
            .chain(lengths("stroke-length", Stroke::Length))
            .chain(steps("stroke-letter", Stroke::Letter))
            .chain(steps("stroke-add-letter", Stroke::AddLetter))
            .chain(numbers("stroke-interval-above", 1..=9, |number| {
                Stroke::Interval(number - 1)
            }))
            .chain(numbers("stroke-interval-below", 2..=9, |number| {
                Stroke::Interval(1 - number)
            }))
            .chain(changes())
            .chain(lengths("stroke-change-length", Stroke::ChangeLength))
            .chain(lengths("stroke-rest-of", Stroke::RestOf))
            .chain(moving)
            .chain(ending);
        let layers = numbers("shortcuts-layer", 1..=4, |number| {
            Self::Layer(usize::try_from(number - 1).unwrap_or_default())
        });
        let waits = [
            ("stroke-write-articulation", Tool::Articulation),
            ("stroke-write-expression", Tool::Expression),
            ("stroke-write-clef", Tool::Clef),
            ("stroke-write-key", Tool::KeySignature),
            ("stroke-write-time", Tool::TimeSignature),
        ];
        let waits = waits.map(|(key, tool)| one(key, Self::Wait(tool)));
        let strokes = strokes.map(|named| named.map(Self::Stroke));
        strokes.chain(waits).chain(layers).collect()
    }
}

impl Does for speedy::Press {
    const PLACE: Place = Place::SpeedyEntry;

    fn usual(key: Key, physical: Option<Key>, modifiers: Modifiers) -> Option<Self> {
        speedy::meaning(key, physical, modifiers)
    }

    fn all() -> Vec<Named<Self>> {
        let writing = [
            one("speedy-add-note", SpeedyStroke::AddNote),
            one("speedy-remove-note", SpeedyStroke::RemoveNote),
            one("speedy-delete", SpeedyStroke::Delete),
            one("speedy-insert", SpeedyStroke::Insert),
            one("speedy-slashed-grace", SpeedyStroke::SlashedGrace),
        ];
        let moving = [
            one("speedy-up", SpeedyStroke::Move(1)),
            one("speedy-down", SpeedyStroke::Move(-1)),
            one("stroke-previous", SpeedyStroke::Previous),
            one("stroke-next", SpeedyStroke::Next),
            one("speedy-first", SpeedyStroke::First),
            one("speedy-last", SpeedyStroke::Last),
            one("stroke-previous-measure", SpeedyStroke::PreviousMeasure),
            one("stroke-next-measure", SpeedyStroke::NextMeasure),
            one("speedy-above", SpeedyStroke::Above),
            one("speedy-below", SpeedyStroke::Below),
            one("speedy-voice", SpeedyStroke::Voice),
            one("speedy-layer", SpeedyStroke::Layer),
            one("speedy-leave", SpeedyStroke::Leave),
        ];
        let tuplets = numbers("speedy-tuplet", 2..=8, |number| {
            SpeedyStroke::Tuplet(u16::try_from(number).unwrap_or(3))
        });
        let layers = numbers("shortcuts-layer", 1..=4, |number| {
            SpeedyStroke::ToLayer(usize::try_from(number - 1).unwrap_or_default())
        });
        let changes = changes().map(|named| named.map(SpeedyStroke::Change));
        let strokes = lengths("speedy-length", SpeedyStroke::Length)
            .chain(lengths("stroke-rest-of", SpeedyStroke::Rest))
            .chain(writing)
            .chain(tuplets)
            .chain(changes)
            .chain(moving)
            .chain(layers);
        strokes.map(|named| named.map(Self::Stroke)).collect()
    }
}

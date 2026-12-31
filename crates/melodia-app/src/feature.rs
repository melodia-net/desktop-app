//! What each tool and window of the interface adds to the app. Everything about
//! one of them stands in its own file, and only its name in the lists here. So
//! people who work on two of them do not get in each other's way.
//!
//! What the keys, the mouse and the screen do for a tool is in [`Hands`], and
//! what menus and shortcuts do is in [`OwnAction`]. A new tool needs a line in
//! [`FEATURES`], one in [`Features`] if it has to remember something, and texts
//! in files of its own in `locales`. Keep the lines in the order of the
//! alphabet, because lines that are added at the same place collide.

use std::fmt;

use egui::{Context, KeyboardShortcut, Ui};
use melodia_engrave::Page;

use crate::{
    App,
    canvas::{Pointer, Spot, Touch},
    context, export, format,
    ink::Ink,
    lyrics, marking, parts, placing, print, score_manager, selecting, shortcut_editor, signing,
    speedy,
    tool::Tool,
    typing, wizard, writing,
};

const FEATURES: &[&Feature] = &[
    &context::FEATURE,
    &export::FEATURE,
    &format::FEATURE,
    &lyrics::FEATURE,
    &marking::FEATURE,
    &parts::FEATURE,
    &placing::FEATURE,
    &print::FEATURE,
    &score_manager::FEATURE,
    &selecting::FEATURE,
    &shortcut_editor::FEATURE,
    &signing::FEATURE,
    &speedy::FEATURE,
    &typing::FEATURE,
    &wizard::FEATURE,
    &writing::FEATURE,
];

/// What the features remember while the app is open.
#[derive(Default)]
pub(crate) struct Features {
    /// The open dialog for a clef, key or time signature.
    pub(crate) signing: Option<signing::Signing>,
}

/// What the app asks of a feature. Start from [`Feature::NONE`], and fill in
/// what is needed.
pub(crate) struct Feature {
    /// What it adds to menus and shortcuts. Their places in the menus are in
    /// `menu.rs`.
    pub(crate) actions: &'static [&'static OwnAction],
    pub(crate) hands: Option<Hands>,
    /// Looks at the score again, after it was laid out and before it is shown.
    pub(crate) prepare: fn(&mut App),
    /// Shows what lies over the score, such as a dialog. It runs in every
    /// frame, so it has to know itself whether there is something to show.
    pub(crate) show: fn(&mut App, &mut Ui),
    /// Adds to the status bar, from the right.
    pub(crate) status: fn(&mut App, &mut Ui),
    /// Lets go of the score, because another one takes its place.
    pub(crate) forget: fn(&mut App),
}

impl Feature {
    pub(crate) const NONE: Self = Self {
        actions: &[],
        hands: None,
        prepare: |_| {},
        show: |_, _| {},
        status: |_, _| {},
        forget: |_| {},
    };
}

/// Something that a menu item, a button or a shortcut does. Elsewhere it goes by
/// [`Action::Own`](crate::action::Action::Own).
pub(crate) struct OwnAction {
    /// The key of its name in the translation files. It is also in people's
    /// shortcut sets, so it stays as it is.
    pub(crate) name: &'static str,
    pub(crate) run: fn(&mut App, &Context),
    pub(crate) shortcut: Option<KeyboardShortcut>,
    /// Whether it leaves the score alone, as zooming does.
    pub(crate) only_looks: bool,
    /// Whether there is anything to do it with now.
    pub(crate) is_possible: fn(&App) -> bool,
    /// Whether it is on, for something that can be on or off.
    pub(crate) is_on: fn(&App) -> Option<bool>,
}

impl OwnAction {
    /// An action without a shortcut that is always possible. The rest can be
    /// filled in with `..OwnAction::new(…)`.
    pub(crate) const fn new(name: &'static str, run: fn(&mut App, &Context)) -> Self {
        Self {
            name,
            run,
            shortcut: None,
            only_looks: false,
            is_possible: |_| true,
            is_on: |_| None,
        }
    }
}

impl PartialEq for OwnAction {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for OwnAction {}

impl fmt::Debug for OwnAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

/// What keys and the mouse do on the score while someone has a tool in hand.
pub(crate) struct Hands {
    pub(crate) tools: &'static [Tool],
    /// Whether the keypad means something else than the digits above the
    /// letters. Other tools get digits from both.
    pub(crate) knows_keypad: bool,
    pub(crate) pointer: fn(&App) -> Pointer,
    /// Takes the keys of this frame.
    pub(crate) press: fn(&mut App, &Context),
    pub(crate) touch: fn(&mut App, Touch),
    /// Draws over the pages, for where the mouse is.
    pub(crate) draw: fn(&App, &[Page], Option<Spot>) -> Vec<Ink>,
}

pub(crate) fn all() -> impl Iterator<Item = &'static Feature> {
    FEATURES.iter().copied()
}

pub(crate) fn actions() -> impl Iterator<Item = &'static OwnAction> {
    all().flat_map(|feature| feature.actions.iter().copied())
}

/// What a tool does, if it does something in a real score yet.
pub(crate) fn hands(tool: Tool) -> Option<&'static Hands> {
    all()
        .filter_map(|feature| feature.hands.as_ref())
        .find(|hands| hands.tools.contains(&tool))
}

impl App {
    /// What the tool in hand does.
    pub(crate) fn hands(&self) -> Option<&'static Hands> {
        // The proof's pages are made up, and belong to no score.
        hands(self.tool).filter(|_| self.proof.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::{Choice, TOOLS};

    #[test]
    fn every_tool_belongs_to_one_feature_at_most() {
        for item in TOOLS {
            let Choice::Tool(tool) = item.choice else {
                continue;
            };
            let hands = all().filter_map(|feature| feature.hands.as_ref());
            let count = hands.filter(|hands| hands.tools.contains(&tool)).count();
            assert!(count <= 1, "{tool:?}");
        }
    }
}

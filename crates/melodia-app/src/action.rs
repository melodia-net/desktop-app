//! Everything a menu item or a keyboard shortcut can do.

use egui::{Key, KeyboardShortcut, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Exit,
    ZoomIn,
    ZoomOut,
    ActualSize,
    FitPage,
    FitWidth,
    NextScreen,
    PreviousScreen,
    NextPage,
    PreviousPage,
    FirstPage,
    LastPage,
    DocumentOptions,
    About,
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

const fn keys(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// Finale's shortcuts, from docs/finale-features/keyboard-shortcuts.md. Ones
/// with more modifiers come first, because Ctrl also matches Ctrl+Alt.
const SHORTCUTS: &[(KeyboardShortcut, Action)] = &[
    (keys(CTRL_ALT, Key::A), Action::DocumentOptions),
    (keys(CTRL, Key::Equals), Action::ZoomIn),
    (keys(CTRL, Key::Plus), Action::ZoomIn),
    (keys(CTRL, Key::Minus), Action::ZoomOut),
    (keys(CTRL, Key::Num1), Action::ActualSize),
    (keys(CTRL, Key::OpenBracket), Action::FitPage),
    (keys(CTRL, Key::CloseBracket), Action::FitWidth),
    (keys(CTRL, Key::PageDown), Action::NextPage),
    (keys(CTRL, Key::PageUp), Action::PreviousPage),
    (keys(CTRL, Key::Home), Action::FirstPage),
    (keys(CTRL, Key::End), Action::LastPage),
    (keys(Modifiers::NONE, Key::PageDown), Action::NextScreen),
    (keys(Modifiers::NONE, Key::PageUp), Action::PreviousScreen),
];

impl Action {
    /// The key of its name in the translation files.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Exit => "file-exit",
            Self::ZoomIn => "view-zoom-in",
            Self::ZoomOut => "view-zoom-out",
            Self::ActualSize => "view-actual-size",
            Self::FitPage => "view-fit-page",
            Self::FitWidth => "view-fit-width",
            Self::NextScreen => "view-next-screen",
            Self::PreviousScreen => "view-previous-screen",
            Self::NextPage => "view-next-page",
            Self::PreviousPage => "view-previous-page",
            Self::FirstPage => "view-first-page",
            Self::LastPage => "view-last-page",
            Self::DocumentOptions => "document-options",
            Self::About => "help-about",
        }
    }

    /// The shortcut that menus show.
    pub(crate) fn shortcut(self) -> Option<KeyboardShortcut> {
        SHORTCUTS
            .iter()
            .find_map(|(keys, action)| (*action == self).then_some(*keys))
    }
}

/// Takes the shortcuts pressed since the last frame.
pub(crate) fn pressed(ctx: &egui::Context) -> Vec<Action> {
    // Page Up and Ctrl+Home belong to a text field while someone types in it.
    let typing = ctx.text_edit_focused();
    ctx.input_mut(|input| {
        SHORTCUTS
            .iter()
            .filter(|(keys, _)| !(typing && moves_in_text(keys.logical_key)))
            .filter(|(keys, _)| input.consume_shortcut(keys))
            .map(|(_, action)| *action)
            .collect()
    })
}

fn moves_in_text(key: Key) -> bool {
    matches!(key, Key::PageUp | Key::PageDown | Key::Home | Key::End)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_shortcut_hides_a_later_one() {
        for (index, (first, _)) in SHORTCUTS.iter().enumerate() {
            for (second, action) in &SHORTCUTS[index + 1..] {
                let hidden = first.logical_key == second.logical_key
                    && second.modifiers.matches_logically(first.modifiers);
                assert!(!hidden, "{action:?} never runs");
            }
        }
    }
}

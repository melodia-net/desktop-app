//! Everything a menu item or a keyboard shortcut can do.

use egui::{Key, KeyboardShortcut, Modifiers};
use melodia_model::{LineSide, LyricSide};

use crate::pagetext::TextAction;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    New,
    NewEmpty,
    Open,
    Save,
    SaveAs,
    ExportPdf,
    ExportAgain,
    ExportMarkdown,
    ExportAllPdfs,
    ExportWord,
    ExportPictures,
    ExportMusicXml,
    FileInfo,
    Print,
    Exit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Insert,
    Clear,
    DeleteMeasures,
    SelectAll,
    /// Starts the music, or stops it where it is.
    Play,
    Rewind,
    Preferences,
    SwitchView,
    PagesSingle,
    PagesFacing,
    PagesRows,
    ZoomIn,
    ZoomOut,
    /// One of the three zooms from the preferences.
    Zoom(usize),
    ZoomTo,
    FitPage,
    FitWidth,
    NextScreen,
    PreviousScreen,
    ScreenLeft,
    ScreenRight,
    NextPage,
    PreviousPage,
    FirstPage,
    LastPage,
    GoToPage,
    NextPart,
    PreviousPart,
    /// The part that was open before.
    LastPart,
    ManageParts,
    LinkAgain,
    PageFormat,
    FitMeasures,
    LockSystems,
    UnlockSystems,
    MeasuresUp,
    MeasuresDown,
    RenewLayout,
    BreakPage,
    BlankPages,
    SpaceSystems,
    DocumentOptions,
    LyricsWindow,
    /// Clicks give notes their words.
    ClickAssignment,
    /// Moves words on by a note, all of them or up to a note without one.
    LyricsLater,
    LyricsLaterToGap,
    LyricsEarlier,
    LyricsEarlierToGap,
    /// The number of the verse before one syllable.
    LyricNumber,
    /// Numbers before the first words of all lines of a kind.
    NumberVerses,
    NumberChoruses,
    NumberSections,
    /// The point of the syllable that is under its note.
    LyricText(LyricSide),
    /// The point of the note that the syllable is under.
    LyricNote(LyricSide),
    LyricUsualPlace,
    PlayChords,
    Text(TextAction),
    Mixer,
    About,
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

const fn keys(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// Finale's shortcuts, from docs/finale-features/keyboard-shortcuts.md. Ones
/// with more modifiers come first, because Ctrl also matches Ctrl+Alt.
const SHORTCUTS: &[(KeyboardShortcut, Action)] = &[
    (keys(CTRL_ALT, Key::A), Action::DocumentOptions),
    (keys(CTRL_ALT, Key::Period), Action::NextPart),
    (keys(CTRL_ALT, Key::Comma), Action::PreviousPart),
    (keys(CTRL_ALT, Key::Slash), Action::LastPart),
    (keys(CTRL_SHIFT, Key::S), Action::SaveAs),
    (keys(CTRL_SHIFT, Key::U), Action::RenewLayout),
    (keys(CTRL, Key::L), Action::LockSystems),
    (keys(CTRL, Key::M), Action::FitMeasures),
    (keys(CTRL, Key::N), Action::New),
    (keys(CTRL, Key::O), Action::Open),
    (keys(CTRL, Key::S), Action::Save),
    (keys(CTRL, Key::P), Action::Print),
    (keys(CTRL, Key::Z), Action::Undo),
    (keys(CTRL, Key::Y), Action::Redo),
    (keys(CTRL, Key::I), Action::Insert),
    (keys(CTRL, Key::A), Action::SelectAll),
    (keys(Modifiers::NONE, Key::Space), Action::Play),
    (keys(CTRL, Key::E), Action::SwitchView),
    (keys(CTRL, Key::Equals), Action::ZoomIn),
    (keys(CTRL, Key::Plus), Action::ZoomIn),
    (keys(CTRL, Key::Minus), Action::ZoomOut),
    (keys(CTRL, Key::Num0), Action::ZoomTo),
    (keys(CTRL, Key::Num1), Action::Zoom(0)),
    (keys(CTRL, Key::Num2), Action::Zoom(1)),
    (keys(CTRL, Key::Num3), Action::Zoom(2)),
    (keys(CTRL, Key::OpenBracket), Action::FitPage),
    (keys(CTRL, Key::CloseBracket), Action::FitWidth),
    (keys(CTRL, Key::PageDown), Action::NextPage),
    (keys(CTRL, Key::PageUp), Action::PreviousPage),
    (keys(CTRL, Key::Home), Action::FirstPage),
    (keys(CTRL, Key::End), Action::LastPage),
    (keys(Modifiers::NONE, Key::PageDown), Action::NextScreen),
    (keys(Modifiers::NONE, Key::PageUp), Action::PreviousScreen),
    (keys(Modifiers::NONE, Key::Home), Action::ScreenLeft),
    (keys(Modifiers::NONE, Key::End), Action::ScreenRight),
];

/// Shortcuts that arrive another way, only for the menus to show. The window
/// turns the first three into messages about the clipboard. The others belong
/// to the Selection tool.
const SHOWN: &[(KeyboardShortcut, Action)] = &[
    (keys(CTRL, Key::X), Action::Cut),
    (keys(CTRL, Key::C), Action::Copy),
    (keys(CTRL, Key::V), Action::Paste),
    (keys(Modifiers::NONE, Key::Backspace), Action::Clear),
    (keys(Modifiers::NONE, Key::Delete), Action::DeleteMeasures),
    (keys(Modifiers::NONE, Key::U), Action::UnlockSystems),
    (keys(Modifiers::NONE, Key::ArrowUp), Action::MeasuresUp),
    (keys(Modifiers::NONE, Key::ArrowDown), Action::MeasuresDown),
];

/// The keys that the Lyrics tool takes from the others while someone types.
pub(crate) const LYRIC_KEYS: &[(KeyboardShortcut, Action)] = &[
    (
        keys(CTRL_SHIFT, Key::OpenBracket),
        Action::LyricNote(LyricSide::Left),
    ),
    (
        keys(CTRL_SHIFT, Key::Quote),
        Action::LyricNote(LyricSide::Centre),
    ),
    (
        keys(CTRL_SHIFT, Key::CloseBracket),
        Action::LyricNote(LyricSide::Right),
    ),
    (
        keys(CTRL, Key::OpenBracket),
        Action::LyricText(LyricSide::Left),
    ),
    (keys(CTRL, Key::Quote), Action::LyricText(LyricSide::Centre)),
    (
        keys(CTRL, Key::CloseBracket),
        Action::LyricText(LyricSide::Right),
    ),
];

/// The keys that the Text tool takes from the others.
pub(crate) const TEXT_KEYS: &[(KeyboardShortcut, Action)] = &[
    (keys(CTRL_SHIFT, Key::B), Action::Text(TextAction::Bold)),
    (keys(CTRL_SHIFT, Key::I), Action::Text(TextAction::Italic)),
    (
        keys(CTRL_SHIFT, Key::U),
        Action::Text(TextAction::Underline),
    ),
    (
        keys(CTRL_SHIFT, Key::P),
        Action::Text(TextAction::Insert(crate::pagetext::PAGE_NUMBER)),
    ),
    (
        keys(CTRL, Key::OpenBracket),
        Action::Text(TextAction::Justify(LineSide::Left)),
    ),
    (
        keys(CTRL, Key::Quote),
        Action::Text(TextAction::Justify(LineSide::Centre)),
    ),
    (
        keys(CTRL, Key::CloseBracket),
        Action::Text(TextAction::Justify(LineSide::Right)),
    ),
];

impl Action {
    /// Whether it leaves the score alone, as zooming does.
    pub(crate) fn only_looks(self) -> bool {
        matches!(
            self,
            Self::SwitchView
                | Self::PagesSingle
                | Self::PagesFacing
                | Self::PagesRows
                | Self::ZoomIn
                | Self::ZoomOut
                | Self::Zoom(_)
                | Self::ZoomTo
                | Self::FitPage
                | Self::FitWidth
                | Self::NextScreen
                | Self::PreviousScreen
                | Self::ScreenLeft
                | Self::ScreenRight
                | Self::NextPage
                | Self::PreviousPage
                | Self::FirstPage
                | Self::LastPage
                | Self::GoToPage
                | Self::LyricsWindow
                | Self::About
        )
    }

    /// The key of its name in the translation files.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::New => "file-new",
            Self::NewEmpty => "file-new-empty",
            Self::Open => "file-open",
            Self::Save => "file-save",
            Self::SaveAs => "file-save-as",
            Self::ExportPdf => "file-export-pdf",
            Self::ExportAgain => "file-export-again",
            Self::ExportMarkdown => "file-export-markdown",
            Self::ExportAllPdfs => "file-export-all-pdfs",
            Self::ExportWord => "file-export-word",
            Self::ExportPictures => "file-export-pictures",
            Self::ExportMusicXml => "file-export-musicxml",
            Self::Print => "file-print",
            Self::FileInfo => "file-info",
            Self::Exit => "file-exit",
            Self::Undo => "edit-undo",
            Self::Redo => "edit-redo",
            Self::Cut => "edit-cut",
            Self::Copy => "edit-copy",
            Self::Paste => "edit-paste",
            Self::Insert => "edit-insert",
            Self::Clear => "edit-clear",
            Self::DeleteMeasures => "edit-delete-measures",
            Self::SelectAll => "edit-select-all",
            Self::Play => "play-start",
            Self::Rewind => "play-rewind",
            Self::Preferences => "edit-preferences",
            Self::Mixer => "mixer",
            Self::SwitchView => "view-scroll",
            Self::PagesSingle => "view-pages-single",
            Self::PagesFacing => "view-pages-facing",
            Self::PagesRows => "view-pages-rows",
            Self::ZoomIn => "view-zoom-in",
            Self::ZoomOut => "view-zoom-out",
            Self::Zoom(_) => "view-zoom-preset",
            Self::ZoomTo => "view-zoom-to",
            Self::FitPage => "view-fit-page",
            Self::FitWidth => "view-fit-width",
            Self::NextScreen => "view-next-screen",
            Self::PreviousScreen => "view-previous-screen",
            Self::ScreenLeft => "view-screen-left",
            Self::ScreenRight => "view-screen-right",
            Self::GoToPage => "view-go-to-page",
            Self::NextPage => "view-next-page",
            Self::PreviousPage => "view-previous-page",
            Self::FirstPage => "view-first-page",
            Self::LastPage => "view-last-page",
            Self::NextPart => "part-next",
            Self::PreviousPart => "part-previous",
            Self::LastPart => "part-last",
            Self::ManageParts => "parts-manage",
            Self::LinkAgain => "part-link-again",
            Self::PageFormat => "page-format",
            Self::FitMeasures => "layout-fit",
            Self::LockSystems => "layout-lock",
            Self::UnlockSystems => "layout-unlock",
            Self::MeasuresUp => "layout-up",
            Self::MeasuresDown => "layout-down",
            Self::RenewLayout => "layout-renew",
            Self::BreakPage => "layout-page-break",
            Self::BlankPages => "layout-blank-pages",
            Self::SpaceSystems => "layout-space",
            Self::DocumentOptions => "document-options",
            Self::LyricsWindow => "lyrics-window",
            Self::ClickAssignment => "lyrics-click",
            Self::LyricsLater => "lyrics-later",
            Self::LyricsLaterToGap => "lyrics-later-gap",
            Self::LyricsEarlier => "lyrics-earlier",
            Self::LyricsEarlierToGap => "lyrics-earlier-gap",
            Self::LyricNumber => "lyrics-number",
            Self::NumberVerses => "lyrics-number-verses",
            Self::NumberChoruses => "lyrics-number-choruses",
            Self::NumberSections => "lyrics-number-sections",
            Self::LyricText(LyricSide::Left) => "lyrics-text-left",
            Self::LyricText(LyricSide::Centre) => "lyrics-text-centre",
            Self::LyricText(LyricSide::Right) => "lyrics-text-right",
            Self::LyricNote(LyricSide::Left) => "lyrics-note-left",
            Self::LyricNote(LyricSide::Centre) => "lyrics-note-centre",
            Self::LyricNote(LyricSide::Right) => "lyrics-note-right",
            Self::LyricUsualPlace => "lyrics-usual-place",
            Self::PlayChords => "chords-play",
            Self::Text(action) => action.name(),
            Self::About => "help-about",
        }
    }

    /// The shortcut that menus show.
    pub(crate) fn shortcut(self) -> Option<KeyboardShortcut> {
        SHORTCUTS
            .iter()
            .chain(SHOWN)
            .chain(LYRIC_KEYS)
            .chain(TEXT_KEYS)
            .find_map(|(keys, action)| (*action == self).then_some(*keys))
    }
}

/// Takes the shortcuts pressed since the last frame.
pub(crate) fn pressed(ctx: &egui::Context, score_has_focus: bool) -> Vec<Action> {
    // Space also presses the button that has the focus.
    let has_space = score_has_focus || ctx.memory(|memory| memory.focused().is_none());
    // Page Up and Ctrl+Home belong to a text field while someone types in it.
    let typing = ctx.text_edit_focused();
    ctx.input_mut(|input| {
        if has_space {
            // Holding it down is still one press.
            input.events.retain(|event| {
                let egui::Event::Key { key, repeat, .. } = event else {
                    return true;
                };
                *key != Key::Space || !repeat
            });
        }
        // AltGr counts as Ctrl+Alt on Windows. It types € and more, but on many
        // keyboards it is also the only way to [ and ].
        let alt = input.modifiers.alt;
        SHORTCUTS
            .iter()
            .filter(|(keys, _)| {
                !alt || keys.modifiers.alt || (!typing && is_bracket(keys.logical_key))
            })
            .filter(|(keys, _)| has_space || keys.logical_key != Key::Space)
            .filter(|(keys, _)| !(typing && belongs_to_text(keys.logical_key)))
            .filter(|(keys, _)| input.consume_shortcut(keys))
            .map(|(_, action)| *action)
            .collect()
    })
}

fn is_bracket(key: Key) -> bool {
    matches!(key, Key::OpenBracket | Key::CloseBracket)
}

fn belongs_to_text(key: Key) -> bool {
    matches!(
        key,
        Key::PageUp | Key::PageDown | Key::Home | Key::End | Key::Z | Key::Y | Key::A
    )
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

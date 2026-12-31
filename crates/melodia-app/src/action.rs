//! Everything a menu item or a keyboard shortcut can do.

use egui::{Event, Key, KeyboardShortcut, Modifiers};
use melodia_model::LyricSide;

use crate::{
    feature::{self, OwnAction},
    shortcuts::{Keys, Place, Shortcuts},
    tool::{Choice, TOOLS, Tool},
};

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
    /// Adds a measure at the end.
    AddMeasure,
    /// Adds a measure before the selection.
    InsertMeasure,
    ChangeClef,
    ChangeKey,
    ChangeTime,
    OctaveUp,
    OctaveDown,
    StepUp,
    StepDown,
    /// Plays from the selection.
    PlayHere,
    /// Opens the ScoreManager at the selected staff.
    EditInstrument,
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
    Mixer,
    About,
    /// Opens the shortcut editor.
    Shortcuts,
    Tool(Tool),
    /// Puts the open tool on a function key.
    AssignTool(Key),
    /// What a feature brings along in its own file. New actions go there.
    Own(&'static OwnAction),
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

const fn keys(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// Finale's shortcuts, from docs/finale-features/keyboard-shortcuts.md.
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

/// These and those of the features.
fn all_shortcuts() -> impl Iterator<Item = (KeyboardShortcut, Action)> {
    let own = feature::actions();
    let own = own.filter_map(|action| Some((action.shortcut?, Action::Own(action))));
    // Ctrl also matches Ctrl+Alt, so the ones with more modifiers come first.
    let (first, last): (Vec<_>, Vec<_>) = SHORTCUTS
        .iter()
        .copied()
        .chain(own)
        .partition(|(keys, _)| keys.modifiers.alt || keys.modifiers.shift);
    first.into_iter().chain(last)
}

/// The window turns these into messages about the clipboard, so they are only
/// for the menus to show, and nobody can give them away.
const CLIPBOARD: [(KeyboardShortcut, Action); 3] = [
    (keys(CTRL, Key::X), Action::Cut),
    (keys(CTRL, Key::C), Action::Copy),
    (keys(CTRL, Key::V), Action::Paste),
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

impl Action {
    /// What the shortcut editor lists, besides the zooms and the tools. The keys
    /// of a selection have a place of their own.
    pub(crate) const ALL: &[Self] = &[
        Self::New,
        Self::NewEmpty,
        Self::Open,
        Self::Save,
        Self::SaveAs,
        Self::ExportPdf,
        Self::ExportAllPdfs,
        Self::ExportWord,
        Self::ExportPictures,
        Self::ExportMusicXml,
        Self::ExportMarkdown,
        Self::ExportAgain,
        Self::Print,
        Self::FileInfo,
        Self::Exit,
        Self::Undo,
        Self::Redo,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::Insert,
        Self::SelectAll,
        Self::AddMeasure,
        Self::InsertMeasure,
        Self::ChangeClef,
        Self::ChangeKey,
        Self::ChangeTime,
        Self::PlayHere,
        Self::EditInstrument,
        Self::FitMeasures,
        Self::LockSystems,
        Self::RenewLayout,
        Self::BreakPage,
        Self::BlankPages,
        Self::SpaceSystems,
        Self::Play,
        Self::Rewind,
        Self::Preferences,
        Self::Mixer,
        Self::SwitchView,
        Self::PagesSingle,
        Self::PagesFacing,
        Self::PagesRows,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::ZoomTo,
        Self::FitPage,
        Self::FitWidth,
        Self::NextScreen,
        Self::PreviousScreen,
        Self::ScreenLeft,
        Self::ScreenRight,
        Self::GoToPage,
        Self::NextPage,
        Self::PreviousPage,
        Self::FirstPage,
        Self::LastPage,
        Self::NextPart,
        Self::PreviousPart,
        Self::LastPart,
        Self::DocumentOptions,
        Self::ClickAssignment,
        Self::LyricsLater,
        Self::LyricsLaterToGap,
        Self::LyricsEarlier,
        Self::LyricsEarlierToGap,
        Self::LyricNumber,
        Self::NumberVerses,
        Self::NumberChoruses,
        Self::NumberSections,
        Self::LyricUsualPlace,
        Self::About,
        Self::Shortcuts,
    ];

    /// Whether it leaves the score alone, as zooming does.
    pub(crate) fn only_looks(self) -> bool {
        matches!(
            self,
            Self::Own(OwnAction {
                only_looks: true,
                ..
            }) | Self::SwitchView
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
                | Self::Shortcuts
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
            Self::AddMeasure => "edit-add-measure",
            Self::InsertMeasure => "edit-insert-measure",
            Self::ChangeClef => "context-clef",
            Self::ChangeKey => "context-key",
            Self::ChangeTime => "context-time",
            Self::OctaveUp => "context-octave-up",
            Self::OctaveDown => "context-octave-down",
            Self::StepUp => "context-step-up",
            Self::StepDown => "context-step-down",
            Self::PlayHere => "context-play",
            Self::EditInstrument => "context-instrument",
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
            Self::About => "help-about",
            Self::Shortcuts => "edit-shortcuts",
            Self::AssignTool(_) => "shortcuts-assign-tool",
            Self::Own(action) => action.name,
            Self::Tool(tool) => TOOLS
                .iter()
                .find(|item| item.choice == Choice::Tool(tool))
                .map_or("tool-selection", |item| item.name),
        }
    }

    /// The keys that belong to the clipboard, or to the Lyrics tool.
    pub(crate) fn fixed_keys(self) -> Option<Keys> {
        let mut all = CLIPBOARD.iter().chain(LYRIC_KEYS);
        let (keys, _) = all.find(|(_, action)| *action == self)?;
        Some(Keys::of(keys.logical_key, None, keys.modifiers))
    }

    /// What the built-in shortcuts do.
    pub(crate) fn usual(key: Key, modifiers: Modifiers) -> Option<Self> {
        let is_shift = modifiers.shift && !modifiers.command && !modifiers.alt;
        // Shift+F10 opens the menu of what is selected.
        if is_shift && (Key::F2..=Key::F12).contains(&key) && key != Key::F10 {
            return Some(Self::AssignTool(key));
        }
        // AltGr counts as Ctrl+Alt on Windows. It types € and more, but on many
        // keyboards it is also the only way to [ and ].
        let all = all_shortcuts().filter(|(keys, _)| {
            keys.logical_key == key
                && modifiers.matches_logically(keys.modifiers)
                && (!modifiers.alt || keys.modifiers.alt || is_bracket(key))
        });
        all.map(|(_, action)| action).next()
    }
}

/// Takes the shortcuts pressed since the last frame.
pub(crate) fn pressed(
    ctx: &egui::Context,
    score_has_focus: bool,
    shortcuts: &Shortcuts,
) -> Vec<Action> {
    // Space also presses the button that has the focus, and letters type.
    let has_plain = score_has_focus || ctx.memory(|memory| memory.focused().is_none());
    // Page Up and Ctrl+Home belong to a text field while someone types in it.
    let typing = ctx.text_edit_focused();
    ctx.input_mut(|input| {
        let mut all = Vec::new();
        input.events.retain(|event| {
            let Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
            } = event
            else {
                return true;
            };
            let keys = Keys::of(*key, *physical_key, *modifiers);
            let types = keys.is_plain() && (typing || is_own(*key, shortcuts, keys));
            if (types && !has_plain)
                || (typing && (belongs_to_text(*key) || (modifiers.alt && is_bracket(*key))))
            {
                return true;
            }
            let action = shortcuts.meaning(*key, *physical_key, *modifiers);
            // Holding it down is still one press.
            if !(*repeat && action == Some(Action::Play)) {
                all.extend(action);
            }
            action.is_none()
        });
        all
    })
}

/// Whether a plain key belongs to what has the focus, such as a button.
fn is_own(key: Key, shortcuts: &Shortcuts, keys: Keys) -> bool {
    key == Key::Space || shortcuts.is_changed(Place::Program, keys)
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
        let all: Vec<_> = all_shortcuts().collect();
        for (index, (first, _)) in all.iter().enumerate() {
            for (second, action) in &all[index + 1..] {
                let hidden = first.logical_key == second.logical_key
                    && second.modifiers.matches_logically(first.modifiers);
                assert!(!hidden, "{action:?} never runs");
            }
        }
    }
}

//! The menus of the right mouse button, with what suits the place.

use egui::{
    Context, Key, KeyboardShortcut, Modifiers, Popup, PopupCloseBehavior, Pos2, SetOpenCommand, Ui,
    Vec2,
};
use melodia_edit::{Command, NoteEdit, Refusal, Region, Stroke};
use melodia_model::{Alteration, Piece};

use crate::{App, action::Action, canvas::Touch, ink, tool::Tool};

/// What a menu is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum About {
    /// Selected music.
    Region,
    /// The note of Simple Entry.
    Note,
    /// The view, where there is no music.
    View,
}

/// An open menu.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ContextMenu {
    about: About,
    at: Pos2,
    /// It opens in this frame.
    is_new: bool,
    /// Whoever came with the keyboard goes on with it, from the first item.
    has_keys: bool,
}

const NONE: Modifiers = Modifiers::NONE;
const ALT: Modifiers = Modifiers::ALT;

/// What the menu of a note offers: names in the translation files, and keys.
const NOTE: &[&[(Stroke, &str, Modifiers, Key)]] = &[
    &[
        (
            Stroke::Accidental(Alteration::SHARP),
            "note-sharp",
            NONE,
            Key::Plus,
        ),
        (
            Stroke::Accidental(Alteration::FLAT),
            "note-flat",
            NONE,
            Key::Minus,
        ),
        (
            Stroke::Accidental(Alteration::NATURAL),
            "note-natural",
            NONE,
            Key::N,
        ),
        (Stroke::Respell, "context-respell", ALT, Key::E),
    ],
    &[
        (Stroke::Dot, "note-dot", NONE, Key::Period),
        (Stroke::Tie, "note-tie", NONE, Key::T),
        (Stroke::Grace, "note-grace", ALT, Key::G),
        (Stroke::FlipStem, "context-flip-stem", NONE, Key::L),
        (Stroke::Beam, "context-beam", NONE, Key::Slash),
    ],
    &[
        (Stroke::ToggleRest, "context-rest", NONE, Key::R),
        (Stroke::Hide, "context-hide", NONE, Key::H),
        (Stroke::Delete, "context-delete", NONE, Key::Delete),
    ],
];

const REGION: &[&[Action]] = &[
    &[Action::Cut, Action::Copy, Action::Paste, Action::Insert],
    &[Action::Clear, Action::DeleteMeasures, Action::InsertMeasure],
    &[
        Action::ChangeClef,
        Action::ChangeKey,
        Action::ChangeTime,
        Action::EditInstrument,
    ],
    &[
        Action::OctaveUp,
        Action::OctaveDown,
        Action::StepUp,
        Action::StepDown,
    ],
    &[Action::PlayHere, Action::SelectAll],
];

/// Takes the keys that open a menu: the menu key, and Shift+F10.
pub(crate) fn pressed(ctx: &Context) -> bool {
    ctx.input_mut(|input| {
        input.consume_key(NONE, Key::Menu) || input.consume_key(Modifiers::SHIFT, Key::F10)
    })
}

impl App {
    /// Opens the menu for what is under the mouse, and selects that.
    pub(crate) fn open_menu(&mut self, ctx: &Context, touch: Touch) {
        let Some(at) = ctx.input(|input| input.pointer.interact_pos()) else {
            return;
        };
        let about = if self.proof.is_some() {
            About::View
        } else if self.is_writing() {
            let hit = touch
                .spot
                .and_then(|spot| ink::hit(self.editor.document(), self.shown(), spot));
            match hit {
                Some(hit) => {
                    self.write(|simple, editor| simple.select_at(editor, hit.entry, hit.note));
                    About::Note
                }
                None => About::View,
            }
        } else if self.is_selecting() && self.select_for_menu(touch) {
            About::Region
        } else {
            About::View
        };
        self.context_menu = Some(ContextMenu {
            about,
            // Another click at the same place must not hit the menu, because two
            // of them zoom back.
            at: at + Vec2::splat(3.0),
            is_new: true,
            has_keys: false,
        });
    }

    /// Opens the menu for what is selected.
    pub(crate) fn open_menu_with_keys(&mut self, ctx: &Context) {
        let about = if self.is_writing() && self.simple.entry().is_some() {
            About::Note
        } else if self.is_selecting() && self.selected().is_some() {
            About::Region
        } else {
            About::View
        };
        self.context_menu = Some(ContextMenu {
            about,
            at: ctx.content_rect().center() - Vec2::splat(120.0),
            is_new: true,
            has_keys: true,
        });
    }

    pub(crate) fn show_context_menu(&mut self, ui: &Ui) {
        let Some(menu) = self.context_menu else {
            return;
        };
        let ctx = ui.ctx();
        let mut chosen = None;
        let mut stroke = None;
        let mut needs_focus = menu.has_keys;
        let id = egui::Id::unique("context-menu");
        let popup = Popup::new(id, ctx.clone(), menu.at, ui.layer_id())
            .kind(egui::PopupKind::Menu)
            .layout(egui::Layout::top_down_justified(egui::Align::Min))
            .style(egui::containers::menu::menu_style)
            .close_behavior(PopupCloseBehavior::CloseOnClick)
            .gap(0.0)
            .open_memory(menu.is_new.then_some(SetOpenCommand::Bool(true)));
        let shown = popup.show(|ui| {
            // The longest menu would not fit on a small screen.
            let height = ctx.content_rect().height() - 24.0;
            egui::ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| {
                    let first = match menu.about {
                        About::Region => self.items(ui, REGION, &mut chosen),
                        About::Note => self.strokes(ui, &mut stroke),
                        About::View => self.items(ui, &self.view_items(), &mut chosen),
                    };
                    // Nothing can be chosen yet while the menu finds its size.
                    if let Some(first) = first.filter(|_| ui.is_enabled() && needs_focus) {
                        ui.memory_mut(|memory| memory.request_focus(first));
                        needs_focus = false;
                    }
                });
        });
        if shown.is_none() {
            self.context_menu = None;
        } else if let Some(menu) = &mut self.context_menu {
            menu.is_new = false;
            menu.has_keys = needs_focus;
        }
        if let Some(stroke) = stroke {
            self.write(|simple, editor| simple.press(editor, stroke));
            ctx.request_repaint();
        }
        if let Some(action) = chosen {
            self.run(ctx, action);
            ctx.request_repaint();
        }
    }

    fn view_items(&self) -> Vec<&'static [Action]> {
        let mut items: Vec<&[Action]> = Vec::new();
        if !self.strips.is_empty() {
            items.push(&[Action::SwitchView]);
        }
        if !self.in_scroll_view() {
            items.push(&[Action::PagesSingle, Action::PagesFacing, Action::PagesRows]);
        }
        items.push(&[Action::FitPage, Action::FitWidth, Action::ZoomTo]);
        if self.proof.is_none() {
            items.push(&[Action::FileInfo, Action::ScoreManager]);
        }
        items
    }

    fn strokes(&self, ui: &mut Ui, chosen: &mut Option<Stroke>) -> Option<egui::Id> {
        let mut first = None;
        for (index, group) in NOTE.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            for (stroke, name, modifiers, key) in *group {
                let keys = self.name_of_keys(ui.ctx(), KeyboardShortcut::new(*modifiers, *key));
                let item = egui::Button::new(self.text.get(name)).shortcut_text(keys);
                let item = ui.add(item);
                first = first.or(Some(item.id));
                if item.clicked() {
                    *chosen = Some(*stroke);
                }
            }
        }
        first
    }

    fn piece_of(&self, region: &Region) -> Option<(&Piece, usize)> {
        let mut pieces = self.editor.document().pieces.iter();
        pieces.find_map(|piece| Some((piece, piece.measure_index(region.from.0)?)))
    }

    /// Does what the menu says about the selection.
    pub(crate) fn act_on_selection(&mut self, action: Action) {
        let region = self.selected().filter(|_| self.is_selecting());
        let Some(region) = region else {
            // New measures also go to the end.
            if action == Action::AddMeasure {
                self.add_measure();
            }
            return;
        };
        let tool = match action {
            Action::ChangeClef => Tool::Clef,
            Action::ChangeKey => Tool::KeySignature,
            Action::ChangeTime => Tool::TimeSignature,
            Action::AddMeasure => return self.add_measure(),
            Action::InsertMeasure => {
                let before = region.from.0;
                self.edit(&Command::InsertMeasures { before, count: 1 });
                return;
            }
            Action::OctaveUp => return self.transpose(&region, NoteEdit::Octaves(1)),
            Action::OctaveDown => return self.transpose(&region, NoteEdit::Octaves(-1)),
            Action::StepUp => return self.transpose(&region, NoteEdit::Steps(1)),
            Action::StepDown => return self.transpose(&region, NoteEdit::Steps(-1)),
            Action::EditInstrument => {
                let instrument = region.staves.first().and_then(|staff| {
                    let (piece, _) = self.piece_of(&region)?;
                    Some(piece.instrument_of(*staff)?.id)
                });
                self.score_manager.open_at(instrument);
                return;
            }
            Action::PlayHere => {
                let measure = self.piece_of(&region).map(|(_, index)| index);
                if let Some((player, measure)) = self.player.as_mut().zip(measure) {
                    player.play_from(self.editor.document(), measure);
                }
                return;
            }
            _ => return,
        };
        self.pick_tool(tool);
        self.open_signature();
    }

    fn transpose(&mut self, region: &Region, edit: NoteEdit) {
        let notes = region.notes(self.editor.document());
        if notes.is_empty() {
            self.refusal = Some(Refusal::NothingToDo);
        } else {
            self.edit(&Command::EditNotes { notes, edit });
        }
    }

    /// Adds a measure at the end of the piece where someone works.
    fn add_measure(&mut self) {
        let region = self.selected().filter(|_| self.is_selecting());
        let piece = region.and_then(|region| Some(self.piece_of(&region)?.0));
        let piece = piece.or_else(|| self.editor.document().pieces.first());
        if let Some(measure) = piece.and_then(|piece| piece.measures.last()) {
            let piece_of = measure.id;
            self.edit(&Command::AddMeasures { piece_of, count: 1 });
        }
    }

    /// Whether the menu has something to work on.
    pub(crate) fn can_act(&self, action: Action) -> bool {
        match action {
            Action::AddMeasure => self.proof.is_none(),
            Action::PlayHere if self.player.is_none() => false,
            _ => self.is_selecting() && self.selected().is_some(),
        }
    }
}

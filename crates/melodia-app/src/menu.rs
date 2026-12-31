//! The menu bar.

use egui::{Context, Key, ModifierNames, Modifiers, Ui, os::OperatingSystem};
use fluent_bundle::FluentArgs;

use crate::{
    App, NAME,
    action::Action,
    format,
    keys::KEYPAD_CHARACTERS,
    parts, score_manager, selecting,
    sheet::Arrangement,
    shortcuts::{Button, Keys},
    text::Text,
};

impl App {
    pub(crate) fn menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        let mut layout = None;
        egui::MenuBar::new().ui(ui, |ui| {
            // A browser tab is closed by the browser.
            let exit: &[Action] = if cfg!(target_arch = "wasm32") {
                &[]
            } else {
                &[Action::Exit]
            };
            ui.menu_button(self.text.get("menu-file"), |ui| {
                self.items(
                    ui,
                    &[&[Action::New, Action::NewEmpty, Action::Open]],
                    &mut chosen,
                );
                self.recent_files(ui);
                ui.separator();
                self.items(ui, &[&[Action::Save, Action::SaveAs]], &mut chosen);
                ui.menu_button(self.text.get("file-export"), |ui| {
                    let kinds = [
                        Action::ExportPdf,
                        Action::ExportAllPdfs,
                        Action::ExportWord,
                        Action::ExportPictures,
                        Action::ExportMarkdown,
                        Action::ExportMusicXml,
                    ];
                    self.items(ui, &[&kinds, &[Action::ExportAgain]], &mut chosen);
                });
                ui.separator();
                self.items(ui, &[&[Action::FileInfo]], &mut chosen);
                if self.printers.is_some() {
                    ui.separator();
                    self.items(ui, &[&[Action::Print]], &mut chosen);
                }
                if !exit.is_empty() {
                    ui.separator();
                    self.items(ui, &[exit], &mut chosen);
                }
            });
            ui.menu_button(self.text.get("menu-edit"), |ui| {
                self.items(
                    ui,
                    &[
                        &[Action::Undo, Action::Redo],
                        &[Action::Cut, Action::Copy, Action::Paste, Action::Insert],
                        &[Action::Clear, Action::DeleteMeasures],
                        &[Action::InsertMeasure, Action::AddMeasure],
                        &[Action::SelectAll],
                        &[Action::Shortcuts, Action::Preferences],
                    ],
                    &mut chosen,
                );
            });
            ui.menu_button(self.text.get("menu-utilities"), |ui| {
                let groups: &[&[Action]] = &[
                    &[Action::FitMeasures],
                    &[Action::MeasuresUp, Action::MeasuresDown],
                    &[Action::LockSystems, Action::UnlockSystems],
                    &[Action::BreakPage, Action::BlankPages],
                    &[Action::SpaceSystems, Action::RenewLayout],
                ];
                self.items(ui, groups, &mut chosen);
            });
            ui.menu_button(self.text.get("menu-document"), |ui| {
                if self.proof.is_some() {
                    self.items(ui, &[&[Action::DocumentOptions]], &mut chosen);
                    return;
                }
                ui.add_enabled_ui(self.has_parts(), |ui| {
                    ui.menu_button(self.text.get("part-open"), |ui| {
                        layout = self.layout_items(ui);
                    });
                });
                let step = [Action::NextPart, Action::PreviousPart, Action::LastPart];
                self.items(
                    ui,
                    &[
                        &[Action::Own(&format::PAGE_FORMAT)],
                        &step,
                        &[
                            Action::Own(&parts::MANAGE_PARTS),
                            Action::Own(&parts::LINK_AGAIN),
                        ],
                    ],
                    &mut chosen,
                );
            });
            let arrangements: &[Action] = if self.in_scroll_view() {
                &[]
            } else {
                &[Action::PagesSingle, Action::PagesFacing, Action::PagesRows]
            };
            let switch: &[Action] = if self.strips.all().is_empty() {
                &[]
            } else {
                &[Action::SwitchView]
            };
            let view: &[&[Action]] = &[
                switch,
                arrangements,
                &[
                    Action::ZoomIn,
                    Action::ZoomOut,
                    Action::Zoom(0),
                    Action::Zoom(1),
                    Action::Zoom(2),
                    Action::ZoomTo,
                ],
                &[Action::FitPage, Action::FitWidth],
                &[
                    Action::NextPage,
                    Action::PreviousPage,
                    Action::FirstPage,
                    Action::LastPage,
                    Action::GoToPage,
                ],
            ];
            ui.menu_button(self.text.get("menu-view"), |ui| {
                // The longest menu would not fit on a small screen.
                let below = ui.ctx().content_rect().bottom() - ui.next_widget_position().y;
                egui::ScrollArea::vertical()
                    .max_height(below - 16.0)
                    .show(ui, |ui| self.items(ui, view, &mut chosen));
            });
            self.lyrics_menu(ui, &mut chosen);
            ui.menu_button(self.text.get("menu-window"), |ui| {
                self.items(
                    ui,
                    &[&[Action::Own(&score_manager::SCORE_MANAGER)]],
                    &mut chosen,
                );
                ui.separator();
                self.palettes.menu(ui, &self.text);
                if self.player.is_some() {
                    ui.separator();
                    self.items(ui, &[&[Action::Mixer]], &mut chosen);
                }
            });
            ui.menu_button(self.text.get("menu-help"), |ui| {
                self.items(ui, &[&[Action::About]], &mut chosen);
            });
            if let Some(name) = self.test_build_name() {
                let end = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(end, |ui| ui.weak(name));
            }
        });
        if let Some(layout) = layout {
            self.stay();
            self.show_layout(layout);
        }
        if let Some(action) = chosen {
            self.run(ui.ctx(), action);
        }
    }

    pub(crate) fn test_build_name(&self) -> Option<String> {
        let mut values = FluentArgs::new();
        values.set("number", self.test_build?);
        Some(self.text.get_with("test-build", &values))
    }

    /// Shows menu items in groups, with their shortcuts, and returns the first
    /// one that can be chosen.
    pub(crate) fn items(
        &self,
        ui: &mut Ui,
        groups: &[&[Action]],
        chosen: &mut Option<Action>,
    ) -> Option<egui::Id> {
        let mut first = None;
        let keys = self.shortcut_names();
        let groups = groups.iter().filter(|group| !group.is_empty());
        for (index, group) in groups.enumerate() {
            if index > 0 {
                ui.separator();
            }
            for action in *group {
                let name = self.name_of(*action);
                let mut item = egui::Button::new(name);
                if let Some(on) = self.is_on(*action) {
                    item = egui::Button::selectable(on, self.name_of(*action));
                }
                if let Some(keys) = keys(*action) {
                    item = item.shortcut_text(name_of_keys(&self.text, ui.ctx(), keys));
                }
                let item = ui.add_enabled(self.is_possible(*action), item);
                if item.enabled() {
                    first = first.or(Some(item.id));
                }
                if item.clicked() {
                    *chosen = Some(*action);
                }
            }
        }
        first
    }

    /// Finds the keys that menus show for an action.
    fn shortcut_names(&self) -> impl Fn(Action) -> Option<Keys> {
        let shortcuts = &self.preferences.shortcuts;
        let program = shortcuts.list::<Action>();
        let selection = shortcuts.list::<selecting::Press>();
        move |action| {
            let own = program.iter().find(|(_, does)| *does == action);
            let run = selecting::Press::Run(action);
            let selected = selection.iter().find(|(_, does)| *does == run);
            action
                .fixed_keys()
                .or(own.map(|(keys, _)| *keys))
                .or(selected.map(|(keys, _)| *keys))
        }
    }

    fn name_of(&self, action: Action) -> String {
        let mut values = FluentArgs::new();
        values.set("app", NAME);
        if let Action::Zoom(index) = action {
            values.set("percent", self.preferences.zooms[index]);
        }
        self.text.get_with(action.name(), &values)
    }

    pub(crate) fn is_possible(&self, action: Action) -> bool {
        match action {
            Action::Undo => self.editor.undo_steps().len() > 0,
            Action::Redo => self.editor.redo_steps().len() > 0,
            Action::ExportAgain => !self.exported.is_empty() && self.round.is_none(),
            Action::ExportAllPdfs | Action::NextPart | Action::PreviousPart => self.has_parts(),
            Action::FitMeasures
            | Action::LockSystems
            | Action::UnlockSystems
            | Action::MeasuresUp
            | Action::MeasuresDown
            | Action::RenewLayout
            | Action::BreakPage
            | Action::BlankPages
            | Action::SpaceSystems => self.can_arrange(action),
            Action::LastPart => self.last_layout().is_some(),
            Action::Own(own) => (own.is_possible)(self),
            Action::Cut
            | Action::Copy
            | Action::Paste
            | Action::Insert
            | Action::Clear
            | Action::DeleteMeasures
            | Action::SelectAll => self.can_edit(action),
            Action::AddMeasure
            | Action::InsertMeasure
            | Action::ChangeClef
            | Action::ChangeKey
            | Action::ChangeTime
            | Action::OctaveUp
            | Action::OctaveDown
            | Action::StepUp
            | Action::StepDown
            | Action::PlayHere
            | Action::EditInstrument => self.can_act(action),
            Action::LyricsLater
            | Action::LyricsLaterToGap
            | Action::LyricsEarlier
            | Action::LyricsEarlierToGap => self.typed_entry().is_some(),
            Action::LyricNumber
            | Action::LyricText(_)
            | Action::LyricNote(_)
            | Action::LyricUsualPlace => self.has_typed_word(),
            _ => true,
        }
    }

    /// Whether a choice in the menu is the current one.
    pub(crate) fn is_on(&self, action: Action) -> Option<bool> {
        let arrangement = match action {
            Action::BreakPage => return Some(self.breaks_page()),
            Action::SwitchView => return Some(self.preferences.scroll_view),
            Action::Own(own) => return (own.is_on)(self),
            action if self.is_lyric_choice(action).is_some() => {
                return self.is_lyric_choice(action);
            }
            Action::ClickAssignment => return Some(self.is_assigning()),
            Action::Mixer => return self.player.as_ref().map(|player| player.mixer.is_open),
            Action::PagesSingle => Arrangement::Single,
            Action::PagesFacing => Arrangement::Facing,
            Action::PagesRows => Arrangement::Rows,
            _ => return None,
        };
        Some(self.preferences.arrangement == arrangement)
    }

    fn recent_files(&mut self, ui: &mut Ui) {
        let mut open = None;
        let recent = &self.preferences.recent;
        ui.add_enabled_ui(!recent.is_empty(), |ui| {
            ui.menu_button(self.text.get("file-recent"), |ui| {
                for path in recent {
                    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
                    if ui.button(name).on_hover_text(path).clicked() {
                        open = Some(path.clone());
                    }
                }
            });
        });
        if let Some(path) = open {
            self.load(&path);
        }
    }
}

/// The name of keys, as it is printed on them.
pub(crate) fn name_of_keys(text: &Text, ctx: &Context, keys: Keys) -> String {
    let mac = matches!(ctx.os(), OperatingSystem::Mac | OperatingSystem::IOS);
    let key = match keys.button {
        Button::Digit(digit) => digit.to_string(),
        Button::Keypad(index) => {
            let mut values = FluentArgs::new();
            values.set("key", &KEYPAD_CHARACTERS[index..=index]);
            text.get_with("key-keypad", &values)
        }
        Button::Key(key) => match key {
            Key::PageUp => text.get("key-page-up"),
            Key::PageDown => text.get("key-page-down"),
            Key::Home => text.get("key-home"),
            Key::End => text.get("key-end"),
            Key::Backspace => text.get("key-backspace"),
            Key::Delete => text.get("key-delete"),
            Key::Insert => text.get("key-insert"),
            Key::Enter => text.get("key-enter"),
            Key::Space => text.get("key-space"),
            Key::Tab => text.get("key-tab"),
            Key::ArrowUp => text.get("key-arrow-up"),
            Key::ArrowDown => text.get("key-arrow-down"),
            Key::ArrowLeft => text.get("key-arrow-left"),
            Key::ArrowRight => text.get("key-arrow-right"),
            key => key.symbol_or_name().to_owned(),
        },
    };
    let (names, plus) = if mac {
        (ModifierNames::SYMBOLS, "")
    } else {
        (ModifierNames::NAMES, "+")
    };
    let modifiers = Modifiers {
        alt: keys.alt,
        ctrl: keys.ctrl && !mac,
        shift: keys.shift,
        mac_cmd: keys.ctrl && mac,
        command: keys.ctrl,
    };
    let modifiers = names.format(&modifiers, mac);
    let modifiers = modifiers.replace("Shift", &text.get("key-shift"));
    if modifiers.is_empty() {
        key
    } else {
        format!("{modifiers}{plus}{key}")
    }
}

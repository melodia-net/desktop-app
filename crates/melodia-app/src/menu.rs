//! The menu bar.

use egui::{Context, Key, KeyboardShortcut, ModifierNames, Ui, os::OperatingSystem};
use fluent_bundle::FluentArgs;

use crate::{App, NAME, action::Action, sheet::Arrangement};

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
                        &[Action::SelectAll],
                        &[Action::Preferences],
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
                        &[Action::PageFormat],
                        &step,
                        &[Action::ManageParts, Action::LinkAgain],
                    ],
                    &mut chosen,
                );
            });
            let arrangements: &[Action] = if self.in_scroll_view() {
                &[]
            } else {
                &[Action::PagesSingle, Action::PagesFacing, Action::PagesRows]
            };
            let switch: &[Action] = if self.strips.is_empty() {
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
            self.chord_menu(ui, &mut chosen);
            self.text_menu(ui, &mut chosen);
            ui.menu_button(self.text.get("menu-window"), |ui| {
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

    /// Shows menu items in groups, with their shortcuts.
    pub(crate) fn items(&self, ui: &mut Ui, groups: &[&[Action]], chosen: &mut Option<Action>) {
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
                if let Some(shortcut) = action.shortcut() {
                    item = item.shortcut_text(self.name_of_keys(ui.ctx(), shortcut));
                }
                if ui.add_enabled(self.is_possible(*action), item).clicked() {
                    *chosen = Some(*action);
                }
            }
        }
    }

    fn name_of_keys(&self, ctx: &Context, shortcut: KeyboardShortcut) -> String {
        let key = match shortcut.logical_key {
            Key::PageUp => self.text.get("key-page-up"),
            Key::PageDown => self.text.get("key-page-down"),
            Key::ArrowUp => self.text.get("key-arrow-up"),
            Key::ArrowDown => self.text.get("key-arrow-down"),
            Key::Home => self.text.get("key-home"),
            Key::End => self.text.get("key-end"),
            Key::Backspace => self.text.get("key-backspace"),
            Key::Delete => self.text.get("key-delete"),
            key => key.symbol_or_name().to_owned(),
        };
        let mac = matches!(ctx.os(), OperatingSystem::Mac | OperatingSystem::IOS);
        let (names, plus) = if mac {
            (ModifierNames::SYMBOLS, "")
        } else {
            (ModifierNames::NAMES, "+")
        };
        let modifiers = names.format(&shortcut.modifiers, mac);
        if modifiers.is_empty() {
            key
        } else {
            format!("{modifiers}{plus}{key}")
        }
    }

    fn name_of(&self, action: Action) -> String {
        let mut values = FluentArgs::new();
        values.set("app", NAME);
        if let Action::Zoom(index) = action {
            values.set("percent", self.preferences.zooms[index]);
        }
        if let Action::Text(action) = action
            && let Some(number) = action.number()
        {
            values.set("number", number);
        }
        self.text.get_with(action.name(), &values)
    }

    fn is_possible(&self, action: Action) -> bool {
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
            Action::LinkAgain => !self.moved_in_part().is_empty(),
            Action::Cut
            | Action::Copy
            | Action::Paste
            | Action::Insert
            | Action::Clear
            | Action::DeleteMeasures
            | Action::SelectAll => self.can_edit(action),
            Action::LyricsLater
            | Action::LyricsLaterToGap
            | Action::LyricsEarlier
            | Action::LyricsEarlierToGap => self.typed_entry().is_some(),
            Action::LyricNumber
            | Action::LyricText(_)
            | Action::LyricNote(_)
            | Action::LyricUsualPlace => self.has_typed_word(),
            Action::Text(_) => self.can_do_text(action),
            _ => true,
        }
    }

    /// Whether a choice in the menu is the current one.
    fn is_on(&self, action: Action) -> Option<bool> {
        let arrangement = match action {
            Action::BreakPage => return Some(self.breaks_page()),
            Action::SwitchView => return Some(self.preferences.scroll_view),
            Action::Text(action) => return self.is_text_choice(action),
            Action::PlayChords => return Some(self.plays_chords()),
            Action::LyricsWindow => return Some(self.lyrics.is_open),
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

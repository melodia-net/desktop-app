//! The shortcut editor: which keys do what, in sets to copy, reset and share.

use egui::{ComboBox, Context, Event, Grid, Key, ScrollArea, TextEdit, Ui, WidgetInfo};
use fluent_bundle::FluentArgs;

use crate::{
    App, News, Notice,
    action::Action,
    commands::Does,
    dialog::{self, Button},
    feature::Feature,
    file::{Kind, Message, Written},
    keys,
    menu::name_of_keys,
    save::file_name,
    selecting,
    shortcuts::{Chosen, ENDING, Keys, Place, Set, Shortcuts, is_modifier},
    speedy,
    text::Text,
    tool::Tool,
};

const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 380.0;
const NAME_WIDTH: f32 = 280.0;

/// The dialog, open while it has a draft.
#[derive(Default)]
pub(crate) struct ShortcutEditor(Option<Draft>);

struct Draft {
    shortcuts: Shortcuts,
    place: Place,
    filter: String,
    /// The command that gets the next keys.
    waits: Option<String>,
    /// What to say about the last change.
    note: Option<Note>,
    /// What a copy of a built-in set is called.
    own_name: String,
}

enum Note {
    /// These keys did something else until now.
    Moved(Keys, String),
    /// These keys belong to the clipboard.
    Fixed,
    /// The file has no shortcuts.
    NotRead(String),
}

/// A command in the list.
struct Row {
    id: String,
    name: String,
    fixed: Option<Keys>,
    keys: Vec<Keys>,
}

/// What someone wants to do with a set.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wish {
    Copy,
    Remove,
    Reset,
    Import,
    Export,
}

fn rows<P: Does>(shortcuts: &Shortcuts, text: &Text) -> Vec<Row> {
    let list = shortcuts.list::<P>();
    let row = |named: crate::commands::Named<P>| {
        let own = list.iter().filter(|(_, does)| *does == named.does);
        Row {
            id: named.id(),
            name: named.name(text),
            fixed: named.does.fixed_keys(),
            keys: own.map(|(keys, _)| *keys).collect(),
        }
    };
    P::all().into_iter().map(row).collect()
}

impl Draft {
    fn rows(&self, text: &Text) -> Vec<Row> {
        let shortcuts = &self.shortcuts;
        match self.place {
            Place::Program => rows::<Action>(shortcuts, text),
            Place::Selection => rows::<selecting::Press>(shortcuts, text),
            Place::SimpleEntry => rows::<keys::Press>(shortcuts, text),
            Place::SpeedyEntry => rows::<speedy::Press>(shortcuts, text),
        }
    }

    fn assign(&mut self, keys: Keys, command: Option<&str>) {
        let (shortcuts, name) = (&mut self.shortcuts, self.own_name.as_str());
        match self.place {
            Place::Program => shortcuts.assign::<Action>(keys, command, name),
            Place::Selection => shortcuts.assign::<selecting::Press>(keys, command, name),
            Place::SimpleEntry => shortcuts.assign::<keys::Press>(keys, command, name),
            Place::SpeedyEntry => shortcuts.assign::<speedy::Press>(keys, command, name),
        }
    }

    /// Gives the keys to the command that waits for them.
    fn take(&mut self, keys: Keys, text: &Text) {
        let Some(command) = self.waits.take() else {
            return;
        };
        let mut rows = self.rows(text).into_iter();
        if rows.any(|row| row.fixed == Some(keys)) {
            self.note = Some(Note::Fixed);
            return;
        }
        let mut rows = self.rows(text).into_iter();
        let before = rows.find(|row| row.keys.contains(&keys));
        self.note = before
            .filter(|row| row.id != command)
            .map(|row| Note::Moved(keys, row.name));
        self.assign(keys, Some(&command));
    }

    fn sets(&mut self, ui: &mut Ui, text: &Text) -> Option<Wish> {
        let mut wish = None;
        ui.horizontal(|ui| {
            let label = ui.label(text.get("shortcuts-set"));
            let name = |shortcuts: &Shortcuts, set| match set {
                Chosen::Finale => text.get("shortcuts-finale"),
                Chosen::Laptop => text.get("shortcuts-laptop"),
                Chosen::Own(index) => shortcuts
                    .sets
                    .get(index)
                    .map_or(String::new(), |set| set.name.clone()),
            };
            let mut chosen = self.shortcuts.chosen;
            ComboBox::from_id_salt("set")
                .width(210.0)
                .selected_text(name(&self.shortcuts, chosen))
                .show_ui(ui, |ui| {
                    for set in self.shortcuts.all() {
                        ui.selectable_value(&mut chosen, set, name(&self.shortcuts, set));
                    }
                })
                .response
                .labelled_by(label.id);
            if chosen != self.shortcuts.chosen {
                self.shortcuts.chosen = chosen;
                self.note = None;
            }
            let is_own = self.shortcuts.own().is_some();
            let is_changed = is_own && !self.shortcuts.is_as_built_in();
            for (key, is_possible, does) in [
                ("shortcuts-copy", true, Wish::Copy),
                ("shortcuts-reset", is_changed, Wish::Reset),
                ("shortcuts-remove", is_own, Wish::Remove),
                ("shortcuts-import", true, Wish::Import),
                ("shortcuts-export", is_own, Wish::Export),
            ] {
                let button = egui::Button::new(text.get(key));
                if ui.add_enabled(is_possible, button).clicked() {
                    wish = Some(does);
                }
            }
        });
        if let Some(set) = self.shortcuts.own() {
            ui.horizontal(|ui| {
                let label = ui.label(text.get("shortcuts-name"));
                let field = TextEdit::singleline(&mut set.name).desired_width(210.0);
                ui.add(field).labelled_by(label.id);
            });
        }
        wish
    }

    fn list(&mut self, ui: &mut Ui, text: &Text) {
        let wanted = self.filter.trim().to_lowercase();
        let mut rows = self.rows(text);
        rows.retain(|row| {
            let mut keys = row.fixed.iter().chain(&row.keys);
            row.name.to_lowercase().contains(&wanted)
                || keys.any(|keys| {
                    let name = name_of_keys(text, ui.ctx(), *keys);
                    name.to_lowercase() == wanted
                })
        });
        let mut removed = None;
        let list = ScrollArea::vertical().max_height(HEIGHT).auto_shrink(false);
        let list = list.id_salt(("shortcuts", self.place));
        list.show(ui, |ui| {
            if rows.is_empty() {
                ui.weak(text.get("shortcuts-none"));
            }
            let grid = Grid::new(("shortcuts", self.place)).striped(true);
            grid.num_columns(2).show(ui, |ui| {
                for row in &rows {
                    let mut values = FluentArgs::new();
                    values.set("name", row.name.as_str());
                    ui.set_min_width(NAME_WIDTH);
                    ui.label(&row.name);
                    ui.horizontal(|ui| {
                        if let Some(keys) = row.fixed {
                            ui.weak(name_of_keys(text, ui.ctx(), keys));
                        }
                        for keys in &row.keys {
                            let name = name_of_keys(text, ui.ctx(), *keys);
                            let button = ui.button(format!("{name} ×"));
                            values.set("keys", name);
                            let name = text.get_with("shortcuts-take", &values);
                            button.widget_info(|| {
                                WidgetInfo::labeled(egui::Role::Button, true, &name)
                            });
                            if button.on_hover_text(&name).clicked() {
                                removed = Some(*keys);
                            }
                        }
                        if self.waits.as_ref() == Some(&row.id) {
                            ui.strong(text.get("shortcuts-press"));
                            return;
                        }
                        let button = ui.button("+");
                        let name = text.get_with("shortcuts-add", &values);
                        button.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &name));
                        if button.on_hover_text(&name).clicked() {
                            self.waits = Some(row.id.clone());
                            self.note = None;
                        }
                    });
                    ui.end_row();
                }
            });
        });
        if let Some(keys) = removed {
            self.waits = None;
            self.note = None;
            self.assign(keys, None);
        }
    }

    fn note(&self, ui: &mut Ui, text: &Text) {
        let mut values = FluentArgs::new();
        values.set("app", crate::NAME);
        let note = match &self.note {
            None => text.get("shortcuts-hint"),
            Some(Note::Fixed) => text.get("shortcuts-fixed"),
            Some(Note::Moved(keys, name)) => {
                values.set("keys", name_of_keys(text, ui.ctx(), *keys));
                values.set("name", name.as_str());
                text.get_with("shortcuts-moved", &values)
            }
            Some(Note::NotRead(name)) => {
                values.set("name", name.as_str());
                text.get_with("shortcuts-not-read", &values)
            }
        };
        if self.note.is_some() {
            ui.label(note);
        } else {
            ui.weak(note);
        }
    }
}

impl ShortcutEditor {
    /// Opens the dialog with the keys of a tool.
    pub(crate) fn open(&mut self, now: &Shortcuts, tool: Tool, text: &Text) {
        self.0 = Some(Draft {
            shortcuts: now.clone(),
            place: match tool {
                Tool::SimpleEntry => Place::SimpleEntry,
                Tool::SpeedyEntry => Place::SpeedyEntry,
                _ => Place::Program,
            },
            filter: String::new(),
            waits: None,
            note: None,
            own_name: text.get("shortcuts-own"),
        });
    }

    /// Takes the keys that someone presses for a command, before they do
    /// anything else.
    pub(crate) fn catch(&mut self, ctx: &Context, text: &Text) {
        let Some(draft) = self.0.as_mut().filter(|draft| draft.waits.is_some()) else {
            return;
        };
        let mut pressed = None;
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                match event {
                    Event::Key { key, .. } if is_modifier(*key) => {}
                    Event::Key {
                        key,
                        physical_key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    } => {
                        let keys = Keys::of(*key, *physical_key, *modifiers);
                        pressed = pressed.or(Some(Some(keys)));
                    }
                    Event::Key { .. } | Event::Text(_) => {}
                    Event::Copy | Event::Cut | Event::Paste(_) | Event::PasteImage(_) => {
                        pressed = pressed.or(Some(None));
                    }
                    _ => return true,
                }
                false
            });
        });
        match pressed {
            None => {}
            Some(Some(keys)) if keys.button == crate::shortcuts::Button::Key(Key::Escape) => {
                draft.waits = None;
            }
            Some(Some(keys)) => draft.take(keys, text),
            Some(None) => {
                draft.waits = None;
                draft.note = Some(Note::Fixed);
            }
        }
    }
}

pub(crate) const FEATURE: Feature = Feature {
    show: |app, ui| app.show_shortcuts(ui.ctx()),
    ..Feature::NONE
};

impl App {
    fn show_shortcuts(&mut self, ctx: &Context) {
        let Some(draft) = &mut self.shortcut_editor.0 else {
            return;
        };
        let text = &self.text;
        let mut wish = None;
        let pressed = dialog::show(ctx, text, "shortcuts", WIDTH, |ui| {
            wish = draft.sets(ui, text);
            ui.separator();
            ui.horizontal(|ui| {
                for (place, name) in Place::ALL {
                    let is_new = ui
                        .selectable_value(&mut draft.place, place, text.get(name))
                        .changed();
                    if is_new {
                        draft.waits = None;
                        draft.note = None;
                    }
                }
                dialog::row(ui, |ui| {
                    let name = text.get("shortcuts-search");
                    let field = TextEdit::singleline(&mut draft.filter)
                        .hint_text(&name)
                        .desired_width(170.0);
                    let field = ui.add(field);
                    ui.ctx()
                        .accesskit_node_builder(field.id, |node| node.set_label(name));
                });
            });
            draft.list(ui, text);
            draft.note(ui, text);
        });
        let Some(draft) = &mut self.shortcut_editor.0 else {
            return;
        };
        match wish {
            None => {}
            Some(Wish::Copy) => draft.shortcuts.copy(&draft.own_name),
            Some(Wish::Remove) => draft.shortcuts.remove(),
            Some(Wish::Reset) => draft.shortcuts.reset(),
            Some(Wish::Import) => {
                let mut inbox = self.inbox.clone();
                inbox.of_shortcuts = true;
                let kind = self.text.get("shortcuts-file");
                self.files.choose(&kind, &[ENDING], inbox);
            }
            Some(Wish::Export) => {
                if let Some(set) = draft.shortcuts.own() {
                    let contents = set.write();
                    let mut name = file_name(&set.name);
                    if name.is_empty() {
                        name = self.text.get("untitled");
                    }
                    let kind = Kind {
                        name: self.text.get("shortcuts-file"),
                        extension: ENDING,
                    };
                    let write = Box::new(move |_: &str| Ok(Written::new(contents)));
                    let mut inbox = self.inbox.clone();
                    inbox.of_shortcuts = true;
                    self.files.save_as(&name, vec![kind], write, inbox);
                }
            }
        }
        if wish.is_some() {
            draft.waits = None;
            draft.note = None;
        }
        if let Some(pressed) = pressed
            && let Some(draft) = self.shortcut_editor.0.take()
            && pressed == Button::Ok
        {
            self.preferences.shortcuts = draft.shortcuts;
        }
    }

    /// Takes a set of shortcuts from a file.
    pub(crate) fn receive_shortcuts(&mut self, name: String, contents: Result<Vec<u8>, Message>) {
        let contents = match contents {
            Ok(contents) => contents,
            Err(reason) => {
                self.notice = Some(Notice::Failed { name, reason });
                return;
            }
        };
        let set = Set::read(&contents);
        match (&mut self.shortcut_editor.0, set) {
            (Some(draft), Some(set)) => {
                draft.shortcuts.add(set);
                draft.note = None;
            }
            (Some(draft), None) => draft.note = Some(Note::NotRead(name)),
            // Someone closed the dialog before the file was there.
            (None, _) => {}
        }
    }

    /// Puts the open tool on a function key.
    pub(crate) fn assign_tool(&mut self, key: Key) {
        let tool = Action::Tool(self.tool).name();
        let keys = Keys::of(key, None, egui::Modifiers::NONE);
        let own = self.text.get("shortcuts-own");
        let shortcuts = &mut self.preferences.shortcuts;
        shortcuts.assign::<Action>(keys, Some(tool), &own);
        let name = format!("{} ({})", self.text.get(tool), key.name());
        self.news = Some(News::done("status-tool-key", &name));
    }
}

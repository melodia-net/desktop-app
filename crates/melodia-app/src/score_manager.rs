//! The ScoreManager: a window with all instruments of the score, which stays
//! open while someone works.

use std::ops::RangeInclusive;

use egui::{
    Align, ComboBox, Context, DragValue, Grid, Key, KeyboardShortcut, Layout, Modifiers,
    ScrollArea, TextEdit, Ui, Vec2,
};
use fluent_bundle::FluentArgs;
use melodia_edit::{Command, InstrumentEdit, Refusal, StaffEdit};
use melodia_model::{
    Clef, Instrument, InstrumentId, Interval, Piece, Sound, Staff, StaffAttributes,
};

use crate::{
    App,
    dialog::choose,
    feature::{Feature, OwnAction},
    instruments::{self, FAMILIES, INSTRUMENTS, Known},
    signing::CLEFS,
    text::Text,
};

const LIST_WIDTH: f32 = 230.0;
const DETAILS_WIDTH: f32 = 470.0;
const HEIGHT: f32 = 380.0;
const FIELD_WIDTH: f32 = 300.0;

/// Usual transpositions, from the sounding to the written pitch: steps,
/// semitones and names in the translation files.
const TRANSPOSITIONS: [(i32, i32, &str); 14] = [
    (0, 0, "transpose-none"),
    (1, 2, "transpose-b-flat"),
    (2, 3, "transpose-a"),
    (4, 7, "transpose-f"),
    (5, 9, "transpose-e-flat"),
    (3, 5, "transpose-g-alto"),
    (8, 14, "transpose-b-flat-low"),
    (12, 21, "transpose-e-flat-low"),
    (15, 26, "transpose-b-flat-lowest"),
    (-1, -2, "transpose-d"),
    (-2, -3, "transpose-e-flat-high"),
    (7, 12, "transpose-octave-low"),
    (-7, -12, "transpose-octave-high"),
    (-14, -24, "transpose-two-octaves-high"),
];
const STEPS: RangeInclusive<i32> = -28..=28;
const SEMITONES: RangeInclusive<i32> = -48..=48;

#[derive(Debug, Default)]
pub(crate) struct ScoreManager {
    pub(crate) is_open: bool,
    selected: Option<InstrumentId>,
    /// The names as someone types them. The score gets them afterwards, so that
    /// a name is one step to undo.
    names: Option<Names>,
    /// Whether to show the numbers of an unusual transposition.
    is_other: bool,
}

#[derive(Debug)]
struct Names {
    of: InstrumentId,
    name: String,
    short_name: String,
}

impl Names {
    fn new(instrument: &Instrument) -> Self {
        Self {
            of: instrument.id,
            name: instrument.name.to_plain(),
            short_name: instrument.short_name.to_plain(),
        }
    }

    /// What someone typed that the score does not have yet.
    fn changes(&self, piece: &Piece) -> Vec<Command> {
        let mut instruments = piece.instruments.iter();
        let Some(instrument) = instruments.find(|one| one.id == self.of) else {
            return Vec::new();
        };
        let mut edits = Vec::new();
        if self.name != instrument.name.to_plain() {
            let name = melodia_model::Text::plain(&self.name);
            edits.push(InstrumentEdit::Name(name));
        }
        if self.short_name != instrument.short_name.to_plain() {
            let name = melodia_model::Text::plain(&self.short_name);
            edits.push(InstrumentEdit::ShortName(name));
        }
        let instrument = self.of;
        let command = |edit| Command::EditInstrument { instrument, edit };
        edits.into_iter().map(command).collect()
    }
}

/// What the window asks for.
#[derive(Debug)]
enum Wish {
    Change(Vec<Command>),
    Add(&'static Known),
}

impl ScoreManager {
    /// Opens the window with the settings of an instrument.
    pub(crate) fn open_at(&mut self, instrument: Option<InstrumentId>) {
        self.is_open = true;
        self.selected = instrument.or(self.selected);
    }

    /// Another score has other instruments.
    pub(crate) fn forget(&mut self) {
        *self = Self {
            is_open: self.is_open,
            ..Self::default()
        };
    }

    fn show(&mut self, ctx: &Context, text: &Text, piece: &Piece) -> Vec<Wish> {
        let mut wishes = Vec::new();
        let is_there = |id: &InstrumentId| piece.instruments.iter().any(|one| one.id == *id);
        if self.selected.is_none_or(|id| !is_there(&id)) {
            self.selected = piece.instruments.first().map(|one| one.id);
        }
        let mut is_open = self.is_open;
        egui::Window::new(text.get("manager-title"))
            .id(egui::Id::unique("score-manager"))
            .open(&mut is_open)
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().center() - Vec2::new(360.0, 240.0))
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    let size = Vec2::new(LIST_WIDTH, HEIGHT);
                    let layout = Layout::top_down(Align::Min);
                    ui.allocate_ui_with_layout(size, layout, |ui| {
                        self.list(ui, text, piece, &mut wishes);
                    });
                    ui.separator();
                    let size = Vec2::new(DETAILS_WIDTH, HEIGHT);
                    ui.allocate_ui_with_layout(size, layout, |ui| {
                        ui.set_min_size(size);
                        let mut instruments = piece.instruments.iter();
                        let selected = instruments.find(|one| Some(one.id) == self.selected);
                        if let Some(instrument) = selected {
                            self.details(ui, text, piece, instrument, &mut wishes);
                        }
                    });
                });
            });
        self.is_open = is_open;
        wishes
    }

    fn list(&mut self, ui: &mut Ui, text: &Text, piece: &Piece, wishes: &mut Vec<Wish>) {
        ui.set_width(LIST_WIDTH);
        ui.strong(text.get("manager-instruments"));
        let list = ScrollArea::vertical()
            .id_salt("instruments")
            .max_height(HEIGHT - 84.0);
        list.auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, instrument) in piece.instruments.iter().enumerate() {
                let name = name_of(text, instrument, index);
                ui.push_id(instrument.id, |ui| {
                    let is_on = self.selected == Some(instrument.id);
                    if ui.selectable_label(is_on, name).clicked() {
                        self.selected = Some(instrument.id);
                    }
                });
            }
        });
        if let Some(known) = library(ui, text, "manager-add") {
            wishes.push(Wish::Add(known));
        }
        let count = piece.instruments.len();
        let selected = self.selected;
        let place = piece
            .instruments
            .iter()
            .position(|one| Some(one.id) == selected);
        let (Some(instrument), Some(place)) = (selected, place) else {
            return;
        };
        ui.horizontal(|ui| {
            let mut button = |can: bool, name, command| {
                let button = egui::Button::new(text.get(name));
                if ui.add_enabled(can, button).clicked() {
                    wishes.push(Wish::Change(vec![command]));
                }
            };
            let move_to = |to| Command::MoveInstrument { instrument, to };
            button(place > 0, "manager-up", move_to(place.saturating_sub(1)));
            button(place + 1 < count, "manager-down", move_to(place + 1));
            let remove = Command::RemoveInstruments(vec![instrument]);
            button(count > 1, "manager-remove", remove);
        });
    }

    fn details(
        &mut self,
        ui: &mut Ui,
        text: &Text,
        piece: &Piece,
        instrument: &Instrument,
        wishes: &mut Vec<Wish>,
    ) {
        let edit = |edit| {
            let instrument = instrument.id;
            Wish::Change(vec![Command::EditInstrument { instrument, edit }])
        };
        let known = instruments::guess(text, instrument);
        let grid = Grid::new("details").num_columns(2).spacing([12.0, 10.0]);
        grid.show(ui, |ui| {
            self.names(ui, text, piece, instrument, wishes);

            let label = ui.label(text.get("manager-sound"));
            if let Some(sound) = choose_sound(ui, text, label.id, instrument.sound) {
                wishes.push(edit(InstrumentEdit::Sound(sound)));
            }
            ui.end_row();

            let now = instrument.transposition;
            if let Some(new) = self.transposition(ui, text, now) {
                wishes.push(edit(InstrumentEdit::Transposition(new)));
            }
            if let Some((low, high)) = known.and_then(|known| known.range) {
                let mut values = FluentArgs::new();
                values.set("low", note_name(text, low));
                values.set("high", note_name(text, high));
                ui.label(text.get("manager-range"));
                ui.label(text.get_with("manager-range-notes", &values));
                ui.end_row();
            }
        });
        if let Some(known) = library(ui, text, "manager-change") {
            wishes.push(edit(InstrumentEdit::Become(known.for_score(text, None))));
        }
        ui.separator();
        ScrollArea::vertical().id_salt("staves").show(ui, |ui| {
            let staves = instrument.staves.iter();
            let staves = staves.filter_map(|id| piece.staff(*id));
            for (index, staff) in staves.enumerate() {
                let mut values = FluentArgs::new();
                values.set("number", index + 1);
                if instrument.staves.len() > 1 {
                    ui.strong(text.get_with("manager-staff", &values));
                }
                if let Some(edit) = ui.push_id(staff.id, |ui| edit_staff(ui, text, staff)).inner {
                    let staff = staff.id;
                    wishes.push(Wish::Change(vec![Command::EditStaff { staff, edit }]));
                }
            }
        });
    }

    fn names(
        &mut self,
        ui: &mut Ui,
        text: &Text,
        piece: &Piece,
        instrument: &Instrument,
        wishes: &mut Vec<Wish>,
    ) {
        if let Some(names) = self.names.take_if(|names| names.of != instrument.id) {
            wishes.push(Wish::Change(names.changes(piece)));
            self.is_other = false;
        }
        let names = self.names.get_or_insert_with(|| Names::new(instrument));
        let fields = [
            ("manager-name", &mut names.name),
            ("manager-short-name", &mut names.short_name),
        ];
        let (mut is_typing, mut is_done) = (false, false);
        for (name, field) in fields {
            let label = ui.label(text.get(name));
            let field = TextEdit::singleline(field)
                .id_salt((name, instrument.id))
                .desired_width(FIELD_WIDTH);
            let field = ui.add(field).labelled_by(label.id);
            is_typing |= field.has_focus();
            is_done |= field.lost_focus();
            ui.end_row();
        }
        if is_done {
            wishes.push(Wish::Change(names.changes(piece)));
        } else if !is_typing {
            // Someone may have undone a name.
            *names = Names::new(instrument);
        }
    }

    fn transposition(&mut self, ui: &mut Ui, text: &Text, now: Interval) -> Option<Interval> {
        let label = ui.label(text.get("manager-transposition"));
        let place = TRANSPOSITIONS
            .iter()
            .position(|(steps, semitones, _)| (now.steps, now.semitones) == (*steps, *semitones));
        let before = place.filter(|_| !self.is_other);
        let mut chosen = before;
        let all = (0..TRANSPOSITIONS.len()).map(Some).chain([None]);
        choose(ui, "transposition", label.id, &mut chosen, all, |index| {
            text.get(index.map_or("manager-other", |index: usize| TRANSPOSITIONS[index].2))
        });
        ui.end_row();
        let mut new = now;
        if chosen != before {
            self.is_other = chosen.is_none();
            if let Some(index) = chosen {
                let (steps, semitones, _) = TRANSPOSITIONS[index];
                new = Interval { steps, semitones };
            }
        } else if chosen.is_none() {
            ui.label("");
            ui.horizontal(|ui| {
                let fields = [
                    (&mut new.steps, STEPS, "manager-steps"),
                    (&mut new.semitones, SEMITONES, "manager-semitones"),
                ];
                for (value, range, name) in fields {
                    let field = DragValue::new(value).range(range).speed(0.1);
                    let field = ui.add(field.update_while_editing(false));
                    let label = ui.label(text.get(name));
                    field.labelled_by(label.id);
                }
            });
            ui.end_row();
        }
        (new != now).then_some(new)
    }
}

/// The clef and the lines of a staff.
fn edit_staff(ui: &mut Ui, text: &Text, staff: &Staff) -> Option<StaffEdit> {
    let mut edit = None;
    let grid = Grid::new("staff").num_columns(2).spacing([12.0, 10.0]);
    grid.show(ui, |ui| {
        let label = ui.label(text.get("manager-clef"));
        let is_known = |clef: Clef| CLEFS.iter().find(|(known, _)| *known == clef);
        let mut clef = staff.clef;
        let all = CLEFS.iter().map(|(clef, _)| *clef);
        choose(ui, "clef", label.id, &mut clef, all, |clef| {
            text.get(is_known(clef).map_or("manager-other", |(_, name)| name))
        });
        if clef != staff.clef {
            edit = Some(StaffEdit::Clef(clef));
        }
        ui.end_row();

        let label = ui.label(text.get("manager-lines"));
        let mut lines = staff.attributes.lines;
        let field = DragValue::new(&mut lines).range(0..=10).speed(0.05);
        ui.add(field.update_while_editing(false))
            .labelled_by(label.id);
        if lines != staff.attributes.lines {
            edit = Some(StaffEdit::Attributes(StaffAttributes {
                lines,
                ..staff.attributes.clone()
            }));
        }
        ui.end_row();
    });
    edit
}

/// A menu with every known instrument by family.
fn library(ui: &mut Ui, text: &Text, name: &str) -> Option<&'static Known> {
    let mut chosen = None;
    ui.menu_button(text.get(name), |ui| {
        for (family, heading) in FAMILIES {
            ui.menu_button(text.get(heading), |ui| {
                for known in INSTRUMENTS.iter().filter(|known| known.family == family) {
                    if ui.button(known.name(text)).clicked() {
                        chosen = Some(known);
                    }
                }
            });
        }
    });
    chosen
}

fn choose_sound(ui: &mut Ui, text: &Text, label: egui::Id, now: Sound) -> Option<Sound> {
    let name = |sound| match sound {
        Sound::Program(program) => text.get(&format!("sound-{program}")),
        Sound::Percussion => text.get("sound-percussion"),
        Sound::Unset => text.get("sound-unset"),
    };
    let mut sound = now;
    ComboBox::from_id_salt("sound")
        .height(420.0)
        .width(FIELD_WIDTH)
        .selected_text(name(now))
        .show_ui(ui, |ui| {
            for program in 0..128 {
                if program % 8 == 0 {
                    ui.weak(text.get(&format!("sound-group-{}", program / 8)));
                }
                let value = Sound::Program(program);
                ui.selectable_value(&mut sound, value, name(value));
            }
            ui.separator();
            let value = Sound::Percussion;
            ui.selectable_value(&mut sound, value, name(value));
        })
        .response
        .labelled_by(label);
    (sound != now).then_some(sound)
}

/// The name of an instrument, or its number when it has none.
pub(crate) fn name_of(text: &Text, instrument: &Instrument, index: usize) -> String {
    let name = instrument.name.to_plain();
    let name = name.trim();
    if name.is_empty() {
        let mut values = FluentArgs::new();
        values.set("number", index + 1);
        return text.get_with("play-instrument", &values);
    }
    // Some names have several lines.
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The name of a MIDI key, such as C4.
fn note_name(text: &Text, key: u8) -> String {
    const NAMES: [(&str, Option<&str>); 12] = [
        ("pitch-c", None),
        ("pitch-c", Some("pitch-sharp")),
        ("pitch-d", None),
        ("pitch-e", Some("pitch-flat")),
        ("pitch-e", None),
        ("pitch-f", None),
        ("pitch-f", Some("pitch-sharp")),
        ("pitch-g", None),
        ("pitch-a", Some("pitch-flat")),
        ("pitch-a", None),
        ("pitch-b", Some("pitch-flat")),
        ("pitch-b", None),
    ];
    let (step, sign) = NAMES[usize::from(key % 12)];
    let mut values = FluentArgs::new();
    values.set("note", text.get(step));
    if let Some(sign) = sign {
        values.set("note", text.get_with(sign, &values));
    }
    let octave = i32::from(key / 12) - 1;
    values.set("octave", octave);
    // In France, middle C is do 3.
    values.set("french", octave - 1);
    text.get_with("manager-note", &values)
}

/// The commands that add an instrument where an orchestral score has it, and
/// its place.
fn add(text: &Text, piece: &Piece, known: &'static Known) -> (Vec<Command>, usize) {
    let all: Vec<Option<&Known>> = piece
        .instruments
        .iter()
        .map(|one| instruments::guess(text, one))
        .collect();
    let place = |known: &Known| INSTRUMENTS.iter().position(|other| other.key == known.key);
    let is_before = |other: &Option<&Known>| other.is_some_and(|one| place(one) <= place(known));
    let at = all.iter().rposition(is_before).map_or(0, |at| at + 1);
    let is_family = |at: &usize| {
        let other = all.get(*at).copied().flatten();
        other.is_some_and(|one| one.family == known.family)
    };
    let beside = [at.wrapping_sub(1), at].into_iter().find(is_family);

    let mut commands = Vec::new();
    let same: Vec<&Instrument> = (piece.instruments.iter().zip(&all))
        .filter_map(|(one, other)| (*other == Some(known)).then_some(one))
        .collect();
    if let [only] = same[..] {
        // The first violin gets its number when the second one comes.
        let (usual, first) = (known.for_score(text, None), known.for_score(text, Some(1)));
        let instrument = only.id;
        let mut rename = |edit| commands.push(Command::EditInstrument { instrument, edit });
        if only.name.to_plain() == usual.name {
            rename(InstrumentEdit::Name(melodia_model::Text::plain(first.name)));
        }
        if only.short_name.to_plain() == usual.short_name {
            let name = melodia_model::Text::plain(first.short_name);
            rename(InstrumentEdit::ShortName(name));
        }
    }
    let number = (!same.is_empty()).then_some(same.len() + 1);
    commands.push(Command::AddInstrument {
        piece: piece.id,
        at,
        instrument: known.for_score(text, number),
        beside: beside.map(|at| piece.instruments[at].id),
    });
    (commands, at)
}

pub(crate) const SCORE_MANAGER: OwnAction = OwnAction {
    shortcut: Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::K)),
    ..OwnAction::new("window-score-manager", |app, _| {
        app.score_manager.is_open = !app.score_manager.is_open;
    })
};

pub(crate) const FEATURE: Feature = Feature {
    actions: &[&SCORE_MANAGER],
    show: |app, ui| app.show_score_manager(ui.ctx()),
    forget: |app| app.score_manager.forget(),
    ..Feature::NONE
};

impl App {
    fn show_score_manager(&mut self, ctx: &Context) {
        if !self.score_manager.is_open {
            self.take_names();
            return;
        }
        let Some(piece) = self.editor.document().pieces.first() else {
            return;
        };
        for wish in self.score_manager.show(ctx, &self.text, piece) {
            match wish {
                Wish::Change(commands) => {
                    self.change_score(&commands);
                }
                Wish::Add(known) => {
                    let Some(piece) = self.editor.document().pieces.first() else {
                        continue;
                    };
                    let (commands, at) = add(&self.text, piece, known);
                    if self.change_score(&commands) {
                        let piece = self.editor.document().pieces.first();
                        let new = piece.and_then(|piece| piece.instruments.get(at));
                        self.score_manager.selected = new.map(|one| one.id);
                    }
                }
            }
            // The score is laid out again before it is shown.
            ctx.request_repaint();
        }
    }

    /// Gives the score the names that someone is still typing, before it is
    /// saved or anything else happens to it.
    pub(crate) fn take_names(&mut self) {
        let piece = self.editor.document().pieces.first();
        if let Some((names, piece)) = self.score_manager.names.take().zip(piece) {
            let commands = names.changes(piece);
            self.change_score(&commands);
        }
    }

    /// Changes the score in one step, and tells whether that worked.
    pub(crate) fn change_score(&mut self, commands: &[Command]) -> bool {
        if commands.is_empty() {
            return false;
        }
        self.store_typed();
        let result = self.editor.run_all(commands);
        self.refusal = result.as_ref().err().copied();
        // Nothing to do is no failure, as when a name stays the same.
        self.refusal
            .take_if(|reason| *reason == Refusal::NothingToDo);
        let Ok(done) = result else {
            return false;
        };
        self.simple.refresh(&self.editor);
        self.speedy.refresh(&self.editor);
        self.score_changed(done.changed);
        self.refresh_typing();
        true
    }
}

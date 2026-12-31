//! The Clef, Key Signature and Time Signature tools.
//!
//! They select measures like the Selection tool. A double-click opens a dialog,
//! and a click with a key held writes what is assigned to that key.

use std::collections::BTreeMap;

use egui::{Color32, Context, Event, Key, Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2};
use fluent_bundle::FluentArgs;
use melodia_edit::{Command, Extent, KeyNotes, Region};
use melodia_engrave::Page;
use melodia_model::{
    Barline, Clef, ClefSign, Document, Fraction, KeyChange, KeySignature, MeasureId, Mode,
    NoteValue, Piece, StaffId, Step, TimePart, TimeSignature, TimeSymbol,
};
use serde::{Deserialize, Serialize};

use crate::{
    App,
    canvas::{Gesture, Touch},
    dialog::{self, Button},
    ink,
    keys::{KEYPAD, digit},
    page,
    text::Text,
    tool::Tool,
};

/// What one of the tools writes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Signature {
    Clef(Clef),
    Key(KeySignature, Notes),
    Time { time: TimeSignature, rebar: bool },
}

/// What happens to the notes in a new key. The choices keep their own settings
/// while another one is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Notes {
    way: Way,
    up: bool,
    respell: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Way {
    Transpose,
    Keep,
    KeepLines,
}

impl Notes {
    const UP: Self = Self {
        way: Way::Transpose,
        up: true,
        respell: false,
    };

    fn choice(self) -> KeyNotes {
        match self.way {
            Way::Transpose => KeyNotes::Transpose { up: self.up },
            Way::Keep if self.respell => KeyNotes::Respell,
            Way::Keep => KeyNotes::Keep,
            Way::KeepLines => KeyNotes::KeepLines,
        }
    }
}

/// The clefs to choose from, with the keys of their names.
pub(crate) const CLEFS: [(Clef, &str); 18] = {
    const fn small(clef: Clef, octave: i8) -> Clef {
        Clef { octave, ..clef }
    }
    const fn c(line: i8) -> Clef {
        Clef::new(ClefSign::C, line)
    }
    [
        (Clef::TREBLE, "clef-treble"),
        (Clef::ALTO, "clef-alto"),
        (Clef::TENOR, "clef-tenor"),
        (Clef::BASS, "clef-bass"),
        (Clef::PERCUSSION, "clef-percussion"),
        (small(Clef::TREBLE, -1), "clef-treble-low"),
        (small(Clef::BASS, -1), "clef-bass-low"),
        (Clef::new(ClefSign::F, 3), "clef-baritone"),
        (c(2), "clef-mezzo-soprano"),
        (c(1), "clef-soprano"),
        (c(5), "clef-baritone-c"),
        (Clef::new(ClefSign::G, 1), "clef-french-violin"),
        (Clef::new(ClefSign::F, 5), "clef-sub-bass"),
        (small(Clef::TREBLE, 1), "clef-treble-high"),
        (small(Clef::BASS, 1), "clef-bass-high"),
        (small(Clef::TREBLE, 2), "clef-treble-higher"),
        (small(Clef::BASS, -2), "clef-bass-lower"),
        (Clef::new(ClefSign::Tab, 3), "clef-tablature"),
    ]
};

/// The lower numbers of a time signature.
const UNITS: [(NoteValue, &str); 7] = [
    (NoteValue::Whole, "1"),
    (NoteValue::Half, "2"),
    (NoteValue::Quarter, "4"),
    (NoteValue::Eighth, "8"),
    (NoteValue::N16th, "16"),
    (NoteValue::N32nd, "32"),
    (NoteValue::N64th, "64"),
];

/// Signatures on keys, by the name of the tool and the key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Metatools(BTreeMap<String, Signature>);

impl Metatools {
    fn id(tool: Tool, key: char) -> Option<String> {
        let tool = match tool {
            Tool::Clef => "clef",
            Tool::KeySignature => "key",
            Tool::TimeSignature => "time",
            _ => return None,
        };
        Some(format!("{tool} {key}"))
    }

    fn assign(&mut self, tool: Tool, key: char, signature: Signature) {
        if let Some(id) = Self::id(tool, key) {
            self.0.insert(id, signature);
        }
    }

    fn get(&self, tool: Tool, key: char) -> Option<Signature> {
        let own = Self::id(tool, key).and_then(|id| self.0.get(&id));
        own.cloned().or_else(|| usual(tool, key))
    }
}

/// What is on a key before someone assigns it: the same as in Finale.
fn usual(tool: Tool, key: char) -> Option<Signature> {
    let place = |keys: &str| keys.chars().position(|one| one == key);
    match tool {
        Tool::Clef => {
            let clef = CLEFS.get(place("12345678BCA9 EF  H")?)?.0;
            Some(Signature::Clef(clef))
        }
        Tool::KeySignature => {
            let (mode, from_flats) = match place("UYTREWQ81234567") {
                Some(place) => (Mode::Major, place),
                None => (Mode::Minor, place("MNBVCXZASDFGHJK")?),
            };
            let fifths = i8::try_from(from_flats).ok()? - 7;
            Some(Signature::Key(KeySignature { fifths, mode }, Notes::UP))
        }
        Tool::TimeSignature => {
            let (counts, unit): (&[u16], _) = match key {
                '0' => (&[12], NoteValue::Quarter),
                '1'..='9' => (&[u16::from(key as u8 - b'0')], NoteValue::Quarter),
                'Q' => (&[1], NoteValue::Eighth),
                'W' => (&[2], NoteValue::Eighth),
                'E' => (&[3], NoteValue::Eighth),
                'R' => (&[4], NoteValue::Eighth),
                'T' => (&[3, 2], NoteValue::Eighth),
                'Y' => (&[6], NoteValue::Eighth),
                'U' => (&[4, 3], NoteValue::Eighth),
                'I' => (&[8], NoteValue::Eighth),
                'O' => (&[9], NoteValue::Eighth),
                'P' => (&[12], NoteValue::Eighth),
                'A' => (&[1], NoteValue::Half),
                'S' | 'X' => (&[2], NoteValue::Half),
                'D' => (&[3], NoteValue::Half),
                'F' => (&[4], NoteValue::Half),
                'C' => (&[4], NoteValue::Quarter),
                _ => return None,
            };
            let mut time = TimeSignature::new(counts[0], unit);
            time.parts[0].counts = counts.to_vec();
            if matches!(key, 'C' | 'X') {
                time.symbol = short(&time)?;
            }
            Some(Signature::Time { time, rebar: true })
        }
        _ => None,
    }
}

/// What a key does in these tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Open,
    Assign(char),
}

/// The key that writes the same as the last time.
const AGAIN: char = '-';

/// The letter or digit of a key, or [`AGAIN`]. Digits go by their place, as in
/// the other tools.
fn character(key: Key, physical: Option<Key>) -> Option<char> {
    if let Some(digit) = digit(key, physical) {
        return char::from_digit(u32::try_from(digit).ok()?, 10);
    }
    if key == Key::Minus || key == KEYPAD[11] {
        return Some(AGAIN);
    }
    let mut name = key.name().chars();
    let letter = name.next().filter(|_| name.next().is_none())?;
    letter.is_ascii_uppercase().then_some(letter)
}

/// Takes the keys that these tools know, and keeps track of the one that is
/// held.
fn pressed(ctx: &Context, held: &mut Option<char>) -> Vec<Press> {
    ctx.input_mut(|input| {
        if !input.focused {
            *held = None;
        }
        let mut all = Vec::new();
        input.events.retain(|event| {
            let Event::Key {
                key,
                physical_key,
                pressed,
                repeat,
                modifiers,
            } = event
            else {
                return true;
            };
            if modifiers.command || modifiers.alt {
                return true;
            }
            if *key == Key::Enter && *pressed && !modifiers.shift {
                all.push(Press::Open);
                return false;
            }
            let Some(character) = character(*key, *physical_key) else {
                return true;
            };
            match (*pressed, modifiers.shift) {
                (false, _) if *held == Some(character) => *held = None,
                (false, _) => {}
                (true, _) if *repeat => {}
                (true, true) if character == AGAIN => {}
                (true, true) => all.push(Press::Assign(character)),
                (true, false) => *held = Some(character),
            }
            false
        });
        all
    })
}

/// A dialog of one of the tools while it is open.
pub(crate) struct Signing {
    purpose: Purpose,
    draft: Signature,
    time: TimeChooser,
    reach: Reach,
    /// The last measure, counted from 0.
    last: usize,
    clefs: ClefChooser,
    preview: Preview,
}

enum Purpose {
    Change(Target),
    Assign(char),
}

/// Where a signature goes.
#[derive(Clone, Debug)]
struct Target {
    staves: Vec<StaffId>,
    from: (MeasureId, Fraction),
    extent: Extent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    Through,
    End,
    Next,
}

/// An empty measure with a signature, laid out like the score itself.
fn preview(signature: &Signature) -> Vec<Page> {
    let clef = match signature {
        Signature::Clef(clef) => *clef,
        _ => Clef::TREBLE,
    };
    let mut document = Document::with_instrument("", &[clef], 1);
    let Some(piece) = document.pieces.first_mut() else {
        return Vec::new();
    };
    let shows_time = matches!(signature, Signature::Time { .. });
    for staff in &mut piece.staves {
        staff.attributes.rests = false;
        staff.attributes.barlines = false;
        staff.attributes.time_signatures = shows_time;
    }
    if let Some(measure) = piece.measures.first_mut() {
        measure.barline = Barline::Normal;
        match signature {
            Signature::Clef(_) => {}
            Signature::Key(key, _) => {
                measure.key = Some(KeyChange {
                    key: *key,
                    hidden: false,
                });
            }
            Signature::Time { time, .. } => measure.time = Some(time.clone()),
        }
    }
    melodia_engrave::strips(&document)
}

/// Draws the start of a preview in an area.
fn paint(ui: &Ui, area: Rect, pages: &[Page], scale: f32, color: Color32) {
    let Some(page) = pages.first() else {
        return;
    };
    let Some(measure) = page.measures.first() else {
        return;
    };
    let Some(staff) = measure.staves.first() else {
        return;
    };
    let points = |length: melodia_model::Length| page::inches(length.to_inches(), scale);
    let middle = points(staff.top + staff.space * 2);
    let left = points(measure.top_left.x);
    let corner = area.left_center() + vec2(4.0 - left, -middle);
    let paper = Rect::from_min_size(corner, page::size(page, scale));
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    page::paint_in(&painter, paper, &page.instructions, scale, color);
}

impl Signing {
    fn new(purpose: Purpose, draft: Signature, last: usize) -> Self {
        let reach = match &purpose {
            Purpose::Change(target) if target.extent != Extent::Next => Reach::Through,
            _ => Reach::Next,
        };
        let time = match &draft {
            Signature::Time { time, .. } => TimeChooser::new(time),
            _ => TimeChooser::new(&TimeSignature::default()),
        };
        Self {
            purpose,
            draft,
            time,
            reach,
            last,
            clefs: ClefChooser::default(),
            preview: Preview::default(),
        }
    }

    /// Shows the dialog. Returns whether to keep what was chosen, once someone
    /// decided.
    fn show(&mut self, ctx: &Context, text: &Text, piece: Option<&Piece>) -> Option<bool> {
        let (name, width) = match &self.draft {
            Signature::Clef(_) => ("change-clef", 440.0),
            Signature::Key(..) => ("key-signature", 460.0),
            Signature::Time { .. } => ("time-signature", 380.0),
        };
        let pressed = dialog::show(ctx, text, name, width, |ui| {
            if let Purpose::Assign(key) = self.purpose {
                let mut values = FluentArgs::new();
                values.set("key", key.to_string());
                ui.label(text.get_with("signature-assign", &values));
                ui.add_space(6.0);
            }
            match &mut self.draft {
                Signature::Clef(clef) => self.clefs.show(ui, text, clef),
                Signature::Key(..) => self.keys(ui, text),
                Signature::Time { .. } => self.times(ui, text),
            }
            if let (Purpose::Change(target), Some(piece)) = (&self.purpose, piece) {
                ui.separator();
                let first = piece.measure_index(target.from.0).unwrap_or(0);
                region(ui, text, piece, first, &mut self.reach, &mut self.last);
            }
        })?;
        // A time signature that is not one cannot be kept.
        let is_time = matches!(self.draft, Signature::Time { .. });
        if pressed == Button::Ok && is_time && !self.time.is_valid() {
            return None;
        }
        Some(pressed == Button::Ok)
    }

    fn preview(&mut self, ui: &mut Ui) {
        self.preview.show(ui, &self.draft);
    }

    fn keys(&mut self, ui: &mut Ui, text: &Text) {
        self.preview(ui);
        let Signature::Key(key, notes) = &mut self.draft else {
            return;
        };
        choose_key(ui, text, key);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.radio_value(&mut notes.way, Way::Transpose, text.get("key-transpose"));
            let options = [(true, "key-up"), (false, "key-down")];
            if two(ui, text, "key-direction", options, &mut notes.up) {
                notes.way = Way::Transpose;
            }
        });
        ui.horizontal(|ui| {
            ui.radio_value(&mut notes.way, Way::Keep, text.get("key-keep"));
            let options = [(false, "key-chromatically"), (true, "key-enharmonically")];
            if two(ui, text, "key-spelling", options, &mut notes.respell) {
                notes.way = Way::Keep;
            }
        });
        ui.radio_value(&mut notes.way, Way::KeepLines, text.get("key-keep-lines"));
    }

    fn times(&mut self, ui: &mut Ui, text: &Text) {
        self.preview(ui);
        let Signature::Time { time, rebar } = &mut self.draft else {
            return;
        };
        self.time.show(ui, text, time);
        ui.checkbox(rebar, text.get("time-rebar"));
    }
}

/// Shows the clefs to choose from, drawn on small staves.
#[derive(Default)]
pub(crate) struct ClefChooser(Vec<Vec<Page>>);

impl ClefChooser {
    pub(crate) fn show(&mut self, ui: &mut Ui, text: &Text, chosen: &mut Clef) {
        const COLUMNS: usize = 6;
        if self.0.is_empty() {
            let clefs = CLEFS.iter();
            let clefs = clefs.map(|(clef, _)| preview(&Signature::Clef(*clef)));
            self.0 = clefs.collect();
        }
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        for (row, pages) in CLEFS.chunks(COLUMNS).zip(self.0.chunks(COLUMNS)) {
            ui.horizontal(|ui| {
                for ((clef, name), pages) in row.iter().zip(pages) {
                    let is_on = clef == chosen;
                    let (area, button) = ui.allocate_exact_size(vec2(69.0, 74.0), Sense::click());
                    let name = text.get(name);
                    button.widget_info(|| {
                        WidgetInfo::selected(Role::RadioButton, true, is_on, &name)
                    });
                    let button = button.on_hover_text(&name);
                    let visuals = ui.style().interact_selectable(&button, is_on);
                    ui.painter().rect(
                        area,
                        visuals.corner_radius,
                        visuals.weak_bg_fill,
                        visuals.bg_stroke,
                        egui::StrokeKind::Inside,
                    );
                    paint(ui, area.shrink(3.0), pages, 1.0, visuals.text_color());
                    if button.clicked() {
                        *chosen = *clef;
                    }
                }
            });
        }
        let name = CLEFS.iter().find(|(clef, _)| clef == chosen);
        ui.label(name.map_or(String::new(), |(_, name)| text.get(name)));
    }
}

/// Shows what was chosen on a staff.
#[derive(Default)]
struct Preview(Option<(Signature, Vec<Page>)>);

impl Preview {
    fn show(&mut self, ui: &mut Ui, signature: &Signature) {
        if self.0.as_ref().is_none_or(|(old, _)| old != signature) {
            self.0 = Some((signature.clone(), preview(signature)));
        }
        let size = vec2(ui.available_width(), 96.0);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter()
            .rect_filled(area, 4.0, ui.visuals().extreme_bg_color);
        if let Some((_, pages)) = &self.0 {
            let color = ui.visuals().text_color();
            paint(ui, area.shrink(6.0), pages, 1.5, color);
        }
    }
}

/// Lets someone choose a key.
pub(crate) fn choose_key(ui: &mut Ui, text: &Text, key: &mut KeySignature) {
    ui.horizontal(|ui| {
        // As Finale's arrows: up adds a sharp, down a flat.
        for (sign, step, name) in [("↓", -1, "key-more-flats"), ("↑", 1, "key-more-sharps")] {
            let fifths = key.fifths + step;
            let is_possible = (-7..=7).contains(&fifths);
            let button = ui.add_enabled(is_possible, egui::Button::new(sign));
            let name = text.get(name);
            button.widget_info(|| WidgetInfo::labeled(Role::Button, is_possible, &name));
            if button.on_hover_text(name).clicked() {
                key.fifths = fifths;
            }
        }
        let label = text.get("key-choice");
        let choice = egui::ComboBox::from_id_salt("key")
            .width(170.0)
            .height(420.0)
            .selected_text(key_name(text, *key))
            .show_ui(ui, |ui| {
                for fifths in (-7..=7).rev() {
                    let other = KeySignature { fifths, ..*key };
                    ui.selectable_value(key, other, key_name(text, other));
                }
            });
        choice.response.widget_info(|| {
            WidgetInfo::labeled(
                Role::ComboBox,
                true,
                format!("{label}: {}", key_name(text, *key)),
            )
        });
        for (mode, name) in [
            (Mode::Major, "key-mode-major"),
            (Mode::Minor, "key-mode-minor"),
        ] {
            ui.radio_value(&mut key.mode, mode, text.get(name));
        }
    });
}

/// Lets someone choose a time signature.
pub(crate) struct TimeChooser {
    /// The upper number as it is typed: `3+2` too.
    beats: String,
    fresh: bool,
}

impl TimeChooser {
    pub(crate) fn new(time: &TimeSignature) -> Self {
        Self {
            beats: beats(time),
            fresh: true,
        }
    }

    /// Whether what was typed is a time signature.
    pub(crate) fn is_valid(&self) -> bool {
        counts(&self.beats).is_some()
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, text: &Text, time: &mut TimeSignature) {
        let mut unit = time
            .parts
            .first()
            .map_or(NoteValue::Quarter, |part| part.unit);
        ui.horizontal(|ui| {
            let common = [
                (2, NoteValue::Half),
                (2, NoteValue::Quarter),
                (3, NoteValue::Quarter),
                (4, NoteValue::Quarter),
                (5, NoteValue::Quarter),
                (3, NoteValue::Eighth),
                (6, NoteValue::Eighth),
                (9, NoteValue::Eighth),
                (12, NoteValue::Eighth),
            ];
            for (count, below) in common {
                let name = format!("{count}/{}", number(below));
                let is_on = self.beats == count.to_string() && unit == below;
                if ui.selectable_label(is_on, name).clicked() {
                    self.beats = count.to_string();
                    unit = below;
                }
            }
        });
        egui::Grid::new("time").num_columns(2).show(ui, |ui| {
            let label = ui.label(text.get("time-beats"));
            ui.horizontal(|ui| {
                let id = egui::Id::unique("time-beats");
                let field = egui::TextEdit::singleline(&mut self.beats)
                    .id(id)
                    .desired_width(80.0);
                let mut output = field.show(ui);
                if std::mem::take(&mut self.fresh) {
                    // Ready to type over.
                    output.response.request_focus();
                    let all = egui::text::CCursorRange::select_all(&output.galley);
                    output.state.cursor.set_char_range(Some(all));
                    output.state.store(ui.ctx(), id);
                }
                let field = output.response.response.labelled_by(label.id);
                field.on_hover_text(text.get("time-beats-help"));
                if counts(&self.beats).is_none() {
                    ui.colored_label(ui.visuals().error_fg_color, text.get("time-beats-help"));
                }
            });
            ui.end_row();
            let label = ui.label(text.get("time-unit"));
            egui::ComboBox::from_id_salt("time-unit")
                .width(80.0)
                .selected_text(number(unit))
                .show_ui(ui, |ui| {
                    for (value, name) in UNITS {
                        ui.selectable_value(&mut unit, value, name);
                    }
                })
                .response
                .labelled_by(label.id);
            ui.end_row();
        });
        // One with more parts, such as 2/4 + 3/8, stays until someone changes it.
        let old = (beats(time), time.parts.first().map(|part| part.unit));
        let is_new = old != (self.beats.clone(), Some(unit));
        if let Some(counts) = counts(&self.beats).filter(|_| is_new) {
            let symbol = std::mem::take(&mut time.symbol);
            time.parts = vec![TimePart { counts, unit }];
            time.symbol = match (short(time), symbol) {
                (Some(short), old) if old == TimeSymbol::Common || old == TimeSymbol::Cut => short,
                (_, TimeSymbol::Common | TimeSymbol::Cut) => TimeSymbol::Numbers,
                (_, old) => old,
            };
        }
        let short = short(time);
        let mut is_short = short.is_some() && time.symbol == short.clone().unwrap_or_default();
        let name = text.get("time-abbreviate");
        let check = ui.add_enabled(short.is_some(), egui::Checkbox::new(&mut is_short, name));
        if check.changed() {
            time.symbol = short.filter(|_| is_short).unwrap_or_default();
        }
    }
}

/// A choice between two things.
fn two(
    ui: &mut Ui,
    text: &Text,
    label: &str,
    options: [(bool, &str); 2],
    value: &mut bool,
) -> bool {
    let name = |value: bool| {
        let found = options.iter().find(|(own, _)| *own == value);
        found.map_or(String::new(), |(_, name)| text.get(name))
    };
    let old = *value;
    let choice = egui::ComboBox::from_id_salt(label)
        .width(130.0)
        .selected_text(name(old))
        .show_ui(ui, |ui| {
            for (own, _) in options {
                ui.selectable_value(value, own, name(own));
            }
        });
    let label = text.get(label);
    choice.response.widget_info(|| {
        WidgetInfo::labeled(Role::ComboBox, true, format!("{label}: {}", name(old)))
    });
    *value != old
}

/// Asks how far a signature holds.
fn region(
    ui: &mut Ui,
    text: &Text,
    piece: &Piece,
    first: usize,
    reach: &mut Reach,
    last: &mut usize,
) {
    let numbers = piece.measure_numbers();
    let number = |index: usize| {
        let number = numbers.get(index).copied().flatten();
        number.map_or_else(|| "–".to_owned(), |number| number.to_string())
    };
    let mut values = FluentArgs::new();
    values.set("number", number(first));
    let get = |name: &str| text.get_with(name, &values);
    ui.label(text.get("region"));
    ui.horizontal(|ui| {
        ui.radio_value(reach, Reach::Through, get("region-through"));
        let end = piece.measures.len().saturating_sub(1);
        let read = |typed: &str| {
            let typed: i32 = typed.trim().parse().ok()?;
            let found = (first..=end).find(|index| numbers[*index] == Some(typed))?;
            u32::try_from(found).ok().map(f64::from)
        };
        let field = egui::DragValue::new(last)
            .range(first..=end)
            .speed(0.1)
            .custom_formatter(|index, _| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "it is the index of a measure"
                )]
                number(index as usize)
            })
            .custom_parser(read);
        let field = ui.add(field);
        let name = text.get("region-last");
        let label = format!("{name} {}", number(*last));
        field.widget_info(|| WidgetInfo::labeled(Role::SpinButton, true, &label));
        if field.changed() {
            *reach = Reach::Through;
        }
    });
    ui.radio_value(reach, Reach::End, get("region-end"));
    ui.radio_value(reach, Reach::Next, get("region-next"));
}

fn number(unit: NoteValue) -> &'static str {
    let found = UNITS.iter().find(|(value, _)| *value == unit);
    found.map_or("?", |(_, name)| name)
}

/// The counts of a time signature as someone types them.
fn beats(time: &TimeSignature) -> String {
    let counts = time.parts.iter().flat_map(|part| &part.counts);
    let counts: Vec<_> = counts.map(u16::to_string).collect();
    counts.join("+")
}

fn counts(typed: &str) -> Option<Vec<u16>> {
    let counts = typed.split('+').map(|count| {
        let count: u16 = count.trim().parse().ok()?;
        (1..=99).contains(&count).then_some(count)
    });
    let counts: Vec<_> = counts.collect::<Option<_>>()?;
    (counts.len() <= 8).then_some(counts)
}

/// The letter that can stand for a time signature.
fn short(time: &TimeSignature) -> Option<TimeSymbol> {
    let [part] = time.parts.as_slice() else {
        return None;
    };
    match (part.counts.as_slice(), part.unit) {
        ([4], NoteValue::Quarter) => Some(TimeSymbol::Common),
        ([2], NoteValue::Half) => Some(TimeSymbol::Cut),
        _ => None,
    }
}

/// The name of a key, such as "B flat minor".
fn key_name(text: &Text, key: KeySignature) -> String {
    const STEPS: [Step; 7] = [
        Step::F,
        Step::C,
        Step::G,
        Step::D,
        Step::A,
        Step::E,
        Step::B,
    ];
    let (mode, name) = match key.mode {
        Mode::Major => (0, "key-major"),
        Mode::Minor => (3, "key-minor"),
    };
    // F is the start of the row of fifths, one before C.
    let place = i32::from(key.fifths) + 1 + mode;
    let step = usize::try_from(place.rem_euclid(7)).map_or(Step::C, |index| STEPS[index]);
    let note = text.get(match step {
        Step::C => "pitch-c",
        Step::D => "pitch-d",
        Step::E => "pitch-e",
        Step::F => "pitch-f",
        Step::G => "pitch-g",
        Step::A => "pitch-a",
        Step::B => "pitch-b",
    });
    let mut values = FluentArgs::new();
    values.set("note", note.clone());
    let note = match place.div_euclid(7) {
        0 => note,
        1.. => text.get_with("pitch-sharp", &values),
        _ => text.get_with("pitch-flat", &values),
    };
    values.set("note", note);
    text.get_with(name, &values)
}

impl App {
    /// Whether one of these tools is in hand.
    pub(crate) fn is_signing(&self) -> bool {
        let is_own = matches!(
            self.tool,
            Tool::Clef | Tool::KeySignature | Tool::TimeSignature
        );
        is_own && self.proof.is_none()
    }

    pub(crate) fn press_signature(&mut self, ctx: &Context) {
        for press in pressed(ctx, &mut self.held) {
            self.stay();
            match press {
                Press::Open => self.open_signature(),
                Press::Assign(key) => {
                    let draft = self.preferences.metatools.get(self.tool, key);
                    let draft = draft.or_else(|| self.current_signature(None));
                    if let Some(draft) = draft {
                        self.held = None;
                        self.signing = Some(Signing::new(Purpose::Assign(key), draft, 0));
                    }
                }
            }
        }
    }

    pub(crate) fn touch_signature(&mut self, touch: Touch) {
        let is_click = matches!(touch.gesture, Gesture::Click | Gesture::DoubleClick);
        if let Some(key) = self.held
            && is_click
        {
            // The second half of a double-click has nothing more to do.
            if touch.gesture == Gesture::Click
                && let Some(signature) = self.preferences.metatools.get(self.tool, key)
                && let Some(target) = self.target(touch)
            {
                self.sign(&signature, &target);
            }
            return;
        }
        if touch.gesture != Gesture::DoubleClick {
            return self.touch_selection(touch);
        }
        self.select_clicked(touch);
        self.open_signature();
    }

    /// Where a click with a key held writes.
    fn target(&self, touch: Touch) -> Option<Target> {
        let document = self.editor.document();
        let corner = ink::corner(document, self.shown(), touch.spot?)?;
        let region = self.selecting.region(&self.editor);
        let is_in = |region: &Region| {
            let part = region.part_of(document, corner.measure);
            let covers = |(from, to)| from <= corner.at && corner.at < to;
            region.staves.contains(&corner.staff) && part.is_some_and(covers)
        };
        // A single measure is often still selected from the click before.
        let target = region.filter(is_in).map(|region| self.target_of(region));
        if let Some(target) = target.filter(|target| target.extent != Extent::Next) {
            return Some(target);
        }
        // A clef goes between the notes where someone clicks.
        let from = if self.tool == Tool::Clef {
            ink::between(document, self.shown(), touch.spot?)?
        } else {
            (corner.measure, Fraction::ZERO)
        };
        Some(Target {
            staves: vec![corner.staff],
            from,
            extent: Extent::Next,
        })
    }

    /// A single whole measure means everything up to the next change.
    fn target_of(&self, region: Region) -> Target {
        let document = self.editor.document();
        let is_single = region.from.0 == region.to.0 && region.is_whole_measures(document);
        Target {
            extent: if is_single {
                Extent::Next
            } else {
                Extent::Moment(region.to.0, region.to.1)
            },
            staves: region.staves,
            from: region.from,
        }
    }

    /// The signature where a change would start, or the usual one.
    fn current_signature(&self, target: Option<&Target>) -> Option<Signature> {
        let document = self.editor.document();
        let place = target.and_then(|target| {
            let mut pieces = document.pieces.iter();
            let found = pieces.find_map(|piece| Some((piece, piece.measure_index(target.from.0)?)));
            found.zip(target.staves.first().copied())
        });
        Some(match self.tool {
            Tool::Clef => Signature::Clef(match place.zip(target) {
                Some((((piece, index), staff), target)) => {
                    piece.clef_at(staff, index, target.from.1)
                }
                None => Clef::TREBLE,
            }),
            Tool::KeySignature => {
                let key = place.map(|((piece, index), staff)| piece.key_at(staff, index));
                Signature::Key(key.unwrap_or_default(), Notes::UP)
            }
            Tool::TimeSignature => {
                let time = place.map(|((piece, index), staff)| piece.time_at(staff, index));
                let time = time.unwrap_or_default();
                Signature::Time { time, rebar: true }
            }
            _ => return None,
        })
    }

    /// Opens the dialog for what is selected.
    pub(crate) fn open_signature(&mut self) {
        let Some(region) = self.selecting.region(&self.editor) else {
            return;
        };
        let piece = self.piece_with(region.to.0);
        let last = piece.and_then(|piece| {
            let index = piece.measure_index(region.to.0)?;
            // A region can end where a measure starts.
            Some(index - usize::from(region.to.1 == Fraction::ZERO && index > 0))
        });
        let target = self.target_of(region);
        if let Some(draft) = self.current_signature(Some(&target)) {
            let purpose = Purpose::Change(target);
            self.signing = Some(Signing::new(purpose, draft, last.unwrap_or(0)));
        }
    }

    /// Takes away the change where the selection starts, so that what was there
    /// before goes on.
    pub(crate) fn unsign(&mut self) {
        let Some(region) = self.selecting.region(&self.editor) else {
            return;
        };
        let target = Target {
            extent: Extent::Next,
            ..self.target_of(region)
        };
        let Some(piece) = self.piece_with(target.from.0) else {
            return;
        };
        let (Some(index), Some(&staff)) =
            (piece.measure_index(target.from.0), target.staves.first())
        else {
            return;
        };
        let at = target.from.1;
        let before = index.checked_sub(1);
        let signature = match (self.tool, before) {
            (Tool::Clef, _) if at > Fraction::ZERO => {
                let just_before = at - Fraction::new(1, 1 << 20);
                Signature::Clef(piece.clef_at(staff, index, just_before))
            }
            (Tool::Clef, Some(before)) => {
                Signature::Clef(piece.clef_at(staff, before, piece.measure_length(before)))
            }
            (Tool::KeySignature, Some(before)) => {
                let way = Way::Keep;
                let notes = Notes { way, ..Notes::UP };
                Signature::Key(piece.key_at(staff, before), notes)
            }
            (Tool::TimeSignature, Some(before)) => {
                let time = piece.time_at(staff, before);
                Signature::Time { time, rebar: true }
            }
            // A piece always starts with one.
            _ => return,
        };
        self.sign(&signature, &target);
    }

    fn piece_with(&self, measure: MeasureId) -> Option<&Piece> {
        let mut pieces = self.editor.document().pieces.iter();
        pieces.find(|piece| piece.measure_index(measure).is_some())
    }

    fn sign(&mut self, signature: &Signature, target: &Target) {
        let (from, extent) = (target.from.0, target.extent);
        let metatools = &mut self.preferences.metatools;
        metatools.assign(self.tool, AGAIN, signature.clone());
        self.edit(&match signature {
            Signature::Clef(clef) => Command::SetClef {
                staves: target.staves.clone(),
                from: target.from,
                extent,
                clef: *clef,
            },
            Signature::Key(key, notes) => Command::SetKey {
                from,
                extent,
                key: *key,
                notes: notes.choice(),
            },
            Signature::Time { time, rebar } => Command::SetTime {
                from,
                extent,
                time: time.clone(),
                rebar: *rebar,
            },
        });
    }

    pub(crate) fn show_signing(&mut self, ctx: &Context) {
        let Some(mut signing) = self.signing.take() else {
            return;
        };
        let piece = match &signing.purpose {
            Purpose::Change(target) => {
                let Some(piece) = self.piece_with(target.from.0) else {
                    // Another score was opened meanwhile.
                    return;
                };
                Some(piece)
            }
            Purpose::Assign(_) => None,
        };
        let Some(is_kept) = signing.show(ctx, &self.text, piece) else {
            self.signing = Some(signing);
            return;
        };
        if !is_kept {
            return;
        }
        match signing.purpose {
            Purpose::Assign(key) => {
                self.preferences
                    .metatools
                    .assign(self.tool, key, signing.draft);
            }
            Purpose::Change(mut target) => {
                let last = piece.and_then(|piece| piece.measures.get(signing.last));
                target.extent = match (signing.reach, target.extent, last) {
                    (Reach::End, ..) => Extent::End,
                    // A region that ends in a measure is kept, unless someone
                    // chose another last measure.
                    (Reach::Through, Extent::Moment(measure, at), Some(last))
                        if measure == last.id =>
                    {
                        Extent::Moment(measure, at)
                    }
                    (Reach::Through, _, Some(last)) => Extent::Measure(last.id),
                    (Reach::Next, ..) | (Reach::Through, _, None) => Extent::Next,
                };
                self.sign(&signing.draft, &target);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_keys_are_those_of_finale() {
        let clef = |key| match usual(Tool::Clef, key) {
            Some(Signature::Clef(clef)) => CLEFS.iter().find(|one| one.0 == clef).unwrap().1,
            _ => "",
        };
        for (key, name) in [
            ('1', "clef-treble"),
            ('4', "clef-bass"),
            ('6', "clef-treble-low"),
            ('8', "clef-baritone"),
            ('9', "clef-french-violin"),
            ('A', "clef-baritone-c"),
            ('B', "clef-mezzo-soprano"),
            ('C', "clef-soprano"),
            ('F', "clef-bass-high"),
            ('H', "clef-tablature"),
            ('Z', ""),
        ] {
            assert_eq!(clef(key), name, "{key}");
        }
        let english = Text::new(&["en".to_owned()]);
        let name = |key| match usual(Tool::KeySignature, key) {
            Some(Signature::Key(key, _)) => key_name(&english, key),
            _ => String::new(),
        };
        for (key, expected) in [
            ('8', "C major"),
            ('1', "G major"),
            ('Q', "F major"),
            ('U', "C flat major"),
            ('A', "A minor"),
            ('S', "E minor"),
            ('M', "A flat minor"),
            ('K', "A sharp minor"),
        ] {
            assert_eq!(name(key), expected, "{key}");
        }
        for (key, length) in [('3', (3, 4)), ('T', (5, 8)), ('X', (1, 1)), ('0', (3, 1))] {
            let Some(Signature::Time { time, .. }) = usual(Tool::TimeSignature, key) else {
                panic!("{key} writes nothing");
            };
            assert_eq!(time.length(), Fraction::new(length.0, length.1), "{key}");
        }
    }

    #[test]
    fn keys_have_their_names() {
        let english = Text::new(&["en".to_owned()]);
        let french = Text::new(&["fr".to_owned()]);
        let key = |fifths, mode| KeySignature { fifths, mode };
        for (key, in_english, in_french) in [
            (key(0, Mode::Major), "C major", "Do majeur"),
            (key(0, Mode::Minor), "A minor", "La mineur"),
            (key(-1, Mode::Major), "F major", "Fa majeur"),
            (key(-2, Mode::Major), "B flat major", "Si bémol majeur"),
            (key(7, Mode::Major), "C sharp major", "Do dièse majeur"),
            (key(-7, Mode::Minor), "A flat minor", "La bémol mineur"),
            (key(3, Mode::Minor), "F sharp minor", "Fa dièse mineur"),
        ] {
            assert_eq!(key_name(&english, key), in_english);
            assert_eq!(key_name(&french, key), in_french);
        }
    }

    #[test]
    fn beats_can_be_added_up() {
        assert_eq!(counts("3"), Some(vec![3]));
        assert_eq!(counts("3 + 2+2"), Some(vec![3, 2, 2]));
        for wrong in ["", "0", "3+", "a", "100", "-2"] {
            assert_eq!(counts(wrong), None, "{wrong}");
        }
    }
}

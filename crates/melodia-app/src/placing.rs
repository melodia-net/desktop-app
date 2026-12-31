//! The Page Layout and Resize tools: moving systems, changing their width and
//! their size.

use egui::{Color32, Context, DragValue, Event, Grid, Key, ScrollArea, Ui};
use melodia_edit::{Command, LayoutEdit, SystemEdit};
use melodia_engrave::{Instruction, Page, Point, Shape};
use melodia_model::{
    Document, Layout, LayoutId, Length, MeasureId, PageFormat, PieceId, StaffId, SystemStaff,
};

use crate::{
    App,
    canvas::{Gesture, Spot, Touch},
    cursor::Line,
    dialog::{self, Button},
    ink::Ink,
    measure::Unit,
    options::length_field,
    parts::{is_shown, staff_name},
    text::Text,
    tool::Tool,
};

const FRAME: Color32 = Color32::from_rgba_premultiplied(40, 90, 160, 200);
const CHOSEN: Color32 = Color32::from_rgba_premultiplied(18, 48, 90, 90);
const MARGINS: Color32 = Color32::from_rgba_premultiplied(110, 110, 110, 150);
const THIN: Length = Length::from_evpu(2);
/// How near to its end someone can take a system to change its width.
const GRIP: Length = Length::from_evpu(24);
/// How far a key moves a system.
const NUDGE: Length = Length::from_evpu(6);

/// A system on a page, around its staff lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    page: usize,
    piece: PieceId,
    /// Its first measure.
    start: MeasureId,
    top_left: Point,
    bottom_right: Point,
    /// How far it is below the system before, or the top margin.
    distance: Length,
}

/// What of a system someone took hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grip {
    Left,
    Right,
    All,
}

struct Drag {
    grip: Grip,
    from: Point,
    to: Point,
}

impl Drag {
    /// How far it went to the right and down.
    fn way(&self) -> (Length, Length) {
        let (x, y) = (self.to.x - self.from.x, self.to.y - self.from.y);
        match self.grip {
            Grip::All => (Length::ZERO, y),
            Grip::Left | Grip::Right => (x, Length::ZERO),
        }
    }
}

/// What the tools know between two frames.
#[derive(Default)]
pub(crate) struct Placing {
    /// The first measure of the chosen system.
    chosen: Option<MeasureId>,
    drag: Option<Drag>,
    dialog: Option<SystemDialog>,
}

impl Placing {
    /// Lets go of a score or a part that is closed.
    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    One,
    Page,
    /// This one and all after it.
    Rest,
    All,
}

impl Scope {
    const ALL: [(Self, &'static str); 4] = [
        (Self::One, "system-only"),
        (Self::Page, "system-page"),
        (Self::Rest, "system-rest"),
        (Self::All, "system-all"),
    ];
}

/// A staff of the chosen system.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StaffRow {
    id: StaffId,
    name: String,
    /// Hidden staves and the highest one have no distance.
    distance: Option<Length>,
    size: u16,
    is_shown: bool,
}

/// Asks for numbers. The Resize tool only asks for sizes.
struct SystemDialog {
    is_resize: bool,
    distance: Length,
    left: Length,
    right: Length,
    size: u16,
    /// The size of all music in the layout.
    page_size: u16,
    /// What was there when it opened, because only changes are written.
    before: (Length, Length, Length, u16, u16),
    staves: Vec<StaffRow>,
    staves_before: Vec<StaffRow>,
    scope: Scope,
    unit: Unit,
    is_wrong: bool,
}

/// The margins of a page, counted from 0.
fn margins(layout: &Layout, page: usize) -> melodia_model::Margins {
    melodia_engrave::margins_of(layout, page)
}

fn places(document: &Document, layout: &Layout, pages: &[Page]) -> Vec<Place> {
    let mut all: Vec<Place> = Vec::new();
    for (page, sheet) in pages.iter().enumerate() {
        let mut above = margins(layout, page).top;
        let mut last = None;
        for area in &sheet.measures {
            let (Some(first), Some(lowest)) = (area.staves.first(), area.staves.last()) else {
                continue;
            };
            let line = (area.piece, area.top_left.y);
            if last == Some(line) {
                if let Some(own) = all.last_mut() {
                    own.bottom_right.x = area.bottom_right.x;
                }
                continue;
            }
            last = Some(line);
            // A staff can have other than five lines, but systems are placed as
            // if it had not.
            let bottom = lowest.top + lowest.space * 4;
            let piece = document.piece(area.piece);
            let Some(start) = piece.and_then(|piece| piece.measures.get(area.index)) else {
                continue;
            };
            all.push(Place {
                page,
                piece: area.piece,
                start: start.id,
                top_left: Point {
                    x: area.top_left.x,
                    y: first.top,
                },
                bottom_right: Point {
                    x: area.bottom_right.x,
                    y: bottom,
                },
                distance: first.top - above,
            });
            above = bottom;
        }
    }
    all
}

/// The system under the mouse, and what of it.
fn hit(places: &[Place], spot: Spot) -> Option<(Place, Grip)> {
    let beyond = Length::from_evpu(48);
    let own = places.iter().filter(|place| {
        place.page == spot.page
            && place.top_left.y - beyond <= spot.at.y
            && spot.at.y <= place.bottom_right.y + beyond
            && place.top_left.x - beyond <= spot.at.x
            && spot.at.x <= place.bottom_right.x + beyond
    });
    let middle = |place: &Place| (place.top_left.y + place.bottom_right.y) / 2;
    let place = *own.min_by_key(|place| (middle(place) - spot.at.y).abs())?;
    let grip = if spot.at.x < place.top_left.x + GRIP {
        Grip::Left
    } else if spot.at.x > place.bottom_right.x - GRIP {
        Grip::Right
    } else {
        Grip::All
    };
    Some((place, grip))
}

fn frame(from: Point, to: Point) -> Vec<Instruction> {
    let corners = [
        from,
        Point { x: to.x, y: from.y },
        to,
        Point { x: from.x, y: to.y },
    ];
    (0..4)
        .map(|index| Instruction {
            element: None,
            shape: Shape::Line {
                from: corners[index],
                to: corners[(index + 1) % 4],
                thickness: THIN,
            },
        })
        .collect()
}

/// The margins of every page, a frame around every system, and the chosen one
/// where it would go.
pub(crate) fn draw(
    document: &Document,
    layout: LayoutId,
    placing: &Placing,
    pages: &[Page],
) -> Vec<Ink> {
    let Some(layout) = document.layout(layout) else {
        return Vec::new();
    };
    let ink = |page, color, areas, instructions| Ink {
        page,
        color,
        areas,
        instructions,
    };
    let mut all = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let own = margins(layout, index);
        let from = Point {
            x: own.left,
            y: own.top,
        };
        let to = Point {
            x: page.width - own.right,
            y: page.height - own.bottom,
        };
        all.push(ink(index, MARGINS, Vec::new(), frame(from, to)));
    }
    for place in places(document, layout, pages) {
        let (mut from, mut to) = (place.top_left, place.bottom_right);
        if placing.chosen != Some(place.start) {
            all.push(ink(place.page, FRAME, Vec::new(), frame(from, to)));
            continue;
        }
        if let Some(drag) = &placing.drag {
            let (x, y) = drag.way();
            match drag.grip {
                Grip::All => {
                    from.y += y;
                    to.y += y;
                }
                Grip::Left => from.x += x,
                Grip::Right => to.x += x,
            }
        }
        all.push(ink(place.page, CHOSEN, vec![(from, to)], Vec::new()));
        all.push(ink(place.page, FRAME, Vec::new(), frame(from, to)));
    }
    all
}

impl SystemDialog {
    fn show(&mut self, ctx: &Context, text: &Text) -> Option<Button> {
        let name = if self.is_resize { "resize" } else { "system" };
        dialog::show(ctx, text, name, 400.0, |ui| {
            Grid::new("system").num_columns(2).show(ui, |ui| {
                if !self.is_resize {
                    for (name, length) in [
                        ("system-distance", &mut self.distance),
                        ("system-left", &mut self.left),
                        ("system-right", &mut self.right),
                    ] {
                        let label = ui.label(text.get(name));
                        length_field(ui, text, self.unit, length).labelled_by(label.id);
                        ui.end_row();
                    }
                }
                let label = ui.label(text.get("system-size"));
                let size = DragValue::new(&mut self.size).range(10..=400);
                ui.add(size.suffix(" %")).labelled_by(label.id);
                ui.end_row();
                let label = ui.label(text.get("system-for"));
                let named = Scope::ALL.iter().find(|(scope, _)| *scope == self.scope);
                egui::ComboBox::from_id_salt("scope")
                    .width(200.0)
                    .selected_text(named.map_or(String::new(), |(_, name)| text.get(name)))
                    .show_ui(ui, |ui| {
                        for (scope, name) in Scope::ALL {
                            ui.selectable_value(&mut self.scope, scope, text.get(name));
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();
                if self.is_resize {
                    let label = ui.label(text.get("page-size"));
                    let size = DragValue::new(&mut self.page_size).range(10..=400);
                    ui.add(size.suffix(" %")).labelled_by(label.id);
                    ui.end_row();
                }
            });
            if self.staves.len() > 1 {
                ui.separator();
                self.show_staves(ui, text);
            }
            if self.is_wrong {
                let wrong = text.get("system-wrong");
                ui.colored_label(ui.visuals().error_fg_color, wrong);
            }
        })
    }

    fn show_staves(&mut self, ui: &mut Ui, text: &Text) {
        let (unit, is_resize) = (self.unit, self.is_resize);
        ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
            Grid::new("staves").num_columns(3).show(ui, |ui| {
                ui.label(text.get("system-staves"));
                let distance = (!is_resize).then(|| ui.label(text.get("system-staff-distance")));
                let size = ui.label(text.get("system-staff-size"));
                ui.end_row();
                for staff in &mut self.staves {
                    let name = if is_resize {
                        ui.label(&staff.name)
                    } else {
                        ui.checkbox(&mut staff.is_shown, &staff.name)
                    };
                    if let Some(distance) = &distance {
                        match &mut staff.distance {
                            Some(length) => {
                                length_field(ui, text, unit, length)
                                    .labelled_by(name.id)
                                    .labelled_by(distance.id);
                            }
                            None => {
                                ui.label("");
                            }
                        }
                    }
                    let percent = DragValue::new(&mut staff.size).range(10..=400);
                    ui.add(percent.suffix(" %"))
                        .labelled_by(name.id)
                        .labelled_by(size.id);
                    ui.end_row();
                }
            });
        });
        if self.staves.iter().all(|staff| !staff.is_shown) {
            let wrong = text.get("system-no-staff");
            ui.colored_label(ui.visuals().error_fg_color, wrong);
        }
    }

    /// What was changed of single staves.
    fn staff_edits(&self) -> Vec<SystemEdit> {
        let mut edits = Vec::new();
        for (staff, before) in self.staves.iter().zip(&self.staves_before) {
            let id = staff.id;
            if staff.is_shown != before.is_shown {
                let visible = (!staff.is_shown).then_some(false);
                edits.push(SystemEdit::StaffVisible(id, visible));
            }
            if staff.distance != before.distance {
                edits.push(SystemEdit::StaffDistance(id, staff.distance));
            }
            if staff.size != before.size {
                edits.push(SystemEdit::StaffSize(id, Some(staff.size)));
            }
        }
        edits
    }

    /// Only what was changed, so that the rest stays automatic.
    fn edits(&self) -> Vec<SystemEdit> {
        let (distance, left, right, size, _) = self.before;
        let mut edits = Vec::new();
        if self.distance != distance {
            edits.push(SystemEdit::Distance(Some(self.distance)));
        }
        if self.left != left {
            edits.push(SystemEdit::IndentLeft(Some(self.left)));
        }
        if self.right != right {
            edits.push(SystemEdit::IndentRight(Some(self.right)));
        }
        if self.size != size {
            edits.push(SystemEdit::Size(Some(self.size)));
        }
        edits
    }
}

impl App {
    /// Whether the tool takes hold of whole systems.
    pub(crate) fn is_placing(&self) -> bool {
        let is_tool = matches!(self.tool, Tool::PageLayout | Tool::Resize);
        is_tool && self.proof.is_none() && !self.in_scroll_view()
    }

    fn places(&mut self) -> Vec<Place> {
        self.update_pages();
        let document = self.editor.document();
        let layout = document.layout(self.layout);
        layout.map_or_else(Vec::new, |layout| {
            places(document, layout, self.pages.all())
        })
    }

    fn chosen_place(&mut self) -> Option<Place> {
        let chosen = self.placing.chosen?;
        let mut places = self.places().into_iter();
        places.find(|place| place.start == chosen)
    }

    /// Runs edits of the open layout as one step.
    pub(crate) fn edit_layout_all(&mut self, edits: Vec<LayoutEdit>) -> bool {
        let layout = self.layout;
        let commands: Vec<Command> = edits
            .into_iter()
            .map(|edit| Command::EditLayout { layout, edit })
            .collect();
        match self.editor.run_all(&commands) {
            Ok(done) => {
                self.refusal = None;
                self.score_changed(done.changed);
                true
            }
            Err(refusal) => {
                self.refusal = Some(refusal);
                false
            }
        }
    }

    pub(crate) fn touch_system(&mut self, touch: Touch) {
        match touch.gesture {
            Gesture::Click | Gesture::DoubleClick | Gesture::Start => {
                let hit = touch.spot.and_then(|spot| hit(&self.places(), spot));
                self.placing.chosen = hit.map(|(place, _)| place.start);
                self.placing.drag = None;
                let Some(((_, grip), spot)) = hit.zip(touch.spot) else {
                    return;
                };
                let opens = touch.gesture == Gesture::DoubleClick
                    || (self.tool == Tool::Resize && touch.gesture == Gesture::Click);
                if opens {
                    self.open_system_dialog();
                } else if touch.gesture == Gesture::Start && self.tool == Tool::PageLayout {
                    self.placing.drag = Some(Drag {
                        grip,
                        from: spot.at,
                        to: spot.at,
                    });
                }
            }
            Gesture::Move | Gesture::End => {
                let place = self.chosen_place();
                let Some(drag) = &mut self.placing.drag else {
                    return;
                };
                // Another page has its own points.
                if let Some(spot) = touch.spot
                    && place.is_some_and(|place| place.page == spot.page)
                {
                    drag.to = spot.at;
                }
                if touch.gesture == Gesture::End {
                    let (grip, way) = (drag.grip, drag.way());
                    self.placing.drag = None;
                    self.move_system(grip, way);
                }
            }
        }
    }

    fn move_system(&mut self, grip: Grip, (x, y): (Length, Length)) {
        let Some(place) = self.chosen_place() else {
            return;
        };
        if (x, y) == (Length::ZERO, Length::ZERO) {
            return;
        }
        let (left, right) = self.indents(&place);
        let edits = match grip {
            Grip::Left => vec![LayoutEdit::System(
                vec![place.start],
                SystemEdit::IndentLeft(Some(left + x)),
            )],
            Grip::Right => vec![LayoutEdit::System(
                vec![place.start],
                SystemEdit::IndentRight(Some(right - x)),
            )],
            // The others stay as far apart as they are now. Otherwise they would
            // share the white anew.
            Grip::All => {
                let own = self.places().into_iter();
                let own = own.filter(|other| other.page == place.page);
                own.map(|other| {
                    let distance = if other.start == place.start {
                        other.distance + y
                    } else {
                        other.distance
                    };
                    let edit = SystemEdit::Distance(Some(distance));
                    LayoutEdit::System(vec![other.start], edit)
                })
                .collect()
            }
        };
        self.edit_layout_all(edits);
    }

    /// The space between a system and the margins.
    fn indents(&self, place: &Place) -> (Length, Length) {
        let Some(layout) = self.open_layout() else {
            return (Length::ZERO, Length::ZERO);
        };
        let settings = layout.pieces.get(&place.piece);
        let settings = settings.and_then(|own| own.systems.get(&place.start));
        let left = settings.and_then(|own| own.indent_left);
        let automatic = place.top_left.x - margins(layout, place.page).left;
        // Automatic systems reach to the margin on the right.
        let right = settings.and_then(|own| own.indent_right);
        (left.unwrap_or(automatic), right.unwrap_or_default())
    }

    fn open_system_dialog(&mut self) {
        let Some(place) = self.chosen_place() else {
            return;
        };
        let (left, right) = self.indents(&place);
        let Some(layout) = self.open_layout() else {
            return;
        };
        let settings = layout.pieces.get(&place.piece);
        let settings = settings.and_then(|own| own.systems.get(&place.start));
        let size = settings.and_then(|own| own.size).unwrap_or(100);
        let page_size = layout.page.size;
        let staves = self.staff_rows(&place);
        self.placing.dialog = Some(SystemDialog {
            is_resize: self.tool == Tool::Resize,
            distance: place.distance,
            left,
            right,
            size,
            page_size,
            before: (place.distance, left, right, size, page_size),
            staves_before: staves.clone(),
            staves,
            scope: Scope::One,
            unit: self.unit,
            is_wrong: false,
        });
    }

    /// The staves of a system, with those that are hidden there.
    fn staff_rows(&self, place: &Place) -> Vec<StaffRow> {
        let document = self.editor.document();
        let (Some(layout), Some(piece)) = (self.open_layout(), document.piece(place.piece)) else {
            return Vec::new();
        };
        let mut areas = self.pages.all().iter().flat_map(|page| &page.measures);
        let area = areas.find(|area| area.measure == place.start);
        let drawn = area.map(|area| area.staves.as_slice()).unwrap_or_default();
        let top = drawn.first().map(|first| first.top);
        let settings = layout.pieces.get(&place.piece);
        let settings = settings.and_then(|own| own.systems.get(&place.start));
        let staves = piece.staves.iter().map(|staff| staff.id).enumerate();
        let staves = staves.filter(|(_, id)| is_shown(document, layout, *id));
        staves
            .map(|(index, id)| {
                let own: SystemStaff = settings
                    .and_then(|own| own.staves.get(&id).copied())
                    .unwrap_or_default();
                let area = drawn.iter().skip(1).find(|area| area.staff == id);
                StaffRow {
                    id,
                    name: staff_name(&self.text, document, place.piece, id, index),
                    distance: area.zip(top).map(|(area, top)| area.top - top),
                    size: own.size.unwrap_or(100),
                    is_shown: own.visible != Some(false),
                }
            })
            .collect()
    }

    /// Whether a system can be put before the chosen one or taken out.
    pub(crate) fn has_system(&self) -> bool {
        self.is_placing() && self.placing.chosen.is_some()
    }

    /// The measures of a system.
    fn measures_of(&mut self, place: &Place) -> Vec<MeasureId> {
        let systems = self.systems();
        let Some(piece) = self.editor.document().piece(place.piece) else {
            return Vec::new();
        };
        let start = piece.measure_index(place.start);
        let mut own = systems.iter().filter(|own| own.piece == place.piece);
        let own = own.find(|own| Some(own.measures.start) == start);
        let measures = own.and_then(|own| piece.measures.get(own.measures.clone()));
        let measures = measures.unwrap_or_default().iter();
        measures.map(|measure| measure.id).collect()
    }

    /// Puts an empty system before the chosen one, with as many measures.
    pub(crate) fn insert_system(&mut self) {
        let Some(place) = self.chosen_place() else {
            return;
        };
        let count = self.measures_of(&place).len();
        self.edit(&Command::InsertSystem {
            layout: self.layout,
            before: place.start,
            count,
        });
    }

    /// Takes the chosen system out, with its measures.
    pub(crate) fn delete_system(&mut self) {
        let Some(place) = self.chosen_place() else {
            return;
        };
        let measures = self.measures_of(&place);
        self.edit(&Command::DeleteMeasures(measures));
    }

    pub(crate) fn show_system_dialog(&mut self, ctx: &Context) {
        let Some(dialog) = &mut self.placing.dialog else {
            return;
        };
        let Some(pressed) = dialog.show(ctx, &self.text) else {
            return;
        };
        if pressed == Button::Cancel {
            self.placing.dialog = None;
            return;
        }
        if dialog.staves.iter().all(|staff| !staff.is_shown) {
            return;
        }
        let (scope, edits, staff_edits) = (dialog.scope, dialog.edits(), dialog.staff_edits());
        let size = (dialog.page_size != dialog.before.4).then_some(dialog.page_size);
        let Some(place) = self.chosen_place() else {
            self.placing.dialog = None;
            return;
        };
        let places = self.places();
        let index = places.iter().position(|own| own.start == place.start);
        let own = places
            .iter()
            .enumerate()
            .filter(|(number, own)| match scope {
                Scope::One => own.start == place.start,
                Scope::Page => own.page == place.page,
                Scope::Rest => Some(*number) >= index,
                Scope::All => true,
            });
        let own: Vec<Place> = own.map(|(_, own)| *own).collect();
        let starts: Vec<MeasureId> = own.iter().map(|own| own.start).collect();
        // Other pieces have other staves.
        let own = own.iter().filter(|own| own.piece == place.piece);
        let same: Vec<MeasureId> = own.map(|own| own.start).collect();
        let edits = edits.into_iter();
        let mut edits: Vec<LayoutEdit> = edits
            .map(|edit| LayoutEdit::System(starts.clone(), edit))
            .collect();
        let staff_edits = staff_edits.into_iter();
        edits.extend(staff_edits.map(|edit| LayoutEdit::System(same.clone(), edit)));
        if let Some((size, layout)) = size.zip(self.open_layout()) {
            edits.push(LayoutEdit::Page(PageFormat {
                size,
                ..layout.page
            }));
        }
        if edits.is_empty() || self.edit_layout_all(edits) {
            self.placing.dialog = None;
        } else if let Some(dialog) = &mut self.placing.dialog {
            dialog.is_wrong = true;
        }
    }

    /// Takes the keys that work on the chosen system.
    pub(crate) fn press_system(&mut self, ctx: &Context) {
        let mut pressed = Vec::new();
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                let is_own = matches!(
                    key,
                    Key::ArrowUp
                        | Key::ArrowDown
                        | Key::Enter
                        | Key::Escape
                        | Key::Backspace
                        | Key::Delete
                );
                if !is_own || modifiers.command || modifiers.alt {
                    return true;
                }
                pressed.push((*key, modifiers.shift));
                false
            });
        });
        for (key, shift) in pressed {
            match key {
                Key::Escape => self.placing.chosen = None,
                Key::Enter => self.open_system_dialog(),
                Key::Backspace | Key::Delete => self.free_system(),
                // With Shift, or while none is chosen, they choose another one.
                Key::ArrowUp | Key::ArrowDown if shift || self.placing.chosen.is_none() => {
                    self.choose_system(key == Key::ArrowDown);
                }
                Key::ArrowUp if self.tool == Tool::PageLayout => {
                    self.move_system(Grip::All, (Length::ZERO, -NUDGE));
                }
                Key::ArrowDown if self.tool == Tool::PageLayout => {
                    self.move_system(Grip::All, (Length::ZERO, NUDGE));
                }
                _ => {}
            }
        }
    }

    fn choose_system(&mut self, down: bool) {
        let places = self.places();
        let current = self.page_view.current_page();
        let chosen = self.placing.chosen;
        let index = places.iter().position(|place| Some(place.start) == chosen);
        let index = match index {
            Some(index) if down => (index + 1).min(places.len() - 1),
            Some(index) => index.saturating_sub(1),
            None => {
                let on_page = places.iter().position(|place| place.page == current);
                on_page.unwrap_or(0)
            }
        };
        let Some(place) = places.get(index) else {
            return;
        };
        self.placing.chosen = Some(place.start);
        let line = Line::new(place.page, place.top_left, place.bottom_right.y);
        self.page_view.reveal(line);
    }

    /// Makes the chosen system automatic again.
    fn free_system(&mut self) {
        let Some(place) = self.chosen_place() else {
            return;
        };
        let edits = [
            SystemEdit::Distance(None),
            SystemEdit::IndentLeft(None),
            SystemEdit::IndentRight(None),
            SystemEdit::Size(None),
        ];
        let edits = edits.into_iter();
        let edits = edits.map(|edit| LayoutEdit::System(vec![place.start], edit));
        self.edit_layout_all(edits.collect());
    }

    /// Lets systems share the white on their pages evenly again.
    pub(crate) fn space_systems(&mut self) {
        let layout = self.open_layout();
        let systems = layout.into_iter().flat_map(|own| own.pieces.values());
        let systems = systems.flat_map(|own| &own.systems);
        let set = systems.filter(|(_, own)| own.distance.is_some());
        let starts: Vec<MeasureId> = set.map(|(start, _)| *start).collect();
        if !starts.is_empty() {
            let edit = LayoutEdit::System(starts, SystemEdit::Distance(None));
            self.edit_layout_all(vec![edit]);
        }
    }
}

//! Tool palettes that can sit on any side of the window or float above it.

use std::collections::BTreeMap;

use egui::{
    Area, Context, EventFilter, Frame, Id, Key, Modifiers, Order, Panel, Pos2, Rect, Role,
    ScrollArea, Sense, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, vec2,
};

use serde::{Deserialize, Serialize};

use crate::{
    icon,
    preferences::PaletteState,
    text::Text,
    theme,
    tool::{
        Choice, DURATIONS, EDIT, FILE, Item, Look, MODIFIERS, RESTS, SHAPES, TOOLS, Tool, VIEW,
    },
};

const BUTTON: f32 = 28.0;
const GAP: f32 = 1.0;
const ICON_MARGIN: f32 = 3.0;
const GRIP: f32 = 14.0;
/// Columns when docked at the left or right.
const NARROW: usize = 2;
const FLOATING: usize = 6;
/// A palette dropped this close to a side docks there.
const DOCK_DISTANCE: f32 = 56.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Place {
    Left,
    Right,
    Top,
    Bottom,
    Floating(#[serde(with = "position")] Pos2),
}

/// Saves a position as two numbers.
mod position {
    use egui::Pos2;
    use serde::{Deserialize as _, Deserializer, Serialize as _, Serializer};

    pub(super) fn serialize<S: Serializer>(position: &Pos2, to: S) -> Result<S::Ok, S::Error> {
        [position.x, position.y].serialize(to)
    }

    pub(super) fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<Pos2, D::Error> {
        <[f32; 2]>::deserialize(from).map(Pos2::from)
    }
}

impl Place {
    const SIDES: [(Self, &'static str); 4] = [
        (Self::Left, "palette-left"),
        (Self::Right, "palette-right"),
        (Self::Top, "palette-top"),
        (Self::Bottom, "palette-bottom"),
    ];
}

struct Palette {
    /// The key of its name in the translation files.
    name: &'static str,
    items: Vec<&'static Item>,
    place: Place,
    open: bool,
    /// The tool that it belongs to, if it only shows with one.
    only_with: Option<Tool>,
    /// The button that Tab stops at. Arrow keys move between the others.
    tab_stop: usize,
}

impl Palette {
    fn new(name: &'static str, items: impl IntoIterator<Item = &'static Item>) -> Self {
        Self {
            name,
            items: items.into_iter().collect(),
            place: Place::Left,
            open: true,
            only_with: None,
            tab_stop: 0,
        }
    }

    /// One that waits in the Window menu until someone wants it.
    fn closed(name: &'static str, items: &'static [Item], place: Place) -> Self {
        Self {
            place,
            open: false,
            ..Self::new(name, items)
        }
    }

    /// Shows it only while a tool is in hand.
    fn with(self, tool: Tool) -> Self {
        Self {
            only_with: Some(tool),
            ..self
        }
    }

    fn is_shown(&self, look: &dyn Fn(Choice) -> Look) -> bool {
        let has_tool = |tool| look(Choice::Tool(tool)) == Look::On;
        self.open && self.only_with.is_none_or(has_tool)
    }

    fn id(&self) -> Id {
        Id::unique(self.name)
    }

    /// Shows the grip and the buttons, and returns what was picked.
    fn show(
        &mut self,
        ui: &mut Ui,
        text: &Text,
        look: &dyn Fn(Choice) -> Look,
        columns: usize,
    ) -> Option<Choice> {
        let builder = UiBuilder::new()
            .id_salt(self.name)
            .accessibility_role(Role::Toolbar)
            .accessibility_label(text.get(self.name));
        ui.scope_builder(builder, |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            if columns >= self.items.len() {
                ui.horizontal(|ui| {
                    self.grip(ui, text, vec2(GRIP, BUTTON));
                    self.buttons(ui, text, look, columns)
                })
                .inner
            } else {
                ui.vertical(|ui| {
                    self.grip(ui, text, vec2(grid_size(columns, columns).x, GRIP));
                    self.buttons(ui, text, look, columns)
                })
                .inner
            }
        })
        .inner
    }

    /// The handle that moves the palette, by dragging or from its menu.
    fn grip(&mut self, ui: &mut Ui, text: &Text, size: Vec2) {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        // The same id everywhere, so that a drag goes on when the palette
        // leaves its side of the window.
        let id = self.id().with("grip");
        let mut values = fluent_bundle::FluentArgs::new();
        values.set("palette", text.get(self.name));
        let label = text.get_with("palette-move", &values);
        let grip = ui
            .interact(rect, id, Sense::click_and_drag())
            .on_hover_and_drag_cursor(egui::CursorIcon::Grab);
        grip.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));

        let color = if grip.hovered() || grip.dragged() || grip.has_focus() {
            ui.visuals().widgets.hovered.fg_stroke.color
        } else {
            ui.visuals().weak_text_color()
        };
        let along = if size.x > size.y { Vec2::X } else { Vec2::Y };
        for step in [-2.0, -1.0, 0.0, 1.0, 2.0] {
            for side in [-2.0, 2.0] {
                let offset = along * step * 5.0 + along.rot90() * side;
                ui.painter()
                    .circle_filled(rect.center() + offset, 1.1, color);
            }
        }
        if grip.has_focus() {
            let ring = theme::focus_ring(ui.visuals());
            ui.painter()
                .rect_stroke(rect, 4.0, ring, StrokeKind::Inside);
        }

        if grip.drag_started() {
            self.place = Place::Floating(rect.min);
        }
        if grip.dragged()
            && let Place::Floating(position) = &mut self.place
        {
            *position += grip.drag_delta();
        }
        let window = ui.ctx().content_rect();
        if let Some(pointer) = grip.interact_pointer_pos()
            && let Some(side) = side_near(pointer, window)
        {
            if grip.dragged() {
                let color = ui.visuals().selection.bg_fill.gamma_multiply(0.6);
                let layer = egui::LayerId::new(Order::Tooltip, id);
                let painter = ui.ctx().layer_painter(layer);
                painter.rect_filled(dock_area(side, window), 0.0, color);
            }
            if grip.drag_stopped() {
                self.place = side;
            }
        }

        egui::Popup::menu(&grip).show(|ui| {
            for (side, name) in Place::SIDES {
                if ui
                    .selectable_label(self.place == side, text.get(name))
                    .clicked()
                {
                    self.place = side;
                    ui.close();
                }
            }
            let floating = matches!(self.place, Place::Floating(_));
            if ui
                .selectable_label(floating, text.get("palette-float"))
                .clicked()
            {
                if !floating {
                    self.place = Place::Floating(window.center_top() + vec2(-100.0, 120.0));
                }
                ui.close();
            }
        });
    }

    fn buttons(
        &mut self,
        ui: &mut Ui,
        text: &Text,
        look: &dyn Fn(Choice) -> Look,
        columns: usize,
    ) -> Option<Choice> {
        let columns = columns.min(self.items.len());
        let (area, _) =
            ui.allocate_exact_size(grid_size(self.items.len(), columns), Sense::hover());
        let mut picked = None;
        let mut next_stop = None;
        for (index, item) in self.items.iter().enumerate() {
            let cell = vec2(to_f32(index % columns), to_f32(index / columns));
            let rect = Rect::from_min_size(area.min + cell * (BUTTON + GAP), Vec2::splat(BUTTON));
            let id = self.id().with(index);
            let sense = if index == self.tab_stop {
                Sense::click()
            } else {
                Sense::CLICK
            };
            let button = ui.interact(rect, id, sense);
            let look = look(item.choice);
            let (on, enabled) = (look == Look::On, look != Look::Disabled);
            let name = text.get(item.name);
            button.widget_info(|| WidgetInfo::selected(Role::Button, enabled, on, &name));

            if button.has_focus() {
                ui.memory_mut(|memory| {
                    let arrows = EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    };
                    memory.set_focus_lock_filter(id, arrows);
                });
                next_stop = arrow_target(ui.ctx(), index, columns, self.items.len());
            }
            if button.clicked() && enabled {
                picked = Some(item.choice);
                self.tab_stop = index;
            }

            let widgets = &ui.visuals().widgets;
            let (fill, color) = if on {
                let selection = &ui.visuals().selection;
                (Some(selection.bg_fill), selection.stroke.color)
            } else if !enabled {
                (None, ui.visuals().weak_text_color().gamma_multiply(0.5))
            } else if button.hovered() {
                (
                    Some(widgets.hovered.weak_bg_fill),
                    widgets.hovered.fg_stroke.color,
                )
            } else {
                (None, widgets.inactive.fg_stroke.color)
            };
            if let Some(fill) = fill {
                ui.painter().rect_filled(rect, 5.0, fill);
            }
            icon::paint(ui.painter(), rect.shrink(ICON_MARGIN), item.icon, color);
            if button.has_focus() {
                let ring = theme::focus_ring(ui.visuals());
                ui.painter()
                    .rect_stroke(rect, 5.0, ring, StrokeKind::Inside);
            }
            button.on_hover_text(name);
        }
        if let Some(index) = next_stop {
            self.tab_stop = index;
            ui.memory_mut(|memory| memory.request_focus(self.id().with(index)));
        }
        picked
    }
}

/// All palettes and where they are.
#[derive(Default)]
pub(crate) struct Palettes(Vec<Palette>);

impl Palettes {
    /// Creates the palettes that are ready for music, or all of them.
    pub(crate) fn new(all: bool, saved: &BTreeMap<String, PaletteState>) -> Self {
        let ready = |item: &&Item| all || item.is_ready();
        let mut palettes = vec![
            Palette::new("palette-main", TOOLS.iter().filter(ready)),
            Palette::new("palette-smart-shape", SHAPES.iter().filter(ready)).with(Tool::SmartShape),
            Palette::new(
                "palette-simple-entry",
                DURATIONS.iter().chain(MODIFIERS).filter(ready),
            ),
            Palette::closed("palette-rests", RESTS, Place::Left),
            Palette::closed("palette-file", FILE, Place::Top),
            Palette::closed("palette-edit", EDIT, Place::Top),
            Palette::closed("palette-view", VIEW, Place::Top),
        ];
        palettes.retain(|palette| !palette.items.is_empty());
        for palette in &mut palettes {
            if let Some(state) = saved.get(palette.name) {
                palette.place = state.place;
                palette.open = state.open;
            }
        }
        Self(palettes)
    }

    /// Notes where each palette is, to save it.
    pub(crate) fn save(&self, states: &mut BTreeMap<String, PaletteState>) {
        for palette in &self.0 {
            let state = PaletteState {
                place: palette.place,
                open: palette.open,
            };
            states.insert(palette.name.to_owned(), state);
        }
    }

    /// Shows the palettes, and returns what was picked. Call it before the score, which takes what is left.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        text: &Text,
        look: &dyn Fn(Choice) -> Look,
    ) -> Option<Choice> {
        let mut picked = None;
        // A palette that moves during this frame shows in its new place in the
        // next one, not twice in this one.
        let places: Vec<Place> = self.0.iter().map(|palette| palette.place).collect();
        for (side, _) in Place::SIDES {
            let mut docked = std::iter::zip(&mut self.0, &places)
                .filter(|(palette, place)| palette.is_shown(look) && **place == side)
                .map(|(palette, _)| palette)
                .peekable();
            if docked.peek().is_none() {
                continue;
            }
            let frame = Frame::side_top_panel(ui.style()).inner_margin(4.0);
            let narrow = matches!(side, Place::Left | Place::Right);
            let panel = match side {
                Place::Left => Panel::left("palettes-left"),
                Place::Right => Panel::right("palettes-right"),
                Place::Top => Panel::top("palettes-top"),
                _ => Panel::bottom("palettes-bottom"),
            };
            let panel = panel.resizable(false).frame(frame);
            if narrow {
                let width = grid_size(NARROW, NARROW).x + 10.0;
                panel.exact_size(width).show(ui, |ui| {
                    ScrollArea::vertical().show(ui, |ui| {
                        for palette in docked {
                            picked = picked.or(palette.show(ui, text, look, NARROW));
                            ui.add_space(6.0);
                        }
                    });
                });
            } else {
                panel.show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for palette in docked {
                            picked = picked.or(palette.show(ui, text, look, usize::MAX));
                        }
                    });
                });
            }
        }
        for (palette, place) in std::iter::zip(&mut self.0, &places) {
            if let Place::Floating(position) = *place
                && palette.is_shown(look)
            {
                let area = Area::new(palette.id())
                    .order(Order::Middle)
                    .current_pos(position);
                area.show(ui.ctx(), |ui| {
                    Frame::window(ui.style()).inner_margin(6.0).show(ui, |ui| {
                        picked = picked.or(palette.show(ui, text, look, FLOATING));
                    });
                });
            }
        }
        picked
    }

    /// Menu items that show or hide each palette.
    pub(crate) fn menu(&mut self, ui: &mut Ui, text: &Text) {
        for palette in &mut self.0 {
            ui.checkbox(&mut palette.open, text.get(palette.name));
        }
    }
}

/// The button an arrow key moves to.
fn arrow_target(ctx: &Context, from: usize, columns: usize, count: usize) -> Option<usize> {
    let pressed = |key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    let target = if pressed(Key::ArrowRight) {
        from + 1
    } else if pressed(Key::ArrowLeft) {
        from.checked_sub(1)?
    } else if pressed(Key::ArrowDown) {
        from + columns
    } else if pressed(Key::ArrowUp) {
        from.checked_sub(columns)?
    } else if pressed(Key::Home) {
        0
    } else if pressed(Key::End) {
        count - 1
    } else {
        return None;
    };
    (target < count).then_some(target)
}

fn side_near(pointer: Pos2, window: Rect) -> Option<Place> {
    [
        (pointer.x - window.left(), Place::Left),
        (window.right() - pointer.x, Place::Right),
        (pointer.y - window.top(), Place::Top),
        (window.bottom() - pointer.y, Place::Bottom),
    ]
    .into_iter()
    .filter(|(distance, _)| *distance < DOCK_DISTANCE)
    .min_by(|(a, _), (b, _)| a.total_cmp(b))
    .map(|(_, side)| side)
}

fn dock_area(side: Place, window: Rect) -> Rect {
    let mut area = window;
    match side {
        Place::Left => area.max.x = area.min.x + DOCK_DISTANCE,
        Place::Right => area.min.x = area.max.x - DOCK_DISTANCE,
        Place::Top => area.max.y = area.min.y + DOCK_DISTANCE,
        Place::Bottom | Place::Floating(_) => area.min.y = area.max.y - DOCK_DISTANCE,
    }
    area
}

fn grid_size(count: usize, columns: usize) -> Vec2 {
    let cells = vec2(to_f32(columns), to_f32(count.div_ceil(columns)));
    cells * (BUTTON + GAP) - Vec2::splat(GAP)
}

#[expect(clippy::cast_precision_loss, reason = "a palette has few buttons")]
fn to_f32(count: usize) -> f32 {
    count as f32
}

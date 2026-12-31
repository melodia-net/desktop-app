//! Shows the pages of a score, and scrolls and zooms through them.

use std::{collections::HashMap, sync::Arc};

use egui::{
    Color32, Context, CursorIcon, Id, LayerId, Mesh, Order, Painter, PointerButton, Pos2, Rect,
    Role, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, emath::GuiRounding as _,
    epaint::Primitive, vec2,
};
use fluent_bundle::FluentArgs;
use melodia_engrave::{Page, Point};
use melodia_model::Length;

use crate::{
    cursor::{self, Heard, Line},
    ink::{self, Ink},
    page,
    sheet::{Arrangement, PAGE_GAP, Sheet},
    text::Text,
    theme,
};

const ZOOM_STEP: f32 = 1.25;
const MIN_SCALE: f32 = 0.1;
const MAX_SCALE: f32 = 16.0;
/// The width of the cursor that follows the music, and how far it goes beyond
/// the staves, in inches of paper.
const CURSOR_WIDTH: f64 = 0.03;
const CURSOR_BEYOND: f64 = 0.08;

/// What keeps the zoom in step with the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fit {
    Page,
    Width,
    Off,
}

/// A move to make once the next frame knows the window's size.
#[derive(Clone, Copy)]
pub(crate) enum Move {
    Page(usize),
    NextRow,
    PreviousRow,
    Start,
    End,
    /// Windows to go to the right and down.
    Screens(f32, f32),
    /// Points to go to the right and down.
    By(Vec2),
}

/// What the mouse does on the score.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pointer {
    /// Nothing.
    Look,
    Pan,
    Zoom,
    /// Chooses music, and drags it elsewhere.
    Choose,
    /// The same, where Tab goes from one handle to the next.
    Handles,
    Write,
    /// Chooses where to type.
    Type,
}

/// A point on a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub(crate) page: usize,
    pub(crate) at: Point,
}

/// Makes what a tool draws over the pages, for where the mouse is.
pub(crate) type Draw<'a> = dyn Fn(&[Page], Option<Spot>) -> Vec<Ink> + 'a;

/// What the mouse does for a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gesture {
    Click,
    /// The second of two clicks. The first was a [`Gesture::Click`].
    DoubleClick,
    /// The start of dragging, at the point where the button went down.
    Start,
    Move,
    End,
    /// The right button asks for a menu.
    Menu,
}

/// A gesture for the tool, and where on the score it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Touch {
    pub(crate) gesture: Gesture,
    /// Nothing beside the pages.
    pub(crate) spot: Option<Spot>,
    pub(crate) modifiers: egui::Modifiers,
}

pub(crate) struct Canvas {
    arrangement: Arrangement,
    /// 1.0 is the size on paper.
    scale: f32,
    fit: Fit,
    /// The zoom that a double right-click goes back to.
    last_zoom: (f32, Fit),
    /// The score's position at the top left of the window.
    offset: Vec2,
    window: Vec2,
    /// A new scale, and the point in the window that stays where it is.
    next_scale: Option<(f32, Vec2)>,
    next_move: Option<Move>,
    current_page: usize,
    has_focus: bool,
    /// A place to bring into the window.
    revealed: Option<Line>,
    /// The last frame's cursor.
    last_cursor: Option<Cursor>,
    drawings: HashMap<usize, Drawing>,
    /// Where the score is in the window, and the pages that can be seen.
    area: Rect,
    papers: Vec<(usize, Rect)>,
    /// The scale in the frame before.
    drawn_scale: f32,
}

/// The line that follows the music.
#[derive(Clone, Copy)]
struct Cursor {
    line: Line,
    /// See [`Heard::starts`].
    starts: usize,
    /// Whether it was in the window.
    is_seen: bool,
}

/// A page already turned into triangles, with the scales it is right for.
struct Drawing {
    scale: f32,
    pixels_per_point: f32,
    mesh: Arc<Mesh>,
}

impl Canvas {
    pub(crate) fn new(arrangement: Arrangement) -> Self {
        Self {
            arrangement,
            scale: 1.0,
            fit: Fit::Page,
            last_zoom: (1.0, Fit::Off),
            offset: Vec2::ZERO,
            window: Vec2::ZERO,
            next_scale: None,
            next_move: None,
            current_page: 0,
            has_focus: false,
            revealed: None,
            last_cursor: None,
            drawings: HashMap::new(),
            area: Rect::NOTHING,
            papers: Vec::new(),
            drawn_scale: 0.0,
        }
    }

    /// Whether the keyboard belongs to the score.
    pub(crate) fn has_focus(&self) -> bool {
        self.has_focus
    }

    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }

    /// Where the score was shown last in the window.
    pub(crate) fn area(&self) -> Rect {
        self.area
    }

    /// Where a point of a page is in the window, if the page can be seen.
    pub(crate) fn on_screen(&self, page: usize, x: Length, y: Length) -> Option<Pos2> {
        let (_, paper) = self.papers.iter().find(|(index, _)| *index == page)?;
        let from_corner = vec2(
            page::inches(x.to_inches(), self.scale),
            page::inches(y.to_inches(), self.scale),
        );
        Some(paper.min + from_corner)
    }

    /// The page that someone is looking at, counted from 0.
    pub(crate) fn current_page(&self) -> usize {
        self.current_page
    }

    pub(crate) fn arrange(&mut self, arrangement: Arrangement) {
        if self.arrangement != arrangement {
            self.arrangement = arrangement;
            self.next_move = Some(Move::Page(self.current_page));
        }
    }

    /// Forgets the old score's drawings and goes to the start of the new one.
    pub(crate) fn show_new_score(&mut self) {
        self.drawings.clear();
        self.last_cursor = None;
        self.current_page = 0;
        self.next_move = Some(Move::Start);
    }

    /// Forgets the drawings of the pages that an edit changed.
    pub(crate) fn show_edited(&mut self, changed: &[usize], count: usize) {
        self.drawings
            .retain(|index, _| *index < count && !changed.contains(index));
        self.current_page = self.current_page.min(count.saturating_sub(1));
    }

    /// Scrolls just far enough to show a place.
    pub(crate) fn reveal(&mut self, line: Line) {
        self.revealed = Some(line);
    }

    pub(crate) fn zoom_in(&mut self) {
        self.zoom_to(self.scale * ZOOM_STEP);
    }

    pub(crate) fn zoom_out(&mut self) {
        self.zoom_to(self.scale / ZOOM_STEP);
    }

    pub(crate) fn zoom_to(&mut self, scale: f32) {
        self.zoom_around(scale, self.window / 2.0);
    }

    fn zoom_around(&mut self, scale: f32, point: Vec2) {
        self.last_zoom = (self.scale, self.fit);
        self.next_scale = Some((scale, point));
        self.fit = Fit::Off;
    }

    /// Keeps a whole page in the window until the next zoom.
    pub(crate) fn fit_page(&mut self) {
        self.last_zoom = (self.scale, self.fit);
        self.fit = Fit::Page;
        self.next_move = Some(Move::Page(self.current_page));
    }

    /// Keeps a page as wide as the window until the next zoom.
    pub(crate) fn fit_width(&mut self) {
        self.last_zoom = (self.scale, self.fit);
        self.fit = Fit::Width;
    }

    fn zoom_back(&mut self, point: Vec2) {
        let (scale, fit) = self.last_zoom;
        self.zoom_around(scale, point);
        self.fit = fit;
    }

    pub(crate) fn go(&mut self, to: Move) {
        self.next_move = Some(to);
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        text: &Text,
        pages: &[Page],
        pointer: Pointer,
        heard: Option<Heard>,
        draw: Option<&Draw<'_>>,
    ) -> Option<Touch> {
        let mut cursor = heard.and_then(|heard| {
            Some(Cursor {
                line: cursor::find(pages, &heard)?,
                starts: heard.starts,
                is_seen: false,
            })
        });
        let mut click = None;
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let area = ui.max_rect();
            self.area = area;
            let desk = if self.arrangement == Arrangement::Strips {
                Color32::WHITE
            } else {
                theme::desk(ui.visuals())
            };
            ui.painter().rect_filled(area, 0.0, desk);

            let style = ui.style_mut();
            // The wheel moves along Scroll View without Shift.
            style.always_scroll_the_only_direction = self.arrangement == Arrangement::Strips;
            // The fade at the edges would tint the paper.
            style.spacing.scroll.fade.strength = 0.0;
            // The scroll area takes a jump into a score that just grew, as
            // when zooming in, for a pull past its end, and springs back.
            style.spacing.scroll.kinetic.rubber_band = false;

            let before = self.offset;
            let was_moved = self.next_move.is_some();
            let size = (self.scale, self.window);
            let sheet = self.update(pages, area.size());
            let is_playing = heard.is_some_and(|heard| heard.is_playing);
            if is_playing && size != (self.scale, self.window) {
                // Zooming must not lose the music. Looking elsewhere may.
                self.last_cursor = self.last_cursor.filter(|last| !last.is_seen);
                self.follow(&sheet, cursor);
            } else if !was_moved || self.is_chosen(cursor) {
                self.follow(&sheet, cursor);
            }
            if let Some(line) = self.revealed.take() {
                self.bring_in(&sheet, line);
            }
            let mut scroll = ScrollArea::both()
                .id_salt(self.arrangement == Arrangement::Strips)
                .auto_shrink(false);
            if self.offset != before {
                scroll = scroll.scroll_offset(self.offset);
            }
            let output = scroll.show_viewport(ui, |ui, view| {
                let (content, _) = ui.allocate_exact_size(sheet.size, Sense::hover());
                let score = self.point(ui, text, area, pointer);
                self.draw(ui, text, pages, &sheet, view, content.min);
                if let Some(draw) = draw {
                    let spot = |at: Pos2| self.spot(&sheet, at - content.min.to_vec2());
                    let hovered = score.hover_pos().and_then(spot);
                    for ink in draw(pages, hovered) {
                        if ink.page >= sheet.pages.len() {
                            continue;
                        }
                        let paper = sheet.pages[ink.page].translate(content.min.to_vec2());
                        let corner = paper.min.round_to_pixels(ui.pixels_per_point());
                        let paper = Rect::from_min_size(corner, paper.size());
                        let painter = ui.painter().with_clip_rect(paper.intersect(ui.clip_rect()));
                        for (from, to) in &ink.areas {
                            let place = |at: &Point| {
                                let x = page::inches(at.x.to_inches(), self.scale);
                                let y = page::inches(at.y.to_inches(), self.scale);
                                paper.min + vec2(x, y)
                            };
                            let area = Rect::from_two_pos(place(from), place(to));
                            painter.rect_filled(area, 0.0, ink.color);
                        }
                        page::paint_in(&painter, paper, &ink.instructions, self.scale, ink.color);
                    }
                }
                // A finger that drags moves the pages.
                let touch = ui.input(egui::InputState::any_touches);
                let gesture = gesture(&score).filter(|gesture| match gesture {
                    Gesture::Menu => true,
                    Gesture::Click | Gesture::DoubleClick => draw.is_some(),
                    _ => draw.is_some() && !touch,
                });
                if let Some(gesture) = gesture {
                    let spot = |at: Pos2| self.spot(&sheet, at - content.min.to_vec2());
                    let at = if gesture == Gesture::Start {
                        ui.input(|input| input.pointer.press_origin())
                    } else {
                        score.interact_pointer_pos()
                    };
                    click = Some(Touch {
                        gesture,
                        spot: at.and_then(spot),
                        modifiers: ui.input(|input| input.modifiers),
                    });
                }
                if let Some(cursor) = cursor {
                    let line = self
                        .on_sheet(&sheet, cursor.line)
                        .translate(content.min.to_vec2());
                    let line = line.round_to_pixels(ui.pixels_per_point());
                    ui.painter().rect_filled(line, 0.0, theme::CURSOR);
                }
            });
            self.offset = output.state.clamped_offset();
            let view = Rect::from_min_size(self.offset.to_pos2(), self.window);
            self.current_page = sheet.current_page(view);
            if let Some(cursor) = &mut cursor {
                cursor.is_seen = view.intersects(self.on_sheet(&sheet, cursor.line));
            }
            self.last_cursor = cursor;
        });
        click
    }

    /// The page and the place on it at a point of the whole score.
    fn spot(&self, sheet: &Sheet, at: Pos2) -> Option<Spot> {
        let page = sheet.pages.iter().position(|paper| paper.contains(at))?;
        let on_paper = (at - sheet.pages[page].min) / page::inches(1.0, self.scale);
        Some(Spot {
            page,
            at: Point {
                x: ink::inches(on_paper.x.into()),
                y: ink::inches(on_paper.y.into()),
            },
        })
    }

    /// Scrolls just far enough to show a line.
    fn bring_in(&mut self, sheet: &Sheet, line: Line) {
        if line.page >= sheet.pages.len() {
            return;
        }
        let line = self.on_sheet(sheet, line);
        // Some room to see what comes next, and for notes above and below.
        let margin = vec2(self.window.x / 6.0, line.height() / 2.0);
        let line = line.expand2(margin.min(self.window / 3.0));
        let into = |offset: f32, window: f32, from: f32, to: f32| {
            if from < offset || to - from > window {
                from
            } else {
                offset.max(to - window)
            }
        };
        self.offset = vec2(
            into(self.offset.x, self.window.x, line.left(), line.right()),
            into(self.offset.y, self.window.y, line.top(), line.bottom()),
        );
        let last = (sheet.size - self.window).max(Vec2::ZERO);
        self.offset = self.offset.clamp(Vec2::ZERO, last);
    }

    /// Where a line of the cursor is on the whole score.
    fn on_sheet(&self, sheet: &Sheet, line: Line) -> Rect {
        let paper = sheet.pages[line.page];
        let from = vec2(
            page::inches(line.x, self.scale),
            page::inches(line.top, self.scale),
        );
        let height = page::inches(line.bottom - line.top, self.scale);
        // It stands out a little from the staves, and never gets too thin to see.
        let beyond = page::inches(CURSOR_BEYOND, self.scale);
        let width = page::inches(CURSOR_WIDTH, self.scale).max(2.0);
        let corner = paper.min + from - vec2(width / 2.0, beyond);
        Rect::from_min_size(corner, vec2(width, height + 2.0 * beyond))
    }

    /// Whether someone has just chosen where to play from.
    fn is_chosen(&self, cursor: Option<Cursor>) -> bool {
        let starts = |cursor: Option<Cursor>| cursor.map(|cursor| cursor.starts);
        starts(self.last_cursor) != starts(cursor)
    }

    /// Scrolls to the music that is heard, unless someone looks elsewhere.
    fn follow(&mut self, sheet: &Sheet, cursor: Option<Cursor>) {
        let Some(cursor) = cursor else {
            return;
        };
        // Someone who chooses where to play wants to see it.
        let last = self.last_cursor.filter(|last| last.starts == cursor.starts);
        if last.is_some_and(|last| last.line == cursor.line || !last.is_seen) {
            return;
        }
        // Within a system, someone may scroll up or down without being pulled back.
        let is_same_system = last.is_some_and(|last| {
            let system = |line: Line| (line.page, line.top.to_bits());
            system(last.line) == system(cursor.line)
        });
        let page = cursor.line.page;
        let line = self.on_sheet(sheet, cursor.line);
        let view = Rect::from_min_size(self.offset.to_pos2(), self.window);
        let margin = PAGE_GAP.min(self.window.min_elem() / 4.0);
        if line.left() < view.left() || line.right() > view.right() {
            self.offset.x = line.left() - self.window.x * 0.1;
        }
        let is_cut = if line.height() + 2.0 * margin <= view.height() {
            line.top() < view.top() || line.bottom() > view.bottom()
        } else {
            // A system taller than the window can only show its upper part.
            line.top() < view.top() || line.top() > view.center().y
        };
        if !is_same_system && is_cut {
            let is_whole = sheet.pages[page].height() + PAGE_GAP <= view.height();
            let top = if is_whole {
                sheet.pages[page].top() - PAGE_GAP
            } else {
                line.top() - margin
            };
            self.offset.y = top;
        }
        let last = (sheet.size - self.window).max(Vec2::ZERO);
        self.offset = self.offset.clamp(Vec2::ZERO, last);
    }

    /// Reacts to the mouse and to touch.
    fn point(&mut self, ui: &Ui, text: &Text, area: Rect, pointer: Pointer) -> egui::Response {
        let score = ui.interact(area, ui.scope_id().with("score"), Sense::click_and_drag());
        score.widget_info(|| {
            egui::WidgetInfo::labeled(Role::ScrollView, true, text.get("score-label"))
        });
        if score.clicked() {
            score.request_focus();
        }
        // Someone who writes goes on with the keyboard right away.
        let has_keys = matches!(pointer, Pointer::Write | Pointer::Choose | Pointer::Handles);
        if has_keys
            && ui.memory(|memory| memory.focused().is_none() && memory.top_modal_layer().is_none())
            && !egui::Popup::is_any_open(ui.ctx())
        {
            score.request_focus();
        }
        self.has_focus = score.has_focus();
        if self.has_focus && has_keys {
            // The arrows and Escape have work here, and Tab writes a rest
            // or goes to the next handle.
            let keys = egui::EventFilter {
                tab: matches!(pointer, Pointer::Write | Pointer::Handles),
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(score.id, keys));
        }
        let at = ui.input(|input| input.pointer.hover_pos());
        let at = at.map_or(self.window / 2.0, |position| position - area.min);

        // The mouse wheel with Ctrl, and pinching.
        let zoom = ui.input(egui::InputState::zoom_delta);
        #[expect(clippy::float_cmp, reason = "exactly 1 when nobody zooms")]
        if zoom != 1.0 && score.contains_pointer() {
            self.next_scale = Some((self.scale * zoom, at));
            self.fit = Fit::Off;
        }

        let touch = ui.input(egui::InputState::any_touches);
        let pan = score.dragged_by(PointerButton::Secondary)
            || score.dragged_by(PointerButton::Middle)
            || score.dragged_by(PointerButton::Primary) && (pointer == Pointer::Pan || touch);
        if pan {
            self.next_move = Some(Move::By(-score.drag_delta()));
            ui.ctx().request_repaint();
        }
        if score.double_clicked_by(PointerButton::Secondary) {
            self.zoom_back(at);
            ui.ctx().request_repaint();
        } else if pointer == Pointer::Zoom && score.clicked() {
            let out = ui.input(|input| input.modifiers.command);
            let step = if out { 1.0 / ZOOM_STEP } else { ZOOM_STEP };
            self.zoom_around(self.scale * step, at);
            ui.ctx().request_repaint();
        }

        let cursor = match pointer {
            _ if pan => Some(CursorIcon::Grabbing),
            Pointer::Pan => Some(CursorIcon::Grab),
            Pointer::Zoom if ui.input(|input| input.modifiers.command) => Some(CursorIcon::ZoomOut),
            Pointer::Zoom => Some(CursorIcon::ZoomIn),
            Pointer::Type => Some(CursorIcon::Text),
            Pointer::Look | Pointer::Choose | Pointer::Handles | Pointer::Write => None,
        };
        match cursor {
            Some(cursor) => score.on_hover_and_drag_cursor(cursor),
            None => score,
        }
    }

    /// Applies zooming, moves and a new window size, and lays out the pages.
    fn update(&mut self, pages: &[Page], window: Vec2) -> Sheet {
        let old = Sheet::new(pages, self.scale, self.window, self.arrangement);
        let Some(current) = pages.get(self.current_page).or(pages.first()) else {
            return Sheet::new(pages, self.scale, window, self.arrangement);
        };
        let resized = self.window != window;
        self.window = window;

        let strips = self.arrangement == Arrangement::Strips;
        let margin = if strips { 0.0 } else { 2.0 * PAGE_GAP };
        let fitted = (window - Vec2::splat(margin)) / Sheet::unit(current, self.arrangement);
        match self.fit {
            // Strips only have a height to fit.
            Fit::Page | Fit::Width if strips => {
                self.next_scale = Some((fitted.y, vec2(0.0, 0.0)));
            }
            Fit::Page => {
                self.next_scale = Some((fitted.min_elem(), Vec2::ZERO));
                if resized && self.next_move.is_none() {
                    self.next_move = Some(Move::Page(self.current_page));
                }
            }
            Fit::Width => self.next_scale = Some((fitted.x, vec2(window.x / 2.0, 0.0))),
            Fit::Off => {}
        }

        let mut sheet = Sheet::new(pages, self.scale, window, self.arrangement);
        if let Some((scale, fixed)) = self.next_scale.take() {
            let scale = scale.clamp(MIN_SCALE, MAX_SCALE);
            #[expect(clippy::float_cmp, reason = "the same scale needs no work")]
            if scale != self.scale {
                self.scale = scale;
                sheet = Sheet::new(pages, scale, window, self.arrangement);
                let position = old.position(self.offset + fixed);
                self.offset = sheet.point(position) - fixed;
            }
        }
        match self.next_move.take() {
            Some(Move::Page(index)) => self.go_to(&sheet, index.min(pages.len() - 1)),
            Some(Move::NextRow) => self.go_to(&sheet, sheet.stop_from(self.current_page, true)),
            Some(Move::PreviousRow) => {
                self.go_to(&sheet, sheet.stop_from(self.current_page, false));
            }
            Some(Move::Start) => self.offset = Vec2::ZERO,
            Some(Move::End) if strips => self.offset.x = sheet.size.x,
            Some(Move::End) => self.offset.y = sheet.size.y,
            Some(Move::Screens(right, down)) => {
                // Page Down goes to the right in Scroll View.
                let by = if strips {
                    vec2(right + down, 0.0)
                } else {
                    vec2(right, down)
                };
                // Keep a little of the last screen, to not lose the place.
                self.offset += by * window * 0.9;
            }
            Some(Move::By(distance)) => self.offset += distance,
            None => {}
        }
        let last = (sheet.size - window).max(Vec2::ZERO);
        self.offset = self.offset.clamp(Vec2::ZERO, last);
        sheet
    }

    fn go_to(&mut self, sheet: &Sheet, page: usize) {
        let paper = sheet.pages[page];
        if self.arrangement == Arrangement::Strips {
            self.offset.x = paper.left();
            return;
        }
        self.offset.y = paper.top() - PAGE_GAP;
        // Keep the place across a wide page, but never miss it.
        if paper.left() > self.offset.x + self.window.x || paper.right() < self.offset.x {
            self.offset.x = paper.left() - PAGE_GAP;
        }
    }

    fn draw(
        &mut self,
        ui: &Ui,
        text: &Text,
        pages: &[Page],
        sheet: &Sheet,
        view: Rect,
        origin: Pos2,
    ) {
        let visible = sheet.pages_in(view);
        // While the zoom moves, pages only stretch. They get sharp once it stops.
        #[expect(clippy::float_cmp, reason = "any other scale needs a new drawing")]
        let is_zooming = self.scale != self.drawn_scale;
        self.drawn_scale = self.scale;
        if is_zooming {
            ui.ctx().request_repaint();
        }
        self.papers.clear();
        for &index in &visible {
            let paper = sheet.pages[index].translate(origin.to_vec2());
            // The drawing was made for whole pixels, so keep it on them.
            let corner = paper.min.round_to_pixels(ui.pixels_per_point());
            let paper = Rect::from_min_size(corner, paper.size());
            self.papers.push((index, paper));

            let response = ui.interact(paper, ui.scope_id().with(("page", index)), Sense::hover());
            response.widget_info(|| {
                let mut values = FluentArgs::new();
                values.set("number", index + 1);
                values.set("count", pages.len());
                let label = text.get_with("page-label", &values);
                egui::WidgetInfo::labeled(Role::Image, true, label)
            });

            if self.arrangement != Arrangement::Strips {
                let edge = Stroke::new(1.0, Color32::from_black_alpha(60));
                let shadow = paper.translate(vec2(0.0, 2.0)).expand(1.0);
                ui.painter()
                    .rect_filled(shadow, 2.0, Color32::from_black_alpha(40));
                ui.painter()
                    .rect(paper, 0.0, Color32::WHITE, edge, StrokeKind::Outside);
            }
            let stretched = is_zooming.then(|| self.stretched(index)).flatten();
            let mut mesh = stretched
                .unwrap_or_else(|| Mesh::clone(&self.drawing(ui.ctx(), index, &pages[index])));
            mesh.translate(paper.min.to_vec2());
            ui.painter().with_clip_rect(paper).add(Shape::mesh(mesh));
        }
        if !is_zooming {
            self.prepare_neighbour(ui.ctx(), pages, &visible);
        }
    }

    /// Draws one page beside the visible ones ahead of time, so that scrolling
    /// does not have to wait for it, and forgets those far away.
    fn prepare_neighbour(&mut self, ctx: &Context, pages: &[Page], visible: &[usize]) {
        let (Some(first), Some(last)) = (visible.first(), visible.last()) else {
            return;
        };
        let near = first.saturating_sub(1)..(last + 2).min(pages.len());
        self.drawings.retain(|index, _| near.contains(index));
        let missing = near.into_iter().find(|index| !self.is_ready(ctx, *index));
        if let Some(index) = missing {
            self.drawing(ctx, index, &pages[index]);
            ctx.request_repaint();
        }
    }

    /// The drawing of a page for another scale, if it still looks right.
    fn stretched(&self, index: usize) -> Option<Mesh> {
        let drawing = self.drawings.get(&index)?;
        let factor = self.scale / drawing.scale;
        if !(0.5..=2.0).contains(&factor) {
            return None;
        }
        let mut mesh = Mesh::clone(&drawing.mesh);
        for vertex in &mut mesh.vertices {
            vertex.pos = (vertex.pos.to_vec2() * factor).to_pos2();
        }
        Some(mesh)
    }

    fn is_ready(&self, ctx: &Context, index: usize) -> bool {
        #[expect(clippy::float_cmp, reason = "any other scale needs a new drawing")]
        self.drawings.get(&index).is_some_and(|drawing| {
            drawing.scale == self.scale && drawing.pixels_per_point == ctx.pixels_per_point()
        })
    }

    fn drawing(&mut self, ctx: &Context, index: usize, page: &Page) -> Arc<Mesh> {
        if !self.is_ready(ctx, index) {
            let drawing = Drawing {
                scale: self.scale,
                pixels_per_point: ctx.pixels_per_point(),
                mesh: Arc::new(triangles(ctx, page, self.scale)),
            };
            self.drawings.insert(index, drawing);
        }
        Arc::clone(&self.drawings[&index].mesh)
    }
}

/// What the buttons of the mouse do.
fn gesture(score: &egui::Response) -> Option<Gesture> {
    let button = PointerButton::Primary;
    Some(if score.double_clicked_by(PointerButton::Secondary) {
        return None;
    } else if score.secondary_clicked() {
        Gesture::Menu
    } else if score.double_clicked() {
        Gesture::DoubleClick
    } else if score.clicked() {
        Gesture::Click
    } else if score.drag_started_by(button) {
        Gesture::Start
    } else if score.drag_stopped_by(button) {
        Gesture::End
    } else if score.dragged_by(button) {
        Gesture::Move
    } else {
        return None;
    })
}

/// Turns a page into triangles, with its top left corner at zero.
fn triangles(ctx: &Context, page: &Page, scale: f32) -> Mesh {
    // Nothing shows this layer. It only collects what the page draws.
    let layer = LayerId::new(Order::Background, Id::unique("page drawing"));
    let painter = Painter::new(ctx.clone(), layer, Rect::EVERYTHING);
    let paper = Rect::from_min_size(Pos2::ZERO, page::size(page, scale));
    page::paint(&painter, paper, page, scale);
    let shapes = ctx.graphics_mut(|graphics| std::mem::take(graphics.entry(layer)));
    let shapes = shapes.all_entries().cloned().collect();

    let mut all = Mesh::default();
    for part in ctx.tessellate(shapes, ctx.pixels_per_point()) {
        if let Primitive::Mesh(mesh) = part.primitive {
            all.append(mesh);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use melodia_engrave::{MeasureArea, Point};
    use melodia_model::{Document, Fraction, Length};
    use melodia_play::Place;

    use super::*;

    const WINDOW: Vec2 = vec2(400.0, 400.0);

    struct Score {
        canvas: Canvas,
        text: Text,
        pages: Vec<Page>,
        heard: Heard,
    }

    /// A page of 20 by 20 inches with four systems of one measure. Each is 10
    /// inches wide and as many tenths of an inch high.
    fn score(height: i32) -> Harness<'static, Score> {
        let document = Document::with_instrument("", &[], 4);
        let piece = &document.pieces[0];
        let inches = |tenths: i32| Length::from_evpu(tenths * 288 / 10);
        let area = |index: usize| {
            let top = 10 + i32::try_from(index).unwrap() * 45;
            MeasureArea {
                piece: piece.id,
                measure: piece.measures[index].id,
                index,
                top_left: Point {
                    x: inches(10),
                    y: inches(top),
                },
                bottom_right: Point {
                    x: inches(110),
                    y: inches(top + height),
                },
                moments: Vec::new(),
                staves: Vec::new(),
            }
        };
        let page = Page {
            width: inches(200),
            height: inches(200),
            instructions: Vec::new(),
            measures: (0..4).map(area).collect(),
        };
        let mut canvas = Canvas::new(Arrangement::Single);
        canvas.zoom_to(1.0);
        let score = Score {
            canvas,
            text: Text::new(&["en".to_owned()]),
            pages: vec![page],
            heard: Heard {
                piece: piece.id,
                place: Place {
                    measure: 0,
                    at: Fraction::ZERO,
                },
                length: Fraction::WHOLE,
                starts: 1,
                is_playing: true,
            },
        };
        let show = |ui: &mut Ui, score: &mut Score| {
            let heard = Some(score.heard);
            let (text, pages) = (&score.text, &score.pages);
            score
                .canvas
                .show(ui, text, pages, Pointer::Look, heard, None);
        };
        let mut window = Harness::builder()
            .with_size(WINDOW)
            .build_ui_state(show, score);
        window.run();
        window
    }

    fn play_to(window: &mut Harness<'_, Score>, measure: usize, eighths: i64) {
        let at = Fraction::new(eighths, 8);
        window.state_mut().heard.place = Place { measure, at };
        window.run();
    }

    fn is_seen(window: &Harness<'_, Score>) -> bool {
        window.state().canvas.last_cursor.unwrap().is_seen
    }

    #[test]
    fn the_window_follows_the_music() {
        let mut window = score(20);
        for measure in 0..4 {
            for eighths in 0..8 {
                play_to(&mut window, measure, eighths);
                assert!(is_seen(&window), "{measure} {eighths}");
            }
        }
    }

    #[test]
    fn a_system_taller_than_the_window_shows_its_top() {
        let mut window = score(43);
        for measure in 0..4 {
            play_to(&mut window, measure, 0);
            let top = 96.0 * (1.0 + 4.5 * measure as f32) + PAGE_GAP;
            let offset = window.state().canvas.offset.y;
            assert!(
                (offset..offset + WINDOW.y / 2.0).contains(&top),
                "{measure}"
            );
        }
    }

    #[test]
    fn someone_can_look_elsewhere_while_music_plays() {
        for away in [Move::Screens(1.5, 0.0), Move::By(vec2(0.0, 900.0))] {
            let mut window = score(20);
            window.state_mut().canvas.go(away);
            play_to(&mut window, 0, 1);
            let offset = window.state().canvas.offset;
            assert!(!is_seen(&window));
            play_to(&mut window, 1, 0);
            assert_eq!(window.state().canvas.offset, offset);
            // Choosing where to play brings the music back.
            window.state_mut().heard.starts += 1;
            window.run();
            assert!(is_seen(&window));
        }
    }

    #[test]
    fn zooming_keeps_the_music_in_the_window() {
        let mut window = score(20);
        window.state_mut().canvas.zoom_to(3.0);
        window.run();
        assert!(is_seen(&window));
        play_to(&mut window, 1, 0);
        assert!(is_seen(&window));
    }
}

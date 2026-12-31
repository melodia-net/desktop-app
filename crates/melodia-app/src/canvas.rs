//! Shows the pages of a score, and scrolls and zooms through them.

use std::{collections::HashMap, sync::Arc};

use egui::{
    Color32, Context, Id, LayerId, Mesh, Order, Painter, Pos2, Rect, Role, ScrollArea, Sense,
    Shape, Stroke, StrokeKind, Ui, Vec2, emath::GuiRounding as _, epaint::Primitive, vec2,
};
use fluent_bundle::FluentArgs;
use melodia_engrave::Page;

use crate::{page, text::Text, theme};

const PAGE_GAP: f32 = 16.0;
const ZOOM_STEP: f32 = 1.25;
const MIN_SCALE: f32 = 0.1;
const MAX_SCALE: f32 = 16.0;

/// What keeps the zoom in step with the window.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fit {
    Page,
    Width,
    Off,
}

/// A move to make once the next frame knows the window's size.
#[derive(Clone, Copy)]
enum Move {
    Page(usize),
    Screens(f32),
    End,
}

pub(crate) struct Canvas {
    /// 1.0 is the size on paper.
    scale: f32,
    fit: Fit,
    /// The score's position at the top left of the window.
    offset: Vec2,
    window: Vec2,
    /// A new scale, and the point in the window that stays where it is.
    next_scale: Option<(f32, Vec2)>,
    next_move: Option<Move>,
    current_page: usize,
    drawings: HashMap<usize, Drawing>,
}

/// A page already turned into triangles, with the scales it is right for.
struct Drawing {
    scale: f32,
    pixels_per_point: f32,
    mesh: Arc<Mesh>,
}

impl Canvas {
    pub(crate) fn new() -> Self {
        Self {
            scale: 1.0,
            fit: Fit::Page,
            offset: Vec2::ZERO,
            window: Vec2::ZERO,
            next_scale: None,
            next_move: None,
            current_page: 0,
            drawings: HashMap::new(),
        }
    }

    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }

    /// The page that someone is looking at, counted from 0.
    pub(crate) fn current_page(&self) -> usize {
        self.current_page
    }

    pub(crate) fn zoom_in(&mut self) {
        self.zoom_to(self.scale * ZOOM_STEP);
    }

    pub(crate) fn zoom_out(&mut self) {
        self.zoom_to(self.scale / ZOOM_STEP);
    }

    pub(crate) fn zoom_to(&mut self, scale: f32) {
        self.next_scale = Some((scale, self.window / 2.0));
        self.fit = Fit::Off;
    }

    /// Keeps a whole page in the window until the next zoom.
    pub(crate) fn fit_page(&mut self) {
        self.fit = Fit::Page;
        self.next_move = Some(Move::Page(self.current_page));
    }

    /// Keeps a page as wide as the window until the next zoom.
    pub(crate) fn fit_width(&mut self) {
        self.fit = Fit::Width;
    }

    pub(crate) fn go_to_page(&mut self, index: usize) {
        self.next_move = Some(Move::Page(index));
    }

    pub(crate) fn go_to_end(&mut self) {
        self.next_move = Some(Move::End);
    }

    pub(crate) fn scroll_screens(&mut self, screens: f32) {
        self.next_move = Some(Move::Screens(screens));
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, text: &Text, pages: &[Page]) {
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let area = ui.max_rect();
            ui.painter()
                .rect_filled(area, 0.0, theme::desk(ui.visuals()));
            if let Some(pointer) = ui.input(|input| input.pointer.hover_pos())
                && ui.rect_contains_pointer(area)
            {
                let zoom = ui.input(egui::InputState::zoom_delta);
                #[expect(clippy::float_cmp, reason = "exactly 1 when nobody zooms")]
                if zoom != 1.0 {
                    self.next_scale = Some((self.scale * zoom, pointer - area.min));
                    self.fit = Fit::Off;
                }
            }

            // The fade at the edges would tint the paper.
            let style = &mut ui.spacing_mut().scroll;
            style.fade.strength = 0.0;
            // The scroll area takes a jump into a score that just grew, as
            // when zooming in, for a pull past its end, and springs back.
            style.kinetic.rubber_band = false;
            let before = self.offset;
            let sheet = self.update(pages, area.size());
            let mut scroll = ScrollArea::both().auto_shrink(false);
            if self.offset != before {
                scroll = scroll.scroll_offset(self.offset);
            }
            let output = scroll.show_viewport(ui, |ui, view| {
                let (content, _) = ui.allocate_exact_size(sheet.size, Sense::hover());
                self.draw(ui, text, pages, &sheet, view, content.min);
            });
            self.offset = output.state.clamped_offset();
            self.current_page = sheet.current_page(self.offset.y, self.window.y);
        });
    }

    /// Applies zooming, moves and a new window size, and lays out the pages.
    fn update(&mut self, pages: &[Page], window: Vec2) -> Sheet {
        let old = Sheet::new(pages, self.scale, self.window);
        let Some(current) = pages.get(self.current_page).or(pages.first()) else {
            return old;
        };
        let resized = self.window != window;
        self.window = window;

        let space = window - Vec2::splat(2.0 * PAGE_GAP);
        let fitted = space / page::size(current, 1.0);
        match self.fit {
            Fit::Page => {
                self.next_scale = Some((fitted.min_elem(), Vec2::ZERO));
                if resized && self.next_move.is_none() {
                    self.next_move = Some(Move::Page(self.current_page));
                }
            }
            Fit::Width => self.next_scale = Some((fitted.x, vec2(window.x / 2.0, 0.0))),
            Fit::Off => {}
        }

        let mut sheet = Sheet::new(pages, self.scale, window);
        if let Some((scale, fixed)) = self.next_scale.take() {
            let scale = scale.clamp(MIN_SCALE, MAX_SCALE);
            #[expect(clippy::float_cmp, reason = "the same scale needs no work")]
            if scale != self.scale {
                self.scale = scale;
                sheet = Sheet::new(pages, scale, window);
                let position = old.position(self.offset + fixed);
                self.offset = sheet.point(position) - fixed;
            }
        }
        match self.next_move.take() {
            Some(Move::Page(index)) => {
                let paper = sheet.pages[index.min(pages.len() - 1)];
                self.offset.y = paper.top() - PAGE_GAP;
                if paper.width() > window.x {
                    self.offset.x = self.offset.x.max(paper.left() - PAGE_GAP);
                }
            }
            Some(Move::Screens(screens)) => {
                // Keep a little of the last screen, to not lose the place.
                self.offset.y += screens * window.y * 0.9;
            }
            Some(Move::End) => self.offset.y = sheet.size.y,
            None => {}
        }
        let last = (sheet.size - window).max(Vec2::ZERO);
        self.offset = self.offset.clamp(Vec2::ZERO, last);
        sheet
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
        for index in visible.clone() {
            let paper = sheet.pages[index].translate(origin.to_vec2());
            // The drawing was made for whole pixels, so keep it on them.
            let corner = paper.min.round_to_pixels(ui.pixels_per_point());
            let paper = Rect::from_min_size(corner, paper.size());

            let response = ui.interact(paper, Id::unique(("page", index)), Sense::hover());
            response.widget_info(|| {
                let mut values = FluentArgs::new();
                values.set("number", index + 1);
                values.set("count", pages.len());
                let label = text.get_with("page-label", &values);
                egui::WidgetInfo::labeled(Role::Image, true, label)
            });

            let edge = Stroke::new(1.0, Color32::from_black_alpha(60));
            let shadow = paper.translate(vec2(0.0, 2.0)).expand(1.0);
            ui.painter()
                .rect_filled(shadow, 2.0, Color32::from_black_alpha(40));
            ui.painter()
                .rect(paper, 0.0, Color32::WHITE, edge, StrokeKind::Outside);
            let mut mesh = Mesh::clone(&self.drawing(ui.ctx(), index, &pages[index]));
            mesh.translate(paper.min.to_vec2());
            ui.painter().with_clip_rect(paper).add(Shape::mesh(mesh));
        }
        self.prepare_neighbour(ui.ctx(), pages, &visible);
    }

    /// Draws one page beside the visible ones ahead of time, so that scrolling
    /// does not have to wait for it, and forgets those far away.
    fn prepare_neighbour(
        &mut self,
        ctx: &Context,
        pages: &[Page],
        visible: &std::ops::Range<usize>,
    ) {
        let near = visible.start.saturating_sub(1)..(visible.end + 1).min(pages.len());
        self.drawings.retain(|index, _| near.contains(index));
        let missing = near.into_iter().find(|index| !self.is_ready(ctx, *index));
        if let Some(index) = missing {
            self.drawing(ctx, index, &pages[index]);
            ctx.request_repaint();
        }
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

/// Where each page is, in points from the top left of the whole score.
struct Sheet {
    pages: Vec<Rect>,
    size: Vec2,
}

impl Sheet {
    fn new(pages: &[Page], scale: f32, window: Vec2) -> Self {
        let sizes: Vec<Vec2> = pages.iter().map(|page| page::size(page, scale)).collect();
        let widest = sizes.iter().map(|size| size.x).fold(0.0, f32::max);
        let width = (widest + 2.0 * PAGE_GAP).max(window.x);
        let height = sizes.iter().map(|size| size.y + PAGE_GAP).sum::<f32>() + PAGE_GAP;
        let mut top = PAGE_GAP + ((window.y - height) / 2.0).max(0.0);
        let pages = sizes
            .into_iter()
            .map(|size| {
                let paper = Rect::from_min_size(Pos2::new((width - size.x) / 2.0, top), size);
                top = paper.bottom() + PAGE_GAP;
                paper
            })
            .collect();
        Self {
            pages,
            size: vec2(width, height.max(window.y)),
        }
    }

    fn pages_in(&self, view: Rect) -> std::ops::Range<usize> {
        let start = self
            .pages
            .partition_point(|paper| paper.bottom() < view.top());
        let end = self
            .pages
            .partition_point(|paper| paper.top() <= view.bottom());
        start..end.max(start)
    }

    fn page_nearest(&self, y: f32) -> usize {
        self.pages
            .partition_point(|paper| paper.bottom() + PAGE_GAP / 2.0 < y)
            .min(self.pages.len().saturating_sub(1))
    }

    /// The page in the middle of the window, or the first one that is mostly
    /// visible when several fit.
    fn current_page(&self, top: f32, window: f32) -> usize {
        let first = self.page_nearest(top);
        let half = self
            .pages
            .get(first)
            .map_or(0.0, |paper| paper.height() / 2.0);
        self.page_nearest(top + half.min(window / 2.0))
    }

    /// Finds a point as a page and a fraction of its size, which stays the
    /// same at every scale.
    fn position(&self, point: Vec2) -> (usize, Vec2) {
        let index = self.page_nearest(point.y);
        let paper = self.pages[index];
        (index, (point.to_pos2() - paper.min) / paper.size())
    }

    fn point(&self, (index, fraction): (usize, Vec2)) -> Vec2 {
        let paper = self.pages[index];
        (paper.min + fraction * paper.size()).to_vec2()
    }
}

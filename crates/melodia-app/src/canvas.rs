use egui::{Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use fluent_bundle::FluentArgs;
use melodia_engrave::{Instruction, Page, Point};
use melodia_model::Length;

use crate::text::Text;

/// Interface points per inch of paper at 100%.
const POINTS_PER_INCH: f32 = 96.0;
const PAGE_GAP: f32 = 16.0;
const ZOOM_STEP: f32 = 1.25;
const MIN_SCALE: f32 = 0.1;
const MAX_SCALE: f32 = 16.0;

/// Shows the pages of a score.
pub(crate) struct Canvas {
    /// 1.0 is the size on paper.
    scale: f32,
    fit_page: bool,
}

impl Canvas {
    pub(crate) fn new() -> Self {
        Self {
            scale: 1.0,
            fit_page: true,
        }
    }

    pub(crate) fn zoom_in(&mut self) {
        self.set_scale(self.scale * ZOOM_STEP);
    }

    pub(crate) fn zoom_out(&mut self) {
        self.set_scale(self.scale / ZOOM_STEP);
    }

    /// Keeps the first page fitted to the window until the next zoom.
    pub(crate) fn fit_page(&mut self) {
        self.fit_page = true;
    }

    fn set_scale(&mut self, scale: f32) {
        self.scale = scale.clamp(MIN_SCALE, MAX_SCALE);
        self.fit_page = false;
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, text: &Text, pages: &[Page]) {
        egui::CentralPanel::no_frame().show(ui, |ui| {
            // Grey in both themes, so that white paper stands out.
            let desk = Color32::from_gray(if ui.visuals().dark_mode { 32 } else { 208 });
            ui.painter().rect_filled(ui.max_rect(), 0.0, desk);
            if self.fit_page
                && let Some(page) = pages.first()
            {
                let space = ui.available_size() - Vec2::splat(2.0 * PAGE_GAP);
                let fit = space / page_size(page, 1.0);
                self.scale = fit.min_elem().clamp(MIN_SCALE, MAX_SCALE);
            }
            egui::ScrollArea::both()
                .auto_shrink(false)
                .show(ui, |ui| self.pages(ui, text, pages));
        });
    }

    fn pages(&self, ui: &mut egui::Ui, text: &Text, pages: &[Page]) {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.vertical_centered(|ui| {
            for (number, page) in (1..).zip(pages) {
                let size = page_size(page, self.scale) + Vec2::splat(2.0 * PAGE_GAP);
                let (space, response) = ui.allocate_exact_size(size, Sense::hover());
                response.widget_info(|| {
                    let mut values = FluentArgs::new();
                    values.set("number", number);
                    values.set("count", pages.len());
                    let label = text.get_with("page-label", &values);
                    egui::WidgetInfo::labeled(egui::Role::Image, true, label)
                });
                if ui.is_rect_visible(space) {
                    paint(ui.painter(), space.shrink(PAGE_GAP), page, self.scale);
                }
            }
        });
    }
}

fn paint(painter: &egui::Painter, paper: Rect, page: &Page, scale: f32) {
    let outline = Stroke::new(1.0, Color32::from_gray(160));
    painter.rect(paper, 0.0, Color32::WHITE, outline, StrokeKind::Outside);
    let position = |point: &Point| -> Pos2 {
        paper.min + Vec2::new(to_points(point.x, scale), to_points(point.y, scale))
    };
    for instruction in &page.instructions {
        match instruction {
            Instruction::Line {
                from,
                to,
                thickness,
            } => {
                let stroke = Stroke::new(to_points(*thickness, scale), Color32::BLACK);
                painter.line_segment([position(from), position(to)], stroke);
            }
        }
    }
}

fn page_size(page: &Page, scale: f32) -> Vec2 {
    Vec2::new(to_points(page.width, scale), to_points(page.height, scale))
}

#[expect(clippy::cast_possible_truncation, reason = "the screen draws in f32")]
fn to_points(length: Length, scale: f32) -> f32 {
    length.to_inches() as f32 * POINTS_PER_INCH * scale
}

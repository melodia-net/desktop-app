//! Melodia's interface, shared by the desktop and web programs: tools,
//! palettes, dialogs, shortcuts and settings.
//!
//! This is the only crate that builds interface elements.

mod canvas;
mod text;

use canvas::Canvas;
use egui::{Key, KeyboardShortcut, Modifiers};
use fluent_bundle::FluentArgs;
use melodia_engrave::Page;
use melodia_model::Document;
use text::Text;

const ZOOM_IN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Equals);
const ZOOM_OUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Minus);
const FIT_PAGE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::OpenBracket);

/// The name of the product, as people see it.
pub const NAME: &str = "Melodia";

/// The whole Melodia window.
pub struct App {
    text: Text,
    pages: Vec<Page>,
    canvas: Canvas,
    about_open: bool,
}

impl App {
    /// Creates the app with an empty score, in the first of the `languages`
    /// that Melodia has.
    #[must_use]
    pub fn new(ctx: &egui::Context, languages: &[String]) -> Self {
        // These shortcuts zoom the score. By default egui scales the interface.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        Self {
            text: Text::new(languages),
            pages: melodia_engrave::layout(&Document::default()),
            canvas: Canvas::new(),
            about_open: false,
        }
    }

    /// Shows one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.shortcuts(ui.ctx());
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        self.canvas.show(ui, &self.text, &self.pages);
        if self.about_open {
            self.about(ui.ctx());
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let pressed = |shortcut| ctx.input_mut(|input| input.consume_shortcut(&shortcut));
        if pressed(ZOOM_IN) {
            self.canvas.zoom_in();
        }
        if pressed(ZOOM_OUT) {
            self.canvas.zoom_out();
        }
        if pressed(FIT_PAGE) {
            self.canvas.fit_page();
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            // A browser tab is closed by the browser.
            if cfg!(not(target_arch = "wasm32")) {
                ui.menu_button(self.text.get("menu-file"), |ui| {
                    if ui.button(self.text.get("file-exit")).clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            }
            ui.menu_button(self.text.get("menu-view"), |ui| {
                let item = |ui: &mut egui::Ui, key, shortcut| {
                    let shortcut = ui.ctx().format_shortcut(&shortcut);
                    ui.add(egui::Button::new(self.text.get(key)).shortcut_text(shortcut))
                        .clicked()
                };
                if item(ui, "view-zoom-in", ZOOM_IN) {
                    self.canvas.zoom_in();
                }
                if item(ui, "view-zoom-out", ZOOM_OUT) {
                    self.canvas.zoom_out();
                }
                if item(ui, "view-fit-page", FIT_PAGE) {
                    self.canvas.fit_page();
                }
            });
            ui.menu_button(self.text.get("menu-help"), |ui| {
                let mut values = FluentArgs::new();
                values.set("app", NAME);
                let about = self.text.get_with("help-about", &values);
                if ui.button(about).clicked() {
                    self.about_open = true;
                }
            });
        });
    }

    fn about(&mut self, ctx: &egui::Context) {
        let dialog = egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
            ui.heading(NAME);
            let mut values = FluentArgs::new();
            values.set("version", env!("CARGO_PKG_VERSION"));
            ui.label(self.text.get_with("about-version", &values));
            ui.label(self.text.get("about-licence"));
            ui.add_space(8.0);
            ui.button(self.text.get("about-close")).clicked()
        });
        if dialog.inner || dialog.should_close() {
            self.about_open = false;
        }
    }
}

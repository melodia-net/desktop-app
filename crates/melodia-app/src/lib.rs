//! Melodia's interface, shared by the desktop and web programs: tools,
//! palettes, dialogs, shortcuts and settings.
//!
//! This is the only crate that builds interface elements.

mod action;
mod canvas;
mod icon;
mod measure;
mod options;
mod page;
mod palette;
mod placeholder;
mod text;
mod theme;
mod tool;

use action::Action;
use canvas::Canvas;
use egui::Ui;
use fluent_bundle::FluentArgs;
use melodia_engrave::Page;
use melodia_model::Document;
use options::OptionsDialog;
use palette::Palettes;
use text::Text;
use tool::Selected;

/// The name of the product, as people see it.
pub const NAME: &str = "Melodia";

/// The whole Melodia window.
pub struct App {
    text: Text,
    pages: Vec<Page>,
    canvas: Canvas,
    about_open: bool,
    proof: Option<Proof>,
}

/// Interface that is not ready for music yet.
struct Proof {
    palettes: Palettes,
    selected: Selected,
    options: OptionsDialog,
}

impl App {
    /// Creates the app with an empty score, in the first of the `languages`
    /// that Melodia has.
    #[must_use]
    pub fn new(ctx: &egui::Context, languages: &[String]) -> Self {
        ctx.options_mut(|options| {
            // These shortcuts zoom the score. By default egui scales the interface.
            options.zoom_with_keyboard = false;
            // Finale does not close on Ctrl+Q, and AltGr+Q would press it too.
            if !cfg!(target_os = "macos") {
                options.quit_shortcuts.clear();
            }
        });
        theme::apply(ctx);
        Self {
            text: Text::new(languages),
            pages: melodia_engrave::layout(&Document::default()),
            canvas: Canvas::new(),
            about_open: false,
            proof: None,
        }
    }

    /// Creates the app with a made-up 100-page score, and with the palettes and
    /// the dialog that still wait for editing. It shows whether the interface
    /// toolkit is good enough, and changes no music.
    #[must_use]
    pub fn interface_proof(ctx: &egui::Context, languages: &[String]) -> Self {
        Self {
            pages: placeholder::orchestral_score(100),
            proof: Some(Proof {
                palettes: Palettes::new(),
                selected: Selected::default(),
                options: OptionsDialog::new(),
            }),
            ..Self::new(ctx, languages)
        }
    }

    /// Shows one frame.
    pub fn ui(&mut self, ui: &mut Ui) {
        // A dialog keeps the keyboard to itself.
        if ui.memory(|memory| memory.top_modal_layer().is_none()) {
            for action in action::pressed(ui.ctx()) {
                self.run(ui.ctx(), action);
            }
        }
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        if let Some(proof) = &mut self.proof {
            proof.palettes.show(ui, &self.text, &mut proof.selected);
        }
        self.canvas.show(ui, &self.text, &self.pages);
        if let Some(proof) = &mut self.proof {
            proof.options.show(ui.ctx(), &self.text);
        }
        if self.about_open {
            self.about(ui.ctx());
        }
    }

    fn run(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Action::ZoomIn => self.canvas.zoom_in(),
            Action::ZoomOut => self.canvas.zoom_out(),
            Action::ActualSize => self.canvas.zoom_to(1.0),
            Action::FitPage => self.canvas.fit_page(),
            Action::FitWidth => self.canvas.fit_width(),
            Action::NextScreen => self.canvas.scroll_screens(1.0),
            Action::PreviousScreen => self.canvas.scroll_screens(-1.0),
            Action::NextPage => self.canvas.go_to_page(self.canvas.current_page() + 1),
            Action::PreviousPage => {
                let page = self.canvas.current_page().saturating_sub(1);
                self.canvas.go_to_page(page);
            }
            Action::FirstPage => self.canvas.go_to_page(0),
            Action::LastPage => self.canvas.go_to_end(),
            Action::DocumentOptions => {
                if let Some(proof) = &mut self.proof {
                    proof.options.open();
                }
            }
            Action::About => self.about_open = true,
        }
    }

    fn menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        egui::MenuBar::new().ui(ui, |ui| {
            let mut menu = |ui: &mut Ui, name, groups: &[&[Action]]| {
                ui.menu_button(self.text.get(name), |ui| {
                    chosen = chosen.or(menu_items(ui, &self.text, groups));
                });
            };
            // A browser tab is closed by the browser.
            if cfg!(not(target_arch = "wasm32")) {
                menu(ui, "menu-file", &[&[Action::Exit]]);
            }
            if self.proof.is_some() {
                menu(ui, "menu-document", &[&[Action::DocumentOptions]]);
            }
            let view: &[&[Action]] = &[
                &[Action::ZoomIn, Action::ZoomOut, Action::ActualSize],
                &[Action::FitPage, Action::FitWidth],
                &[
                    Action::NextPage,
                    Action::PreviousPage,
                    Action::FirstPage,
                    Action::LastPage,
                ],
            ];
            menu(ui, "menu-view", view);
            if let Some(proof) = &mut self.proof {
                ui.menu_button(self.text.get("menu-window"), |ui| {
                    proof.palettes.menu(ui, &self.text);
                });
            }
            menu(ui, "menu-help", &[&[Action::About]]);
        });
        if let Some(action) = chosen {
            self.run(ui.ctx(), action);
        }
    }

    fn status(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some(proof) = &self.proof {
                let tool = tool::TOOLS
                    .iter()
                    .find(|item| proof.selected.has(item.choice));
                if let Some(item) = tool {
                    ui.label(self.text.get(item.name));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut values = FluentArgs::new();
                values.set("percent", f64::from((self.canvas.scale() * 100.0).round()));
                ui.label(self.text.get_with("status-zoom", &values));
                ui.separator();
                let mut values = FluentArgs::new();
                values.set("number", self.canvas.current_page() + 1);
                values.set("count", self.pages.len());
                ui.label(self.text.get_with("status-page", &values));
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

/// Shows menu items in groups, with their shortcuts, and returns the one chosen.
fn menu_items(ui: &mut Ui, text: &Text, groups: &[&[Action]]) -> Option<Action> {
    let mut chosen = None;
    // About is the one item with the name in it.
    let mut values = FluentArgs::new();
    values.set("app", NAME);
    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            ui.separator();
        }
        for action in *group {
            let mut item = egui::Button::new(text.get_with(action.name(), &values));
            if let Some(shortcut) = action.shortcut() {
                item = item.shortcut_text(ui.ctx().format_shortcut(&shortcut));
            }
            if ui.add(item).clicked() {
                chosen = Some(*action);
            }
        }
    }
    chosen
}

//! Melodia for web browsers. Empty on other targets.
#![cfg(target_arch = "wasm32")]

use eframe::egui;
use wasm_bindgen::prelude::*;

struct Web(melodia_app::App);

impl eframe::App for Web {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.ui(ui);
    }
}

/// Starts Melodia in a canvas.
///
/// # Errors
/// Fails if the browser offers no usable graphics.
#[wasm_bindgen]
pub async fn start(canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let languages: Vec<String> = web_sys::window()
        .and_then(|window| window.navigator().language())
        .into_iter()
        .collect();
    eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |creation| {
                Ok(Box::new(Web(melodia_app::App::new(
                    &creation.egui_ctx,
                    &languages,
                ))))
            }),
        )
        .await
}

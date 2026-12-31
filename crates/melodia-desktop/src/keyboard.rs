//! Keeps shortcuts right on every keyboard.
//!
//! Windows cannot tell Ctrl+Alt from `AltGr`. Where `AltGr` with a letter types
//! nothing, as with A on a French keyboard, the window library reports a key
//! without a name, and egui then goes by where the key would be on an American
//! keyboard. There, A is Q. So the key gets back the name printed on it before
//! egui sees it.
//!
//! egui does not say whether a digit comes from the numeric keypad either, where
//! Finale has the note lengths. Those keys get the names that
//! `melodia_app::KEYPAD` gives them. They still type their digits.

use eframe::{EframeWinitApplication, UserEvent};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, StartCause, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{Key, KeyCode, KeyLocation, NamedKey, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement as _,
    window::WindowId,
};

/// Passes everything on to eframe, with keys named.
pub(crate) struct NamedKeys<'a>(pub(crate) EframeWinitApplication<'a>);

impl ApplicationHandler<UserEvent> for NamedKeys<'_> {
    fn window_event(&mut self, on: &ActiveEventLoop, window: WindowId, mut event: WindowEvent) {
        if let WindowEvent::KeyboardInput { event: key, .. } = &mut event
            && matches!(key.logical_key, Key::Unidentified(_))
        {
            key.logical_key = key.key_without_modifiers();
        }
        if let WindowEvent::KeyboardInput { event: key, .. } = &mut event
            && key.location == KeyLocation::Numpad
            && let PhysicalKey::Code(place) = key.physical_key
            && let Key::Character(_) = &key.logical_key
            && let Some(name) = on_keypad(place)
        {
            key.logical_key = Key::Named(name);
        }
        self.0.window_event(on, window, event);
    }

    fn resumed(&mut self, on: &ActiveEventLoop) {
        self.0.resumed(on);
    }

    fn new_events(&mut self, on: &ActiveEventLoop, cause: StartCause) {
        self.0.new_events(on, cause);
    }

    fn user_event(&mut self, on: &ActiveEventLoop, event: UserEvent) {
        self.0.user_event(on, event);
    }

    fn device_event(&mut self, on: &ActiveEventLoop, device: DeviceId, event: DeviceEvent) {
        self.0.device_event(on, device, event);
    }

    fn about_to_wait(&mut self, on: &ActiveEventLoop) {
        self.0.about_to_wait(on);
    }

    fn suspended(&mut self, on: &ActiveEventLoop) {
        self.0.suspended(on);
    }

    fn exiting(&mut self, on: &ActiveEventLoop) {
        self.0.exiting(on);
    }

    fn memory_warning(&mut self, on: &ActiveEventLoop) {
        self.0.memory_warning(on);
    }
}

/// The name for a key of the numeric keypad, in the order of
/// `melodia_app::KEYPAD_CHARACTERS`. By its place, because the one for decimals
/// types a comma or a point.
fn on_keypad(place: KeyCode) -> Option<NamedKey> {
    Some(match place {
        KeyCode::Numpad0 => NamedKey::F21,
        KeyCode::Numpad1 => NamedKey::F22,
        KeyCode::Numpad2 => NamedKey::F23,
        KeyCode::Numpad3 => NamedKey::F24,
        KeyCode::Numpad4 => NamedKey::F25,
        KeyCode::Numpad5 => NamedKey::F26,
        KeyCode::Numpad6 => NamedKey::F27,
        KeyCode::Numpad7 => NamedKey::F28,
        KeyCode::Numpad8 => NamedKey::F29,
        KeyCode::Numpad9 => NamedKey::F30,
        KeyCode::NumpadAdd => NamedKey::F31,
        KeyCode::NumpadSubtract => NamedKey::F32,
        KeyCode::NumpadMultiply => NamedKey::F33,
        KeyCode::NumpadDivide => NamedKey::F34,
        KeyCode::NumpadDecimal | KeyCode::NumpadComma => NamedKey::F35,
        _ => return None,
    })
}

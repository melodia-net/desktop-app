//! Keeps shortcuts right on every keyboard.
//!
//! Windows cannot tell Ctrl+Alt from `AltGr`. Where `AltGr` with a letter types
//! nothing, as with A on a French keyboard, the window library reports a key
//! without a name, and egui then goes by where the key would be on an American
//! keyboard. There, A is Q. So the key gets back the name printed on it before
//! egui sees it.

use eframe::{EframeWinitApplication, UserEvent};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, StartCause, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::Key,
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

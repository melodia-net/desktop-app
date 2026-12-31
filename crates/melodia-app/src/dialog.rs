//! What all dialogs have in common.

use egui::{ComboBox, Context, Frame, Id, Key, Layout, Modal, Role, Ui, Vec2};

use crate::text::Text;

pub(crate) const MARGIN: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    Ok,
    Save,
    /// Goes on without saving.
    Discard,
    Cancel,
    Apply,
    Open,
    Delete,
    Back,
    Next,
    Create,
}

/// Shows a dialog with OK and Cancel, and returns the one pressed. Its title
/// is the text for the name with `-title` added.
pub(crate) fn show(
    ctx: &Context,
    text: &Text,
    name: &'static str,
    width: f32,
    content: impl FnOnce(&mut Ui),
) -> Option<Button> {
    modal(ctx, text, name, |ui| {
        ui.set_width(width);
        content(ui);
        ui.separator();
        row(ui, |ui| buttons(ui, text, &[Button::Cancel, Button::Ok]))
    })
}

/// Shows a dialog that only informs, with a Close button.
pub(crate) fn inform(
    ctx: &Context,
    text: &Text,
    name: &'static str,
    width: f32,
    content: impl FnOnce(&mut Ui),
) -> bool {
    modal(ctx, text, name, |ui| {
        ui.set_width(width);
        content(ui);
        ui.separator();
        row(ui, |ui| {
            button(ui, text, "dialog-close").then_some(Button::Cancel)
        })
    })
    .is_some()
}

/// The frame, title and keys of a dialog. Enter means OK, Escape Cancel.
pub(crate) fn modal(
    ctx: &Context,
    text: &Text,
    name: &'static str,
    content: impl FnOnce(&mut Ui) -> Option<Button>,
) -> Option<Button> {
    // Enter means OK, unless it presses the button that has the focus.
    let enter = ctx.input(|input| input.key_pressed(Key::Enter))
        && (ctx.text_edit_focused() || ctx.memory(|memory| memory.focused().is_none()))
        && !egui::Popup::is_any_open(ctx);

    let id = Id::unique(name);
    let mut values = fluent_bundle::FluentArgs::new();
    values.set("app", crate::NAME);
    let title = text.get_with(&format!("{name}-title"), &values);
    let area = Modal::default_area(id)
        .role(Role::Dialog)
        .accessible_name(title.clone());
    let frame = Frame::window(&ctx.global_style()).inner_margin(MARGIN);
    let dialog = Modal::new(id).area(area).frame(frame).show(ctx, |ui| {
        ui.heading(title);
        ui.separator();
        content(ui)
    });
    if dialog.inner.is_some() {
        return dialog.inner;
    }
    if enter {
        return Some(Button::Ok);
    }
    // A click beside the dialog must not throw work away.
    let cancel = dialog.should_close() && !dialog.backdrop_response.clicked();
    cancel.then_some(Button::Cancel)
}

/// A row at the right of a dialog, only as high as a button.
pub(crate) fn row<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let layout = Layout::right_to_left(egui::Align::Center);
    ui.horizontal(|ui| ui.with_layout(layout, content).inner)
        .inner
}

/// Shows buttons in the order they are given.
pub(crate) fn buttons(ui: &mut Ui, text: &Text, all: &[Button]) -> Option<Button> {
    let mut pressed = None;
    for which in all {
        let name = match which {
            Button::Ok => "dialog-ok",
            Button::Save => "dialog-save",
            Button::Discard => "dialog-discard",
            Button::Cancel => "dialog-cancel",
            Button::Apply => "dialog-apply",
            Button::Open => "dialog-open",
            Button::Delete => "dialog-delete",
            Button::Back => "dialog-back",
            Button::Next => "dialog-next",
            Button::Create => "dialog-create",
        };
        if button(ui, text, name) {
            pressed = Some(*which);
        }
    }
    pressed
}

fn button(ui: &mut Ui, text: &Text, name: &str) -> bool {
    let widget = egui::Button::new(text.get(name)).min_size(Vec2::new(80.0, 0.0));
    ui.add(widget).clicked()
}

/// A list that opens, with a name for each of some values.
pub(crate) fn choose<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    label: egui::Id,
    value: &mut T,
    all: impl IntoIterator<Item = T>,
    name: impl Fn(T) -> String,
) {
    ComboBox::from_id_salt(id)
        // Every key is in sight.
        .height(420.0)
        .width(220.0)
        .selected_text(name(*value))
        .show_ui(ui, |ui| {
            for other in all {
                ui.selectable_value(value, other, name(other));
            }
        })
        .response
        .labelled_by(label);
}

//! Melodia's look: its font, colours and spacing.

use std::sync::Arc;

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke,
    TextStyle, Theme, Vec2, Visuals,
};
use melodia_text::Font;

/// Smallest height of anything that can be clicked.
const CONTROL_HEIGHT: f32 = 26.0;

/// The line that follows the music. It lets the notes under it show.
pub(crate) const CURSOR: Color32 = Color32::from_rgba_premultiplied(15, 66, 128, 128);

/// The font of the words in a score.
pub(crate) fn words(bold: bool, italic: bool) -> FontFamily {
    let name = match (bold, italic) {
        (false, false) => "words",
        (true, false) => "words bold",
        (false, true) => "words italic",
        (true, true) => "words bold italic",
    };
    FontFamily::Name(name.into())
}

/// The font of the symbols in a score.
pub(crate) fn symbols() -> FontFamily {
    FontFamily::Name("symbols".into())
}

pub(crate) fn apply(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let inter = FontData::from_static(include_bytes!("../fonts/Inter.ttf"));
    fonts.font_data.insert("Inter".to_owned(), Arc::new(inter));
    // The interface's own font has no flats and sharps.
    let serif = Font::get(melodia_text::FontId::Serif);
    let serif = FontData::from_static(serif.data()).tweak(egui::FontTweak {
        // Its signs are small beside Inter's letters.
        scale: 1.4,
        ..Default::default()
    });
    fonts.font_data.insert("Serif".to_owned(), Arc::new(serif));
    let fallbacks = fonts.families.entry(FontFamily::Proportional).or_default();
    fallbacks.splice(0..0, ["Inter".to_owned(), "Serif".to_owned()]);
    // Words that are typed into the score look as they do on the page.
    let others = fonts.families[&FontFamily::Proportional].clone();
    let mut add = |family: FontFamily, id| {
        let name = family.to_string();
        let data = FontData::from_static(Font::get(id).data());
        fonts.font_data.insert(name.clone(), Arc::new(data));
        let mut all = vec![name];
        all.extend(others.clone());
        fonts.families.insert(family, all);
    };
    for bold in [false, true] {
        for italic in [false, true] {
            let id = melodia_text::FontId::serif(bold, italic);
            add(words(bold, italic), id);
        }
    }
    add(symbols(), melodia_text::FontId::Bravura);
    ctx.set_fonts(fonts);

    ctx.set_visuals_of(Theme::Light, light());
    ctx.set_visuals_of(Theme::Dark, dark());
    ctx.all_styles_mut(|style| {
        for (text_style, size) in [
            (TextStyle::Small, 11.0),
            (TextStyle::Body, 13.0),
            (TextStyle::Button, 13.0),
            (TextStyle::Heading, 18.0),
        ] {
            style
                .text_styles
                .insert(text_style, FontId::proportional(size));
        }
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 4.0);
        style.spacing.interact_size.y = CONTROL_HEIGHT;
        style.spacing.menu_width = 260.0;
        // Labels are not text to copy, and selecting them gets in the way.
        style.interaction.selectable_labels = false;
    });
}

/// The grey around the paper.
pub(crate) fn desk(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(28, 29, 33)
    } else {
        Color32::from_rgb(209, 212, 219)
    }
}

/// The ring around the control that the keyboard is on.
pub(crate) fn focus_ring(visuals: &Visuals) -> Stroke {
    Stroke::new(2.0, visuals.selection.stroke.color)
}

fn light() -> Visuals {
    let mut visuals = Visuals::light();
    let text = Color32::from_rgb(32, 34, 40);
    visuals.panel_fill = Color32::from_rgb(246, 247, 249);
    visuals.window_fill = Color32::from_rgb(252, 252, 253);
    visuals.window_stroke = Stroke::new(1.0, Color32::from_rgb(196, 200, 208));
    visuals.selection.bg_fill = Color32::from_rgb(204, 222, 255);
    visuals.selection.stroke = Stroke::new(1.0, Color32::from_rgb(24, 79, 184));
    visuals.widgets.noninteractive.bg_stroke.color = Color32::from_rgb(218, 221, 227);
    visuals.widgets.noninteractive.fg_stroke.color = text;
    visuals.widgets.inactive.fg_stroke.color = text;
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(230, 232, 237);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(218, 221, 228);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(140, 146, 158));
    finish(visuals)
}

fn dark() -> Visuals {
    let mut visuals = Visuals::dark();
    let text = Color32::from_rgb(226, 228, 233);
    visuals.panel_fill = Color32::from_rgb(40, 42, 48);
    visuals.window_fill = Color32::from_rgb(46, 48, 55);
    visuals.window_stroke = Stroke::new(1.0, Color32::from_rgb(76, 79, 89));
    visuals.extreme_bg_color = Color32::from_rgb(28, 29, 34);
    visuals.selection.bg_fill = Color32::from_rgb(44, 78, 140);
    visuals.selection.stroke = Stroke::new(1.0, Color32::from_rgb(168, 200, 255));
    visuals.widgets.noninteractive.bg_stroke.color = Color32::from_rgb(66, 69, 78);
    visuals.widgets.noninteractive.fg_stroke.color = text;
    visuals.widgets.inactive.fg_stroke.color = text;
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(62, 65, 74);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(70, 73, 83);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(128, 133, 146));
    finish(visuals)
}

fn finish(mut visuals: Visuals) -> Visuals {
    let corners = CornerRadius::same(5);
    let widgets = &mut visuals.widgets;
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = corners;
    }
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals
}

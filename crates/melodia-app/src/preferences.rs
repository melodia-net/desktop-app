//! What someone set up to their liking. It is kept between runs.

use std::collections::BTreeMap;

use egui::ThemePreference;
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    dialog::{self, Button},
    metatool::Metatools,
    palette::Place,
    player::Metronome,
    recipe::Exported,
    sheet::Arrangement,
    shortcuts::Shortcuts,
    text::{LANGUAGES, Text},
};

const RECENT_FILES: usize = 10;
/// A thick book has about as many pieces.
const SCORES_WITH_EXPORTS: usize = 300;
const SCALES: std::ops::RangeInclusive<u32> = 75..=200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    /// A language code, or none to follow the system.
    pub(crate) language: Option<String>,
    pub(crate) theme: Theme,
    /// The size of the interface in percent. The score has its own zoom.
    pub(crate) interface_scale: u32,
    pub(crate) scroll_view: bool,
    pub(crate) arrangement: Arrangement,
    /// The zooms on Ctrl+1, 2 and 3, in percent.
    pub(crate) zooms: [u32; 3],
    pub(crate) palettes: BTreeMap<String, PaletteState>,
    pub(crate) metronome: Metronome,
    /// What the letters and digits write in the tools.
    pub(crate) metatools: Metatools,
    /// Which keys do what.
    pub(crate) shortcuts: Shortcuts,
    /// Paths, the last one opened first.
    pub(crate) recent: Vec<String>,
    /// The files that were made from scores, with the path of each score. The
    /// last one used first.
    #[serde(deserialize_with = "known_exports")]
    pub(crate) exports: Vec<(String, Vec<Exported>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct PaletteState {
    pub(crate) place: Place,
    pub(crate) open: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    const ALL: [(Self, &'static str); 3] = [
        (Self::System, "theme-system"),
        (Self::Light, "theme-light"),
        (Self::Dark, "theme-dark"),
    ];
}

/// Leaves out files that another version made in a way that this one does not
/// know, so that they cost nobody their other settings.
fn known_exports<'de, D: Deserializer<'de>>(
    saved: D,
) -> Result<Vec<(String, Vec<Exported>)>, D::Error> {
    let scores = Vec::<(String, Vec<serde_json::Value>)>::deserialize(saved)?;
    let scores = scores.into_iter().map(|(score, files)| {
        let files = files.into_iter();
        let known = files.filter_map(|file| serde_json::from_value(file).ok());
        (score, known.collect())
    });
    Ok(scores.collect())
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: None,
            theme: Theme::System,
            interface_scale: 100,
            scroll_view: false,
            arrangement: Arrangement::Single,
            // Finale's.
            zooms: [100, 200, 75],
            palettes: BTreeMap::new(),
            metronome: Metronome::default(),
            metatools: Metatools::default(),
            shortcuts: Shortcuts::default(),
            recent: Vec::new(),
            exports: Vec::new(),
        }
    }
}

impl Preferences {
    /// Reads saved preferences. Damaged ones give the defaults, because a
    /// broken settings file must not keep anyone from their music.
    pub(crate) fn read(saved: Option<&str>) -> Self {
        let mut preferences: Self = saved
            .and_then(|saved| serde_json::from_str(saved).ok())
            .unwrap_or_default();
        let scale = &mut preferences.interface_scale;
        *scale = (*scale).clamp(*SCALES.start(), *SCALES.end());
        preferences.recent.truncate(RECENT_FILES);
        preferences
    }

    pub(crate) fn write(&self) -> String {
        serde_json::to_string(self).expect("preferences are plain data")
    }

    pub(crate) fn apply(&self, ctx: &egui::Context) {
        ctx.set_theme(match self.theme {
            Theme::System => ThemePreference::System,
            Theme::Light => ThemePreference::Light,
            Theme::Dark => ThemePreference::Dark,
        });
        ctx.set_zoom_factor(crate::from_percent(self.interface_scale));
    }

    /// The files that were made from the score at a path.
    pub(crate) fn exports_of(&self, score: &str) -> Vec<Exported> {
        let mut scores = self.exports.iter();
        let found = scores.find(|(path, _)| path == score);
        found.map(|(_, files)| files.clone()).unwrap_or_default()
    }

    pub(crate) fn set_exports(&mut self, score: &str, files: &[Exported]) {
        self.exports.retain(|(path, _)| path != score);
        if !files.is_empty() {
            let entry = (score.to_owned(), files.to_vec());
            self.exports.insert(0, entry);
            self.exports.truncate(SCORES_WITH_EXPORTS);
        }
    }

    pub(crate) fn add_recent(&mut self, path: &str) {
        self.recent.retain(|other| other != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(RECENT_FILES);
    }
}

/// The dialog to change them, open while it has a draft.
#[derive(Default)]
pub(crate) struct PreferencesDialog(Option<Preferences>);

impl PreferencesDialog {
    pub(crate) fn open(&mut self, now: &Preferences) {
        self.0 = Some(now.clone());
    }

    /// Returns the new preferences when someone keeps them.
    pub(crate) fn show(&mut self, ctx: &egui::Context, text: &Text) -> Option<Preferences> {
        let draft = self.0.as_mut()?;
        let pressed = dialog::show(ctx, text, "preferences", 380.0, |ui| {
            egui::Grid::new("preferences")
                .num_columns(2)
                .show(ui, |ui| {
                    let system = text.get("language-system");
                    let language = |code: Option<&str>| {
                        LANGUAGES
                            .iter()
                            .find(|language| Some(language.code) == code)
                            .map_or(system.clone(), |language| language.name.to_owned())
                    };
                    let label = ui.label(text.get("preferences-language"));
                    egui::ComboBox::from_id_salt("language")
                        .width(180.0)
                        .selected_text(language(draft.language.as_deref()))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut draft.language, None, &system);
                            for language in LANGUAGES {
                                let code = Some(language.code.to_owned());
                                ui.selectable_value(&mut draft.language, code, language.name);
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    ui.end_row();

                    let name = |theme: Theme| {
                        let found = Theme::ALL.iter().find(|(other, _)| *other == theme);
                        found.map_or(String::new(), |(_, name)| text.get(name))
                    };
                    let label = ui.label(text.get("preferences-theme"));
                    egui::ComboBox::from_id_salt("theme")
                        .width(180.0)
                        .selected_text(name(draft.theme))
                        .show_ui(ui, |ui| {
                            for (theme, _) in Theme::ALL {
                                ui.selectable_value(&mut draft.theme, theme, name(theme));
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    ui.end_row();

                    let label = ui.label(text.get("preferences-scale"));
                    ui.add(percent(&mut draft.interface_scale, SCALES))
                        .labelled_by(label.id);
                    ui.end_row();

                    for (index, zoom) in draft.zooms.iter_mut().enumerate() {
                        let mut values = fluent_bundle::FluentArgs::new();
                        values.set("key", index + 1);
                        let label = ui.label(text.get_with("preferences-zoom", &values));
                        ui.add(percent(zoom, 10..=1600)).labelled_by(label.id);
                        ui.end_row();
                    }
                });
        })?;
        let draft = self.0.take();
        draft.filter(|_| pressed == Button::Ok)
    }
}

pub(crate) fn percent(
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
) -> egui::DragValue<'_> {
    egui::DragValue::new(value).range(range).suffix(" %")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_survive_saving() {
        let mut preferences = Preferences {
            language: Some("fr".to_owned()),
            scroll_view: true,
            ..Default::default()
        };
        preferences.palettes.insert(
            "palette-main".to_owned(),
            PaletteState {
                place: Place::Floating(egui::Pos2::new(20.0, 30.0)),
                open: false,
            },
        );
        assert_eq!(Preferences::read(Some(&preferences.write())), preferences);
    }

    #[test]
    fn damaged_or_older_preferences_still_open() {
        let defaults = Preferences::default();
        assert_eq!(Preferences::read(Some("{ not json")), defaults);
        assert_eq!(Preferences::read(None), defaults);
        let older = Preferences::read(Some(r#"{"scroll_view":true,"gone":1}"#));
        assert!(older.scroll_view);
        // A file that a later version made in a new way, and one that is known.
        let newer = r#"{"scroll_view":true,"exports":[["a.melodia",[
            {"path":"a.new","recipe":{"format":"New","part":"Whole","layout":1}},
            {"path":"a.pdf","recipe":{"format":"Pdf","part":"Whole","layout":1}}]]]}"#;
        let newer = Preferences::read(Some(newer));
        assert!(newer.scroll_view);
        let known = newer.exports_of("a.melodia");
        assert_eq!(known.len(), 1);
        assert_eq!(known[0].path, "a.pdf");
        // A size that hides the dialog to change it back.
        let huge = Preferences::read(Some(r#"{"interface_scale":90000}"#));
        assert_eq!(huge.interface_scale, 200);
    }

    #[test]
    fn recent_files_are_listed_once() {
        let mut preferences = Preferences::default();
        for number in 0..12 {
            preferences.add_recent(&format!("{number}"));
        }
        preferences.add_recent("5");
        assert_eq!(preferences.recent.len(), RECENT_FILES);
        assert_eq!(preferences.recent[0], "5");
        assert_eq!(preferences.recent.iter().filter(|p| *p == "5").count(), 1);
    }
}

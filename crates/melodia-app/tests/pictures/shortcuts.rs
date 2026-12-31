use egui_kittest::kittest::Queryable;

use crate::{Picture, QUARTET, take};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn shortcuts() {
    for (name, language, title, tool) in [
        ("shortcuts", "en", "Keyboard Shortcuts…", "Simple Entry"),
        (
            "shortcuts-french",
            "fr",
            "Raccourcis clavier…",
            "Saisie simple",
        ),
    ] {
        let picture = Picture {
            name,
            language,
            ..QUARTET
        };
        take(&picture, |window| {
            window.get_by_label(tool).click();
            window.run();
            let menu = if language == "fr" { "Édition" } else { "Edit" };
            window.get_by_label(menu).click();
            window.run();
            window.get_by_label(title).click();
        });
    }
}

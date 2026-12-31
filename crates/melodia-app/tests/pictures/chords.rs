use crate::{Picture, QUARTET, take, type_at};

#[test]
#[ignore = "saves pictures instead of checking anything"]
fn chords() {
    let picture = Picture {
        name: "chords",
        ..QUARTET
    };
    take(&picture, |window| {
        type_at(
            window,
            "Chord",
            egui::pos2(430.0, 380.0),
            "Bbmaj7 Gm7 C7/E F:0",
        );
    });
}

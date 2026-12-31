//! Asks what a new score needs, as Finale's Setup Wizard does: the ensemble, the
//! instruments, the titles, and the key and time.

use egui::{ComboBox, Context, DragValue, Grid, ScrollArea, TextEdit, Ui, Vec2};
use melodia_model::{
    Document, Duration, Fraction, KeySignature, Length, Mode, NewScore, NewTempo, NoteValue,
    PageFormat, PieceInfo, TimeSignature, TimeSymbol,
};

use crate::{
    App,
    dialog::{self, Button},
    file::LaidOut,
    instruments::{self, ENSEMBLES, Ensemble, FAMILIES, INSTRUMENTS, Known},
    text::Text,
};

/// Between the lines of a list, so that more of them fit.
const LINE_GAP: f32 = 0.0;
const SIZE: Vec2 = Vec2::new(640.0, 380.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Ensemble,
    Instruments,
    Titles,
    Music,
}

const STEPS: [(Step, &str); 4] = [
    (Step::Ensemble, "new-step-ensemble"),
    (Step::Instruments, "new-step-instruments"),
    (Step::Titles, "new-step-titles"),
    (Step::Music, "new-step-music"),
];

/// Paper sizes: names in the translation files, and sides in millimetres.
const PAPERS: [(&str, Length, Length); 4] = [
    ("new-a4", Length::from_mm(210), Length::from_mm(297)),
    ("new-a3", Length::from_mm(297), Length::from_mm(420)),
    // 288 EVPU are an inch.
    (
        "new-letter",
        Length::from_evpu(2448),
        Length::from_evpu(3168),
    ),
    (
        "new-tabloid",
        Length::from_evpu(3168),
        Length::from_evpu(4896),
    ),
];
const LETTER: usize = 2;

/// Counts, units and symbols of usual time signatures.
const TIMES: [(u16, NoteValue, TimeSymbol); 14] = [
    (4, NoteValue::Quarter, TimeSymbol::Numbers),
    (3, NoteValue::Quarter, TimeSymbol::Numbers),
    (2, NoteValue::Quarter, TimeSymbol::Numbers),
    (6, NoteValue::Eighth, TimeSymbol::Numbers),
    (4, NoteValue::Quarter, TimeSymbol::Common),
    (2, NoteValue::Half, TimeSymbol::Cut),
    (2, NoteValue::Half, TimeSymbol::Numbers),
    (3, NoteValue::Half, TimeSymbol::Numbers),
    (3, NoteValue::Eighth, TimeSymbol::Numbers),
    (9, NoteValue::Eighth, TimeSymbol::Numbers),
    (12, NoteValue::Eighth, TimeSymbol::Numbers),
    (5, NoteValue::Quarter, TimeSymbol::Numbers),
    (5, NoteValue::Eighth, TimeSymbol::Numbers),
    (7, NoteValue::Eighth, TimeSymbol::Numbers),
];

/// Lengths of pickups, with their names.
const PICKUPS: [(Duration, &str); 5] = [
    (Duration::dotted(NoteValue::N16th, 0), "note-sixteenth"),
    (Duration::dotted(NoteValue::Eighth, 0), "note-eighth"),
    (Duration::dotted(NoteValue::Quarter, 0), "note-quarter"),
    (
        Duration::dotted(NoteValue::Quarter, 1),
        "new-dotted-quarter",
    ),
    (Duration::dotted(NoteValue::Half, 0), "note-half"),
];

/// The answers so far.
#[derive(Clone, Debug)]
pub(crate) struct Wizard {
    pub(crate) is_open: bool,
    step: Step,
    ensemble: Option<&'static str>,
    chosen: Vec<&'static Known>,
    /// The selected line in the list of all instruments.
    known: &'static Known,
    /// The selected line in the score's own list.
    selected: usize,
    paper: usize,
    landscape: bool,
    info: PieceInfo,
    fifths: i8,
    mode: Mode,
    time: usize,
    has_pickup: bool,
    pickup: usize,
    measures: usize,
    tempo: String,
    has_metronome: bool,
    beats: u32,
}

impl Wizard {
    /// `languages` are the system's. They tell where people print on Letter.
    pub(crate) fn new(languages: &[String]) -> Self {
        let region = languages.first().map_or("", String::as_str);
        let uses_letter = ["-US", "-CA", "-MX"]
            .iter()
            .any(|end| region.ends_with(end));
        let mut wizard = Self {
            is_open: false,
            step: Step::Ensemble,
            ensemble: None,
            chosen: Vec::new(),
            known: &INSTRUMENTS[0],
            selected: 0,
            paper: if uses_letter { LETTER } else { 0 },
            landscape: false,
            info: PieceInfo::default(),
            fifths: 0,
            mode: Mode::Major,
            time: 0,
            has_pickup: false,
            pickup: 2,
            measures: 32,
            tempo: String::new(),
            has_metronome: false,
            beats: 120,
        };
        wizard.choose(ENSEMBLES[0].1[0]);
        wizard
    }

    /// Starts another score. The ensemble, the paper and whoever writes stay,
    /// because they are often the same.
    pub(crate) fn open(&mut self) {
        self.is_open = true;
        self.step = Step::Ensemble;
        self.info = PieceInfo {
            composer: std::mem::take(&mut self.info.composer),
            arranger: std::mem::take(&mut self.info.arranger),
            copyright: std::mem::take(&mut self.info.copyright),
            ..PieceInfo::default()
        };
        self.tempo.clear();
        self.has_pickup = false;
    }

    fn choose(&mut self, (name, keys): Ensemble) {
        self.ensemble = Some(name);
        self.chosen = keys
            .iter()
            .filter_map(|key| instruments::find(key))
            .collect();
        self.selected = 0;
    }

    fn time(&self) -> TimeSignature {
        let (count, unit, symbol) = TIMES[self.time].clone();
        TimeSignature {
            symbol,
            ..TimeSignature::new(count, unit)
        }
    }

    /// Pickups that are shorter than a measure.
    fn pickups(&self) -> impl Iterator<Item = (usize, &'static str)> {
        let measure = self.time().length();
        let all = PICKUPS.into_iter().enumerate();
        all.filter_map(move |(index, (length, name))| {
            (length.length() < measure).then_some((index, name))
        })
    }

    fn pickup(&self) -> Option<Fraction> {
        let is_there = self.has_pickup && self.pickups().any(|(index, _)| index == self.pickup);
        is_there.then(|| PICKUPS[self.pickup].0.length())
    }

    fn page(&self) -> PageFormat {
        let (_, short, long) = PAPERS[self.paper];
        let (width, height) = if self.landscape {
            (long, short)
        } else {
            (short, long)
        };
        let staves: usize = self.chosen.iter().map(|known| known.staves()).sum();
        let usual = PageFormat::default();
        PageFormat {
            width,
            height,
            size: size(staves, height, usual),
            ..usual
        }
    }

    fn document(&self, text: &Text) -> Document {
        let numbers = instruments::numbers(&self.chosen);
        let chosen = self.chosen.iter().zip(numbers);
        let mut info = self.info.clone();
        for field in [
            &mut info.title,
            &mut info.subtitle,
            &mut info.composer,
            &mut info.arranger,
            &mut info.lyricist,
            &mut info.copyright,
        ] {
            *field = field.trim().to_owned();
        }
        NewScore {
            info,
            instruments: chosen
                .map(|(known, number)| known.for_score(text, number))
                .collect(),
            key: KeySignature {
                fifths: self.fifths,
                mode: self.mode,
            },
            time: self.time(),
            pickup: self.pickup(),
            tempo: NewTempo {
                words: self.tempo.clone(),
                beats_per_minute: self.has_metronome.then_some(self.beats),
            },
            measures: self.measures,
            page: self.page(),
        }
        .document()
    }

    /// Returns the score when someone wants it.
    pub(crate) fn show(&mut self, ctx: &Context, text: &Text) -> Option<Document> {
        if !self.is_open {
            return None;
        }
        let place = |step| {
            STEPS
                .iter()
                .position(|(other, _)| *other == step)
                .unwrap_or(0)
        };
        let is_last = self.step == Step::Music;
        let can_create = !self.chosen.is_empty();
        let pressed = dialog::modal(ctx, text, "new", |ui| {
            ui.set_width(SIZE.x);
            ui.horizontal(|ui| {
                for (step, name) in STEPS {
                    ui.selectable_value(&mut self.step, step, text.get(name));
                }
            });
            ui.separator();
            ui.allocate_ui(SIZE, |ui| {
                ui.set_min_size(SIZE);
                match self.step {
                    Step::Ensemble => self.ensemble(ui, text),
                    Step::Instruments => self.instruments(ui, text),
                    Step::Titles => self.titles(ui, text),
                    Step::Music => self.music(ui, text),
                }
            });
            ui.separator();
            dialog::row(ui, |ui| {
                let cancel = dialog::buttons(ui, text, &[Button::Cancel]);
                let create = ui
                    .add_enabled_ui(can_create, |ui| {
                        dialog::buttons(ui, text, &[Button::Create])
                    })
                    .inner;
                let next = ui
                    .add_enabled_ui(!is_last, |ui| dialog::buttons(ui, text, &[Button::Next]))
                    .inner;
                let can_go_back = self.step != Step::Ensemble;
                let back = ui
                    .add_enabled_ui(can_go_back, |ui| dialog::buttons(ui, text, &[Button::Back]))
                    .inner;
                cancel.or(create).or(next).or(back)
            })
        })?;
        let now = place(self.step);
        match pressed {
            Button::Cancel => self.is_open = false,
            Button::Back => self.step = STEPS[now.saturating_sub(1)].0,
            // Enter goes through all pages, and then makes the score.
            Button::Next | Button::Ok if !is_last => self.step = STEPS[now + 1].0,
            Button::Create | Button::Ok if can_create => {
                self.is_open = false;
                return Some(self.document(text));
            }
            _ => {}
        }
        None
    }

    fn ensemble(&mut self, ui: &mut Ui, text: &Text) {
        ui.columns(2, |columns| {
            let list = ScrollArea::vertical().id_salt("ensembles");
            list.auto_shrink(false).show(&mut columns[0], |ui| {
                ui.spacing_mut().item_spacing.y = LINE_GAP;
                for (heading, ensembles) in ENSEMBLES {
                    ui.strong(text.get(heading));
                    for ensemble in *ensembles {
                        let name = text.get(&format!("ensemble-{}", ensemble.0));
                        let is_on = self.ensemble == Some(ensemble.0);
                        if ui.selectable_label(is_on, name).clicked() {
                            self.choose(*ensemble);
                        }
                    }
                    ui.add_space(8.0);
                }
            });
            let ui = &mut columns[1];
            let label = ui.label(text.get("new-paper"));
            ComboBox::from_id_salt("paper")
                .width(220.0)
                .selected_text(text.get(PAPERS[self.paper].0))
                .show_ui(ui, |ui| {
                    for (index, (name, ..)) in PAPERS.iter().enumerate() {
                        ui.selectable_value(&mut self.paper, index, text.get(name));
                    }
                })
                .response
                .labelled_by(label.id);
            ui.checkbox(&mut self.landscape, text.get("new-landscape"));
            ui.add_space(8.0);
            ui.strong(text.get("new-with"));
            let list = ScrollArea::vertical().id_salt("with");
            list.auto_shrink(false).show(ui, |ui| {
                for name in self.names(text) {
                    ui.label(name);
                }
            });
        });
    }

    /// The names of the chosen instruments, with their numbers.
    fn names(&self, text: &Text) -> Vec<String> {
        let numbers = instruments::numbers(&self.chosen);
        let chosen = self.chosen.iter().zip(numbers);
        chosen
            .map(|(known, number)| known.for_score(text, number).name)
            .collect()
    }

    fn instruments(&mut self, ui: &mut Ui, text: &Text) {
        let mut adds = false;
        let rows = SIZE.y - 60.0;
        ui.columns(2, |columns| {
            let ui = &mut columns[0];
            ui.strong(text.get("new-library"));
            let list = ScrollArea::vertical().id_salt("library").max_height(rows);
            list.auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = LINE_GAP;
                for (family, heading) in FAMILIES {
                    ui.add_space(6.0);
                    ui.weak(text.get(heading));
                    for known in INSTRUMENTS.iter().filter(|known| known.family == family) {
                        let is_on = self.known == known;
                        let line = ui.selectable_label(is_on, known.name(text));
                        if line.clicked() {
                            self.known = known;
                        }
                        adds |= line.double_clicked();
                    }
                }
            });
            ui.horizontal(|ui| adds |= ui.button(text.get("new-add")).clicked());

            let ui = &mut columns[1];
            ui.strong(text.get("new-chosen"));
            let list = ScrollArea::vertical().id_salt("chosen").max_height(rows);
            list.auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = LINE_GAP;
                for (index, name) in self.names(text).into_iter().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.selectable_value(&mut self.selected, index, name);
                    });
                }
                if self.chosen.is_empty() {
                    ui.label(text.get("new-none"));
                }
            });
            ui.horizontal(|ui| {
                let (now, count) = (self.selected, self.chosen.len());
                let button = |ui: &mut Ui, can: bool, name| {
                    let button = egui::Button::new(text.get(name));
                    ui.add_enabled(can, button).clicked()
                };
                if button(ui, now > 0 && now < count, "new-up") {
                    self.chosen.swap(now, now - 1);
                    self.selected = now - 1;
                }
                if button(ui, now + 1 < count, "new-down") {
                    self.chosen.swap(now, now + 1);
                    self.selected = now + 1;
                }
                if button(ui, now < count, "new-remove") {
                    self.chosen.remove(now);
                    self.selected = now.min(self.chosen.len().saturating_sub(1));
                    self.ensemble = None;
                }
            });
        });
        if adds {
            self.add();
        }
    }

    /// Adds the selected instrument where an orchestral score has it: after the
    /// last one that comes before it.
    fn add(&mut self) {
        let place = |known: &Known| INSTRUMENTS.iter().position(|other| other == known);
        let before = |other: &&Known| place(other) <= place(self.known);
        let at = self.chosen.iter().rposition(before).map_or(0, |at| at + 1);
        self.chosen.insert(at, self.known);
        self.selected = at;
        self.ensemble = None;
    }

    fn titles(&mut self, ui: &mut Ui, text: &Text) {
        let info = &mut self.info;
        let fields = [
            ("new-info-title", &mut info.title),
            ("new-info-subtitle", &mut info.subtitle),
            ("new-info-composer", &mut info.composer),
            ("new-info-arranger", &mut info.arranger),
            ("new-info-lyricist", &mut info.lyricist),
            ("new-info-copyright", &mut info.copyright),
        ];
        let grid = Grid::new("titles").num_columns(2).spacing([12.0, 10.0]);
        grid.show(ui, |ui| {
            for (name, field) in fields {
                let label = ui.label(text.get(name));
                let field = TextEdit::singleline(field).desired_width(440.0);
                ui.add(field).labelled_by(label.id);
                ui.end_row();
            }
        });
    }

    fn music(&mut self, ui: &mut Ui, text: &Text) {
        let grid = Grid::new("music").num_columns(2).spacing([12.0, 10.0]);
        grid.show(ui, |ui| {
            ui.label(text.get("new-mode"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.mode, Mode::Major, text.get("new-major"));
                ui.radio_value(&mut self.mode, Mode::Minor, text.get("new-minor"));
            });
            ui.end_row();

            let label = ui.label(text.get("new-key"));
            let mode = self.mode;
            choose(ui, "key", label.id, &mut self.fifths, -7..=7, |fifths| {
                key_name(text, fifths, mode)
            });
            ui.end_row();

            let label = ui.label(text.get("new-time"));
            choose(
                ui,
                "time",
                label.id,
                &mut self.time,
                0..TIMES.len(),
                |time| {
                    match &TIMES[time] {
                        (.., TimeSymbol::Common) => text.get("new-common"),
                        (.., TimeSymbol::Cut) => text.get("new-cut"),
                        (count, unit, _) => {
                            // How many of them a whole note has.
                            let unit = (Fraction::WHOLE / unit.length()).numerator();
                            format!("{count}/{unit}")
                        }
                    }
                },
            );
            ui.end_row();

            let label = ui.checkbox(&mut self.has_pickup, text.get("new-pickup"));
            let pickups: Vec<_> = self.pickups().collect();
            if !pickups.iter().any(|(index, _)| *index == self.pickup)
                && let Some((longest, _)) = pickups.last()
            {
                self.pickup = *longest;
            }
            ui.add_enabled_ui(self.has_pickup, |ui| {
                let all = pickups.iter().map(|(index, _)| *index);
                choose(ui, "pickup", label.id, &mut self.pickup, all, |index| {
                    text.get(PICKUPS[index].1)
                });
            });
            ui.end_row();

            let label = ui.label(text.get("new-measures"));
            ui.add(DragValue::new(&mut self.measures).range(1..=999))
                .labelled_by(label.id);
            ui.end_row();

            let label = ui.label(text.get("new-tempo"));
            let field = TextEdit::singleline(&mut self.tempo)
                .desired_width(220.0)
                .hint_text(text.get("new-tempo-example"));
            ui.add(field).labelled_by(label.id);
            ui.end_row();

            ui.checkbox(&mut self.has_metronome, text.get("new-metronome"));
            ui.add_enabled_ui(self.has_metronome, |ui| {
                ui.horizontal(|ui| {
                    let beats = ui.add(DragValue::new(&mut self.beats).range(20..=400));
                    let label = ui.label(text.get("new-beats"));
                    beats.labelled_by(label.id);
                });
            });
            ui.end_row();
        });
    }
}

/// A list that opens, with a name for each of some values.
fn choose<T: Copy + PartialEq>(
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

fn key_name(text: &Text, fifths: i8, mode: Mode) -> String {
    let mode = match mode {
        Mode::Major => "major",
        Mode::Minor => "minor",
    };
    let signs = match fifths {
        0 => "0".to_owned(),
        1.. => format!("sharp-{fifths}"),
        _ => format!("flat-{}", -fifths),
    };
    text.get(&format!("key-{mode}-{signs}"))
}

/// The size of the music in percent, so that a system of so many staves fits on
/// a page, below the title.
fn size(staves: usize, height: Length, usual: PageFormat) -> u16 {
    let staves = i32::try_from(staves).unwrap_or(i32::MAX).max(1);
    let title = Length::from_mm(35);
    let room = height - usual.margins.top - usual.margins.bottom - title;
    // From one staff to the next, at full size.
    let staff = Length::from_evpu(260);
    let fits = room.units() / (staff.units() / 100).max(1) / staves;
    u16::try_from(fits)
        .unwrap_or(usual.size)
        .clamp(20, usual.size)
}

impl App {
    pub(crate) fn show_wizard(&mut self, ctx: &Context) {
        if let Some(document) = self.wizard.show(ctx, &self.text) {
            self.show_unnamed(ctx, LaidOut::new(document, Vec::new()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ensemble_fits_on_every_paper() {
        let text = Text::new(&["fr".to_owned()]);
        let mut wizard = Wizard::new(&[]);
        for ensemble in ENSEMBLES.iter().flat_map(|(_, ensembles)| *ensembles) {
            wizard.choose(*ensemble);
            for (paper, landscape) in [(0, false), (0, true), (1, false), (LETTER, false)] {
                wizard.paper = paper;
                wizard.landscape = landscape;
                let document = wizard.document(&text);
                let page = document.layouts[0].page;
                let limit = page.height - page.margins.bottom;
                for (index, page) in melodia_engrave::layout(&document).iter().enumerate() {
                    let lowest = page.measures.iter().map(|area| area.bottom_right.y).max();
                    assert!(
                        lowest.is_some_and(|lowest| lowest <= limit + Length::from_evpu(1)),
                        "{} on paper {paper} {landscape}: page {index} at {:?} of {limit:?}",
                        ensemble.0,
                        lowest
                    );
                }
            }
        }
    }

    #[test]
    fn instruments_find_their_place() {
        let mut wizard = Wizard::new(&["en-US".to_owned()]);
        assert_eq!(wizard.paper, LETTER);
        for key in ["violin", "flute", "horn", "flute"] {
            wizard.known = instruments::find(key).expect("known");
            wizard.add();
        }
        let names = wizard.names(&Text::new(&[]));
        assert_eq!(
            names,
            ["Flute 1", "Flute 2", "Horn in F", "Piano", "Violin"]
        );
        assert_eq!(wizard.selected, 1);
    }

    #[test]
    fn a_pickup_is_shorter_than_its_measure() {
        let mut wizard = Wizard::new(&[]);
        wizard.has_pickup = true;
        assert_eq!(wizard.pickup(), Some(Fraction::QUARTER));
        // 3/8, where only a sixteenth, an eighth and a quarter fit.
        wizard.time = 8;
        wizard.pickup = 4;
        assert_eq!(wizard.pickup(), None);
        assert_eq!(wizard.pickups().count(), 3);
    }
}

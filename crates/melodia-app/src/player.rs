//! The play controls, and what they control.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use egui::{DragValue, Role, Sense, StrokeKind, Ui, Vec2, WidgetInfo};
use fluent_bundle::FluentArgs;
use melodia_audio::{Playback, PlaybackError, SoundBank, State};
use melodia_model::{Document, Fraction, InstrumentId, Piece};
use melodia_play::{Place, Timeline, perform};

use crate::{
    Message,
    action::Action,
    cursor::Heard,
    icon::{self, Icon},
    text::Text,
    theme,
};

const BUTTON: f32 = 28.0;
const ICON_MARGIN: f32 = 4.0;
/// More than the time between two frames of sound.
const FRAME: Duration = Duration::from_millis(1);

pub(crate) struct Player {
    playback: Playback,
    piece: Option<Piece>,
    /// The number of each measure. An upbeat has 0.
    numbers: Vec<i32>,
    timeline: Timeline,
    /// The instruments that someone switched off.
    muted: BTreeSet<InstrumentId>,
    /// The measure in the field while someone changes it.
    edited: Option<i32>,
    /// Whether the performance fits the score and the instruments.
    is_ready: bool,
    /// How often someone chose where to play from.
    starts: usize,
}

impl Player {
    /// Nothing if the sounds are damaged.
    pub(crate) fn new(sounds: &'static [u8]) -> Option<Self> {
        Some(Self {
            playback: Playback::new(SoundBank::new(sounds).ok()?),
            piece: None,
            numbers: Vec::new(),
            timeline: Timeline::default(),
            muted: BTreeSet::new(),
            edited: None,
            is_ready: false,
            starts: 0,
        })
    }

    /// Takes the first piece of a new score.
    pub(crate) fn show_new_score(&mut self, document: &Document) {
        self.playback.stop();
        self.piece = document.pieces.first().cloned();
        self.numbers = self.piece.as_ref().map(numbers).unwrap_or_default();
        self.muted.clear();
        self.starts = 0;
        self.is_ready = false;
        self.prepare();
        self.playback.go_to(Duration::ZERO);
    }

    fn prepare(&mut self) {
        if self.is_ready {
            return;
        }
        self.is_ready = true;
        let Some(piece) = &self.piece else {
            return;
        };
        let is_heard = |staff| {
            let instrument = piece.instrument_of(staff);
            instrument.is_none_or(|instrument| !self.muted.contains(&instrument.id))
        };
        let rendition = perform(piece, is_heard);
        self.timeline = rendition.timeline;
        self.playback
            .set_performance(Arc::new(rendition.performance));
    }

    fn is_playing(&self) -> bool {
        self.playback.state() != State::Stopped
    }

    /// Plays from where the music stopped, or stops it.
    pub(crate) fn play_or_pause(&mut self) {
        if self.is_playing() {
            self.playback.stop();
            return;
        }
        self.starts += 1;
        let from = self.playback.position();
        // The sound card stops at a whole frame, which can be just before it.
        let is_over = from + FRAME >= self.playback.performance().end();
        self.playback
            .play(if is_over { Duration::ZERO } else { from });
    }

    /// Goes to a moment, and plays on if the music plays.
    fn go_to(&mut self, moment: Duration) {
        self.starts += 1;
        if self.is_playing() {
            self.playback.play(moment);
        } else {
            self.playback.go_to(moment);
        }
    }

    pub(crate) fn rewind(&mut self) {
        self.go_to(Duration::ZERO);
    }

    /// Goes to the first measure with a number.
    fn go_to_measure(&mut self, number: i32) {
        let measure = self.numbers.iter().position(|own| *own == number);
        let moment = measure.and_then(|measure| {
            let at = Fraction::ZERO;
            self.timeline.moment(Place { measure, at })
        });
        if let Some(moment) = moment {
            self.go_to(moment);
        }
    }

    fn mute(&mut self, instrument: InstrumentId, muted: bool) {
        if muted {
            self.muted.insert(instrument);
        } else {
            self.muted.remove(&instrument);
        }
        // The tempo stays, so the place does too.
        let (was_playing, place) = (self.is_playing(), self.playback.position());
        self.is_ready = false;
        self.prepare();
        if was_playing {
            self.playback.play(place);
        } else {
            self.playback.go_to(place);
        }
    }

    /// Keeps the music going. Returns why it stopped, if something went wrong.
    pub(crate) fn update(&mut self, ctx: &egui::Context) -> Option<Message> {
        let problem = self.playback.update().err().map(|error| {
            Message::new(match error {
                PlaybackError::NoOutput(_) => "play-no-output",
                PlaybackError::OutputLost => "play-output-lost",
                PlaybackError::Sounds(_) => "play-damaged-sounds",
            })
        });
        if self.is_playing() {
            // The cursor moves in every frame.
            ctx.request_repaint();
        } else if let Some(wait) = self.playback.next_update() {
            ctx.request_repaint_after(wait);
        }
        problem
    }

    /// Where the cursor stands. A score that nobody plays has none.
    pub(crate) fn heard(&self) -> Option<Heard> {
        if self.starts == 0 {
            return None;
        }
        let piece = self.piece.as_ref()?;
        let place = self.timeline.place(self.playback.position())?;
        Some(Heard {
            piece: piece.id,
            place,
            length: piece.measure_length(place.measure),
            starts: self.starts,
            is_playing: self.is_playing(),
        })
    }

    /// The number of the measure that is heard, and its beat.
    fn measure_and_beat(&self) -> Option<(i32, usize)> {
        let piece = self.piece.as_ref()?;
        let place = self.timeline.place(self.playback.position())?;
        let staff = piece.staves.first()?.id;
        let time = piece.time_at(staff, place.measure);
        let mut end = Fraction::ZERO;
        let ends = time.beats().into_iter().map(|beat| {
            end += beat;
            end
        });
        let beat = ends.take_while(|end| *end <= place.at).count();
        let last = time.beats().len().max(1);
        Some((*self.numbers.get(place.measure)?, (beat + 1).min(last)))
    }

    /// Shows the controls in a row.
    pub(crate) fn show(&mut self, ui: &mut Ui, text: &Text) -> Option<Action> {
        let mut chosen = None;
        ui.horizontal(|ui| {
            if button(ui, icon::REWIND, &text.get(Action::Rewind.name())) {
                chosen = Some(Action::Rewind);
            }
            let (icon, name) = if self.is_playing() {
                (icon::PAUSE, "play-pause")
            } else {
                (icon::PLAY, Action::Play.name())
            };
            if button(ui, icon, &text.get(name)) {
                chosen = Some(Action::Play);
            }
            ui.separator();
            if let Some((measure, beat)) = self.measure_and_beat() {
                self.measure_field(ui, text, measure);
                let mut values = FluentArgs::new();
                values.set("beat", beat);
                ui.label(text.get_with("play-beat", &values));
                ui.separator();
            }
            self.instruments(ui, text);
        });
        chosen
    }

    /// Shows the measure that is heard, and goes to the one that is typed.
    fn measure_field(&mut self, ui: &mut Ui, text: &Text, heard: i32) {
        let label = ui.label(text.get("play-measure"));
        let first = self.numbers.iter().min().copied().unwrap_or(0);
        let last = self.numbers.iter().max().copied().unwrap_or(0);
        // The music may not change what someone is typing.
        let mut number = self.edited.unwrap_or(heard);
        let field = DragValue::new(&mut number)
            .range(first..=last)
            // The arrow keys and screen readers go this far.
            .speed(1.0)
            .update_while_editing(false);
        let field = ui.add(field).labelled_by(label.id);
        if field.changed() {
            self.go_to_measure(number);
        }
        self.edited = field.has_focus().then_some(number);
    }

    /// The menu that chooses which instruments play.
    fn instruments(&mut self, ui: &mut Ui, text: &Text) {
        let Some(piece) = &self.piece else {
            return;
        };
        let names = (1..).zip(&piece.instruments).map(|(number, instrument)| {
            let name = instrument.name.to_plain();
            let name = name.trim();
            let name = if name.is_empty() {
                let mut values = FluentArgs::new();
                values.set("number", number);
                text.get_with("play-instrument", &values)
            } else {
                name.to_owned()
            };
            (instrument.id, name)
        });
        let names: Vec<(InstrumentId, String)> = names.collect();
        let mut changed = None;
        let menu = egui::containers::menu::MenuButton::new(text.get("play-instruments"));
        let stay = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        menu.config(stay).ui(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(400.0)
                .show(ui, |ui| {
                    for (id, name) in &names {
                        let mut is_heard = !self.muted.contains(id);
                        if ui.checkbox(&mut is_heard, name).changed() {
                            changed = Some((*id, !is_heard));
                        }
                    }
                });
        });
        if let Some((instrument, muted)) = changed {
            self.mute(instrument, muted);
        }
    }
}

/// The number of each measure, with those of an upbeat and other measures that
/// don't count taken from the one before.
fn numbers(piece: &Piece) -> Vec<i32> {
    let mut last = 0;
    let numbers = piece.measure_numbers().into_iter();
    numbers
        .map(|number| {
            last = number.unwrap_or(last);
            last
        })
        .collect()
}

fn button(ui: &mut Ui, icon: Icon, name: &str) -> bool {
    let (rect, button) = ui.allocate_exact_size(Vec2::splat(BUTTON), Sense::click());
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let widget = ui.style().interact(&button);
    let color = widget.fg_stroke.color;
    if button.hovered() {
        ui.painter().rect_filled(rect, 5.0, widget.weak_bg_fill);
    }
    icon::paint(ui.painter(), rect.shrink(ICON_MARGIN), icon, color);
    if button.has_focus() {
        let ring = theme::focus_ring(ui.visuals());
        ui.painter()
            .rect_stroke(rect, 5.0, ring, StrokeKind::Inside);
    }
    let clicked = button.clicked();
    button.on_hover_text(name);
    clicked
}

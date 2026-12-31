//! The play controls, and what they control.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use egui::{DragValue, Role, Sense, StrokeKind, Ui, Vec2, WidgetInfo};
use fluent_bundle::FluentArgs;
use melodia_audio::{Hands, Instrument, Playback, PlaybackError, SoundBank, State};
use melodia_edit::Command;
use melodia_model::{Document, Fraction, InstrumentId, MeasureId, Mix, Note, Piece, StaffId};
use melodia_play::{
    Level, Place, Swing, Timeline, count_in, levels, perform_with, sound_of, try_notes,
};
use serde::{Deserialize, Serialize};

use crate::{
    Message,
    action::Action,
    cursor::Heard,
    icon::{self, Icon},
    mixer::Mixer,
    text::Text,
    theme,
};

const BUTTON: f32 = 28.0;
const ICON_MARGIN: f32 = 4.0;
/// More than the time between two frames of sound.
const FRAME: Duration = Duration::from_millis(1);

/// A place that waits for the performance to be ready.
#[derive(Clone, Copy)]
struct Kept {
    place: Place,
    /// See [`Timeline::pass`].
    pass: usize,
    /// Whether the music was over, so that it starts again next time.
    is_over: bool,
}

/// What someone chose about the metronome.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Metronome {
    /// Whether it plays along.
    pub(crate) clicks: bool,
    /// Whether it counts a measure before the music starts.
    pub(crate) counts_in: bool,
}

/// Plays the first piece of a score. The score comes along with each call, so
/// that nothing here has to keep a copy while someone edits it.
pub(crate) struct Player {
    pub(crate) sounds: &'static [u8],
    playback: Playback,
    /// Plays notes while someone writes them.
    trial: Playback,
    /// Sounds what someone plays on a MIDI keyboard.
    live: Instrument,
    /// The number of each measure. An upbeat has 0.
    numbers: Vec<i32>,
    /// Tells after an edit where each measure went.
    measures: Vec<MeasureId>,
    timeline: Timeline,
    /// The staff that each part of the performance plays.
    staves: Vec<StaffId>,
    pub(crate) mixer: Mixer,
    pub(crate) metronome: Metronome,
    /// How the piece swings, unless the score decides.
    pub(crate) swing: Option<Swing>,
    /// Where the last count-in leads.
    counts_to: Option<Duration>,
    /// The measure in the field while someone changes it.
    edited: Option<i32>,
    /// Whether the performance fits the score and the instruments.
    is_ready: bool,
    /// Where the music was before an edit, until it is ready again.
    place: Option<Kept>,
    /// How often someone chose where to play from.
    starts: usize,
}

impl Player {
    /// Nothing if the sounds are damaged.
    pub(crate) fn new(sounds: &'static [u8]) -> Option<Self> {
        Some(Self {
            sounds,
            playback: Playback::new(SoundBank::new(sounds).ok()?),
            trial: Playback::new(SoundBank::new(sounds).ok()?),
            live: Instrument::new(SoundBank::new(sounds).ok()?),
            numbers: Vec::new(),
            measures: Vec::new(),
            timeline: Timeline::default(),
            staves: Vec::new(),
            mixer: Mixer::default(),
            metronome: Metronome::default(),
            swing: None,
            counts_to: None,
            edited: None,
            is_ready: false,
            place: None,
            starts: 0,
        })
    }

    /// Plays the keys of a MIDI keyboard.
    pub(crate) fn hands(&self) -> Hands {
        self.live.hands()
    }

    /// Takes the first piece of a new score.
    pub(crate) fn show_new_score(&mut self, document: &Document) {
        self.score_changed(document);
        self.swing = None;
        self.starts = 0;
        self.place = None;
        self.prepare(document);
        self.playback.go_to(Duration::ZERO);
    }

    /// Takes a new state of the same score. The music stops, but keeps its
    /// place. It is only prepared once someone plays it, so that editing a long
    /// score stays quick.
    pub(crate) fn score_changed(&mut self, document: &Document) {
        let kept = self.kept();
        self.playback.stop();
        self.is_ready = false;
        let piece = document.pieces.first();
        self.numbers = piece.map(numbers).unwrap_or_default();
        let measures = piece.map_or(&[][..], |piece| &piece.measures);
        let measures = measures.iter().map(|measure| measure.id).collect();
        let before = std::mem::replace(&mut self.measures, measures);
        self.place = kept.and_then(|mut kept| {
            let (piece, place) = (piece?, &mut kept.place);
            let id = before.get(place.measure)?;
            let now = self.measures.iter().position(|measure| measure == id);
            let last = self.measures.len().checked_sub(1)?;
            place.measure = now.unwrap_or(place.measure).min(last);
            let length = piece.measure_length(place.measure);
            if kept.is_over {
                (place.measure, place.at) = (last, piece.measure_length(last));
            } else if place.at >= length {
                // The next measure would come instead.
                place.at = Fraction::ZERO;
            }
            Some(kept)
        });
    }

    /// Lets someone hear notes as they write them, unless the music plays. The
    /// next notes take the place of the ones before.
    pub(crate) fn sound(&mut self, document: &Document, staff: StaffId, notes: &[Note]) {
        let Some(piece) = document.pieces.first().filter(|_| !self.is_playing()) else {
            return;
        };
        let notes = try_notes(piece, staff, notes);
        self.playback.leave();
        self.live.leave();
        self.trial.set_performance(Arc::new(notes));
        self.trial.set_levels(vec![level(piece, staff)]);
        self.trial.play(Duration::ZERO);
    }

    /// The place in the score where the music is.
    fn place(&self) -> Option<Place> {
        self.kept().map(|kept| kept.place)
    }

    fn kept(&self) -> Option<Kept> {
        if !self.is_ready {
            return self.place;
        }
        let position = self.playback.position();
        Some(Kept {
            place: self.timeline.place(position)?,
            pass: self.timeline.pass(position),
            is_over: self.is_over(),
        })
    }

    fn is_over(&self) -> bool {
        // The sound card stops at a whole frame, which can be just before it.
        self.playback.position() + FRAME >= self.playback.performance().end()
    }

    /// Makes the performance fit the score and the instruments.
    fn prepare(&mut self, document: &Document) {
        if self.is_ready {
            return;
        }
        let kept = self.place.take();
        self.is_ready = true;
        let Some(piece) = document.pieces.first() else {
            return;
        };
        let rendition = perform_with(piece, |_| true, self.swing);
        let rendition = rendition.with_metronome(piece, self.metronome.clicks);
        self.staves = rendition.staves;
        self.timeline = rendition.timeline;
        self.playback
            .set_performance(Arc::new(rendition.performance));
        self.mix_changed(document);
        if let Some(Kept { place, pass, .. }) = kept {
            // The measure may be one that no repeat or jump reaches any more.
            let moment = self.timeline.moment_in_pass(place, pass);
            self.playback.go_to(moment.unwrap_or_default());
        }
    }

    /// Mixes the instruments as the score says now. The music goes on.
    pub(crate) fn mix_changed(&mut self, document: &Document) {
        if self.is_ready
            && let Some(piece) = document.pieces.first()
        {
            let mix = |one: &melodia_model::Instrument| self.mixer.mix(one.id, one.mix);
            let levels = levels(piece, &self.staves, mix);
            self.playback.set_levels(levels);
        }
    }

    /// How each instrument is mixed at this moment, also while someone drags.
    pub(crate) fn mixes(&self, document: &Document) -> BTreeMap<InstrumentId, Mix> {
        let instruments = document.pieces.iter().take(1);
        let instruments = instruments.flat_map(|piece| &piece.instruments);
        let mixes = instruments.map(|one| (one.id, self.mixer.mix(one.id, one.mix)));
        mixes.collect()
    }

    /// Shows the mixer if it is open, and returns what to change in the score.
    pub(crate) fn show_mixer(
        &mut self,
        ctx: &egui::Context,
        text: &Text,
        document: &Document,
    ) -> Vec<Command> {
        let Some(piece) = document.pieces.first().filter(|_| self.mixer.is_open) else {
            return Vec::new();
        };
        let (commands, is_different) = self.mixer.show(ctx, text, piece);
        if is_different {
            self.mix_changed(document);
        }
        commands
    }

    pub(crate) fn is_playing(&self) -> bool {
        self.playback.state() != State::Stopped
    }

    /// Plays from where the music stopped, or stops it.
    pub(crate) fn play_or_pause(&mut self, document: &Document) {
        if self.is_playing() {
            self.playback.stop();
            return;
        }
        self.prepare(document);
        self.trial.leave();
        self.live.leave();
        self.starts += 1;
        let from = self.playback.position();
        let is_over = self.is_over();
        let from = if is_over { Duration::ZERO } else { from };
        self.start(document, from, true);
    }

    /// Plays from a moment, after a count-in if someone wants to have one.
    fn start(&mut self, document: &Document, from: Duration, may_count: bool) {
        let place = self.timeline.place(from);
        self.counts_to = None;
        if may_count
            && self.metronome.counts_in
            && let (Some(piece), Some(place)) = (document.pieces.first(), place)
        {
            let performance = self.playback.performance();
            let count_in = count_in(piece, performance, &self.timeline, place, from);
            self.playback.play_after(Arc::new(count_in), from);
            self.counts_to = Some(from);
        } else {
            self.playback.play(from);
        }
    }

    /// Whether the count-in still goes on.
    fn is_counting(&self) -> bool {
        self.is_playing() && self.counts_to == Some(self.playback.position())
    }

    /// Goes to a moment, and plays on if the music plays.
    fn go_to(&mut self, document: &Document, moment: Duration) {
        self.starts += 1;
        if self.is_playing() {
            self.start(document, moment, self.is_counting());
        } else {
            self.playback.go_to(moment);
        }
    }

    pub(crate) fn rewind(&mut self, document: &Document) {
        self.prepare(document);
        self.go_to(document, Duration::ZERO);
    }

    /// Goes to the first measure with a number.
    fn go_to_measure(&mut self, document: &Document, number: i32) {
        self.prepare(document);
        let measure = self.numbers.iter().position(|own| *own == number);
        let moment = measure.and_then(|measure| {
            let at = Fraction::ZERO;
            self.timeline.moment(Place { measure, at })
        });
        if let Some(moment) = moment {
            self.go_to(document, moment);
        }
    }

    /// Takes other choices about who plays. The music goes on.
    fn perform_again(&mut self, document: &Document) {
        // The tempo stays, so the place does too.
        let (was_playing, place) = (self.is_playing(), self.playback.position());
        let is_counting = self.is_counting();
        self.is_ready = false;
        self.prepare(document);
        if was_playing {
            self.start(document, place, is_counting);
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
        // Someone who writes without a sound card wants no message at each note.
        let _ = self.trial.update();
        if let Some(wait) = self.trial.next_update() {
            ctx.request_repaint_after(wait);
        }
        problem
    }

    /// Keeps the MIDI keyboard sounding, also while the window is hidden. It has
    /// the instrument of a staff, or else of the first one.
    pub(crate) fn update_live(
        &mut self,
        ctx: &egui::Context,
        document: &Document,
        staff: Option<StaffId>,
    ) {
        let has = |piece: &&Piece| staff.is_none_or(|id| piece.staves.iter().any(|s| s.id == id));
        if let Some(piece) = document.pieces.iter().find(has)
            && let Some(staff) = staff.or_else(|| Some(piece.staves.first()?.id))
        {
            self.live.set_sound(sound_of(piece, staff));
            self.live.set_level(level(piece, staff));
        }
        if self.live.is_waiting() && !self.is_playing() {
            // Some sound cards serve only one at a time.
            self.playback.leave();
            self.trial.leave();
        }
        self.live.update();
        if let Some(wait) = self.live.next_update() {
            ctx.request_repaint_after(wait);
        }
    }

    /// Where the cursor stands. A score that nobody plays has none.
    pub(crate) fn heard(&self, document: &Document) -> Option<Heard> {
        if self.starts == 0 {
            return None;
        }
        let piece = document.pieces.first()?;
        let place = self.place()?;
        Some(Heard {
            piece: piece.id,
            place,
            length: piece.measure_length(place.measure),
            starts: self.starts,
            is_playing: self.is_playing(),
        })
    }

    /// The number of the measure that is heard, and its beat.
    fn measure_and_beat(&self, document: &Document) -> Option<(i32, usize)> {
        let piece = document.pieces.first()?;
        let place = self.place()?;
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
    pub(crate) fn show(&mut self, ui: &mut Ui, text: &Text, document: &Document) -> Option<Action> {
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
            if let Some((measure, beat)) = self.measure_and_beat(document) {
                self.measure_field(ui, text, document, measure);
                let mut values = FluentArgs::new();
                values.set("beat", beat);
                ui.label(text.get_with("play-beat", &values));
                ui.separator();
            }
            let mixer =
                egui::Button::new(text.get(Action::Mixer.name())).selected(self.mixer.is_open);
            if ui.add(mixer).clicked() {
                chosen = Some(Action::Mixer);
            }
            self.metronome(ui, text, document);
            self.swing(ui, text, document);
        });
        chosen
    }

    /// Shows the measure that is heard, and goes to the one that is typed.
    fn measure_field(&mut self, ui: &mut Ui, text: &Text, document: &Document, heard: i32) {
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
            self.go_to_measure(document, number);
        }
        self.edited = field.has_focus().then_some(number);
    }

    /// The menu for the metronome.
    fn metronome(&mut self, ui: &mut Ui, text: &Text, document: &Document) {
        let before = self.metronome;
        lasting_menu(ui, &text.get("play-metronome"), |ui| {
            let Metronome { clicks, counts_in } = &mut self.metronome;
            ui.checkbox(clicks, text.get("play-clicks"));
            ui.checkbox(counts_in, text.get("play-count-in"));
        });
        if self.metronome.clicks != before.clicks {
            self.prepare(document);
            self.perform_again(document);
        }
    }

    /// The menu that chooses how much the music swings.
    fn swing(&mut self, ui: &mut Ui, text: &Text, document: &Document) {
        let before = self.swing;
        ui.menu_button(text.get("play-swing"), |ui| {
            for (swing, name) in [
                (None, "swing-written"),
                (Some(Swing::Straight), "swing-straight"),
                (Some(Swing::Light), "swing-light"),
                (Some(Swing::Standard), "swing-standard"),
                (Some(Swing::Hard), "swing-hard"),
            ] {
                ui.radio_value(&mut self.swing, swing, text.get(name));
            }
        });
        if self.swing != before {
            self.prepare(document);
            self.perform_again(document);
        }
    }
}

/// How a staff is mixed. Whoever writes on it hears it also when it is muted.
fn level(piece: &Piece, staff: StaffId) -> Level {
    let instrument = piece.instrument_of(staff);
    instrument.map_or_else(Level::default, |instrument| instrument.mix.into())
}

/// A menu that stays open while someone makes several choices.
fn lasting_menu(ui: &mut Ui, name: &str, content: impl FnOnce(&mut Ui)) {
    let stay = egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    egui::containers::menu::MenuButton::new(name)
        .config(stay)
        .ui(ui, content);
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

#[cfg(test)]
mod tests {
    use melodia_model::{Alteration, Ids, NoteValue, Pitch, Step, TimeSignature};

    use super::*;

    static SOUNDS: &[u8] = include_bytes!("../../melodia-audio/sounds/MuseScore_General_Lite.sf3");

    fn score(measures: usize) -> Document {
        Document::with_instrument("Flute", &[melodia_model::Clef::TREBLE], measures)
    }

    fn player(document: &Document) -> Player {
        let mut player = Player::new(SOUNDS).unwrap();
        player.show_new_score(document);
        player
    }

    #[test]
    fn an_edit_keeps_the_place() {
        let mut document = score(4);
        let mut player = player(&document);
        player.go_to_measure(&document, 3);
        let (place, moment) = (player.place(), player.playback.position());
        assert_eq!(place.map(|place| place.measure), Some(2));

        // Measures of half the length are over sooner.
        for measure in &mut document.pieces[0].measures {
            measure.time = Some(TimeSignature::new(2, NoteValue::Quarter));
        }
        player.score_changed(&document);
        assert_eq!(player.place(), place);
        assert!(!player.is_ready);
        player.prepare(&document);
        assert_eq!(player.place(), place);
        assert_eq!(player.playback.position(), moment / 2);
    }

    #[test]
    fn the_place_stays_in_a_shorter_score() {
        let mut player = player(&score(4));
        player.go_to_measure(&score(4), 4);
        let shorter = score(2);
        player.score_changed(&shorter);
        assert_eq!(player.place().map(|place| place.measure), Some(1));
        assert!(player.measure_and_beat(&shorter).is_some());
        player.play_or_pause(&shorter);
        assert_eq!(player.place().map(|place| place.measure), Some(1));
    }

    #[test]
    fn the_place_moves_along_with_its_measure() {
        let mut document = score(4);
        let mut player = player(&document);
        player.go_to_measure(&document, 3);
        document.pieces[0].measures.remove(0);
        player.score_changed(&document);
        assert_eq!(player.place().map(|place| place.measure), Some(1));
        // The place is in a part of the measure that goes away.
        player.prepare(&document);
        let beat = player.playback.performance().end() / 12;
        player.playback.go_to(beat * 7);
        document.pieces[0].measures[1].time = Some(TimeSignature::new(2, NoteValue::Quarter));
        player.score_changed(&document);
        player.prepare(&document);
        let start = Place {
            measure: 1,
            at: Fraction::ZERO,
        };
        assert_eq!(player.place(), Some(start));
    }

    #[test]
    fn notes_sound_while_the_music_rests() {
        let document = score(1);
        let staff = document.pieces[0].staves[0].id;
        let mut player = player(&document);
        let pitch = Pitch::new(Step::C, Alteration::NATURAL, 5);
        let note = Note::new(Ids::default().next(), pitch);
        player.sound(&document, staff, std::slice::from_ref(&note));
        assert_eq!(player.trial.state(), State::Preparing);
        player.metronome.counts_in = true;
        player.play_or_pause(&document);
        assert_eq!(player.trial.state(), State::Stopped);
        // Other choices do not cut the count-in off.
        player.swing = Some(Swing::Hard);
        player.perform_again(&document);
        assert!(player.is_counting());
        player.sound(&document, staff, &[note]);
        assert_eq!(player.trial.state(), State::Stopped);
    }
}

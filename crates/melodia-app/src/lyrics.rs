//! The Lyrics menu and the Lyrics window: a whole line of lyrics as text, and
//! its words given to notes with clicks.

use egui::{Context, Id, Role, TextEdit, Ui, WidgetInfo, vec2};
use fluent_bundle::FluentArgs;
use melodia_edit::{
    Command, LayoutEdit, LyricEdit, LyricVoice, Refusal, State, SystemEdit, WordEdit, look_up,
    verse_text, waiting_words,
};
use melodia_model::{
    EntryId, Length, LyricConnection, LyricLine, LyricPlace, LyricSide, LyricStyle, MeasureId,
    StaffId, Syllable,
};

use crate::{
    App,
    action::Action,
    canvas::{Gesture, Touch},
    text::Text,
    tool::Tool,
    typing::{line_values, number, with_number},
    words,
};

/// The Lyrics window, which stays open beside the score.
#[derive(Default)]
pub(crate) struct LyricsWindow {
    pub(crate) is_open: bool,
    /// Whether clicks in the score give notes their words.
    pub(crate) assigns: bool,
    /// Whose words it shows.
    voice: Option<LyricVoice>,
    /// What its field says. Someone may be in the middle of a word.
    text: String,
    /// What the score said when the field was last filled or read.
    seen: Option<(LyricVoice, LyricLine, String)>,
    /// The score after the last letter was typed here.
    typed: Option<State>,
    /// The score after the lyrics were last lowered here, and which of them.
    lowered: Option<(Lowered, State)>,
}

/// The lyrics that are lowered together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lowered {
    All,
    Staff(StaffId),
    /// Those of a staff in the system that starts at a measure.
    System(StaffId, MeasureId),
}

/// The space between two staff lines at full size.
const SPACE: Length = Length::from_evpu(24);

#[expect(
    clippy::cast_possible_truncation,
    reason = "the field has a small range"
)]
fn hundredths(number: f64) -> i32 {
    (number * 100.0).round() as i32
}

fn field_id() -> Id {
    Id::unique("lyrics window text")
}

impl App {
    /// Whether clicks give notes the words of the Lyrics window.
    pub(crate) fn is_assigning(&self) -> bool {
        self.tool == Tool::Lyrics && self.lyrics.is_open && self.lyrics.assigns
    }

    /// The voice whose words the menu and the window are about.
    fn sung_voice(&self) -> Option<LyricVoice> {
        let document = self.editor.document();
        let has_staff = |voice: &LyricVoice| {
            let mut pieces = document.pieces.iter();
            pieces.any(|piece| piece.staff(voice.staff).is_some())
        };
        let typed = self.typed_entry();
        let typed = typed.and_then(|(entry, _)| LyricVoice::of(document, entry));
        typed.or(self.lyrics.voice.filter(has_staff)).or_else(|| {
            // The first staff that has these words, or the first of all.
            let staves = document.pieces.iter().flat_map(|piece| &piece.staves);
            let mut voices = staves.map(|staff| LyricVoice::first(staff.id));
            let first = voices.clone().next();
            voices
                .find(|voice| !verse_text(document, *voice, self.lyric_line).is_empty())
                .or(first)
        })
    }

    pub(crate) fn change_words(&mut self, edit: WordEdit) {
        let result = self.editor.run(&Command::Words(edit));
        self.refusal = result.as_ref().err().copied();
        if let Ok(done) = result {
            self.score_changed(done.changed);
            self.refresh_typing();
        }
    }

    /// Does what the Lyrics menu asks for.
    pub(crate) fn run_lyrics(&mut self, action: Action) {
        let (later, to_gap) = match action {
            Action::LyricsWindow => {
                self.lyrics.is_open = !self.lyrics.is_open;
                return;
            }
            Action::ClickAssignment => {
                let is_on = self.is_assigning();
                self.finish_typing();
                self.lyrics.assigns = !is_on;
                self.lyrics.is_open |= !is_on;
                return;
            }
            Action::NumberVerses | Action::NumberChoruses | Action::NumberSections => {
                let mut style = self.editor.document().styles.lyrics;
                let numbers = match action {
                    Action::NumberVerses => &mut style.number_verses,
                    Action::NumberChoruses => &mut style.number_choruses,
                    _ => &mut style.number_sections,
                };
                *numbers = !*numbers;
                self.change_words(WordEdit::Style(style));
                return;
            }
            Action::LyricNumber
            | Action::LyricText(_)
            | Action::LyricNote(_)
            | Action::LyricUsualPlace => {
                self.change_syllable(action);
                return;
            }
            Action::LyricsLater => (true, false),
            Action::LyricsLaterToGap => (true, true),
            Action::LyricsEarlier => (false, false),
            _ => (false, true),
        };
        if let Some((entry, line)) = self.typed_entry() {
            self.change_words(WordEdit::Shift {
                entry,
                line,
                later,
                to_gap,
            });
        }
    }

    /// The syllable where someone types, as the score has it.
    pub(crate) fn typed_syllable(&self) -> Option<(EntryId, &Syllable)> {
        let (entry, line) = self.typed_entry()?;
        let (_, own) = look_up(self.editor.document(), entry)?;
        let mut all = own.lyrics.iter();
        let own = all.find(|own| own.line == line && !own.text.runs.is_empty())?;
        Some((entry, own))
    }

    /// Where a syllable is, whether it is moved from the usual place or not.
    fn place_of(&self, syllable: &Syllable) -> LyricPlace {
        let style = &self.editor.document().styles.lyrics;
        let usual = match syllable.connection {
            LyricConnection::Extender => style.held_place,
            _ => style.place,
        };
        syllable.place.unwrap_or(usual)
    }

    fn change_syllable(&mut self, action: Action) {
        let Some((entry, own)) = self.typed_syllable() else {
            return;
        };
        let (mut new, place) = (own.clone(), self.place_of(own));
        match action {
            Action::LyricNumber => new.numbered = !new.numbered,
            Action::LyricText(text) => new.place = Some(LyricPlace { text, ..place }),
            Action::LyricNote(note) => new.place = Some(LyricPlace { note, ..place }),
            _ => new.place = None,
        }
        let edit = LyricEdit {
            entry,
            line: new.line,
            syllable: Some(new),
        };
        self.change_words(WordEdit::Lyrics(vec![edit]));
    }

    /// Whether a choice in the Lyrics menu is the current one. Nothing for what
    /// is no choice.
    pub(crate) fn is_lyric_choice(&self, action: Action) -> Option<bool> {
        let style = &self.editor.document().styles.lyrics;
        let own = self.typed_syllable().map(|(_, own)| own);
        let place = own.map(|own| self.place_of(own));
        Some(match action {
            Action::NumberVerses => style.number_verses,
            Action::NumberChoruses => style.number_choruses,
            Action::NumberSections => style.number_sections,
            Action::LyricNumber => own.is_some_and(|own| own.numbered),
            Action::LyricText(side) => place.is_some_and(|place| place.text == side),
            Action::LyricNote(side) => place.is_some_and(|place| place.note == side),
            _ => return None,
        })
    }

    /// Gives the next word to the note that was clicked, or all words to it and
    /// the notes after it.
    pub(crate) fn assign_words(&mut self, touch: Touch) {
        let clicks = matches!(touch.gesture, Gesture::Click | Gesture::DoubleClick);
        let Some(spot) = touch.spot.filter(|_| clicks) else {
            return;
        };
        let (document, pages) = (self.editor.document(), self.shown());
        let found = words::lyric_at(document, pages, spot, self.lyric_line);
        let (Some((entry, _)), Some(from)) = (found, self.sung_voice()) else {
            return;
        };
        self.lyrics.voice = LyricVoice::of(document, entry);
        self.change_words(WordEdit::Assign {
            entry,
            line: self.lyric_line,
            all: touch.modifiers.command,
            from,
        });
    }

    /// Whether the last click had no word left to give.
    pub(crate) fn has_no_words(&self) -> bool {
        self.refusal == Some(Refusal::NothingToDo) && self.is_assigning()
    }

    /// The menu of the Lyrics tool.
    pub(crate) fn lyrics_menu(&mut self, ui: &mut Ui, chosen: &mut Option<Action>) {
        if self.tool != Tool::Lyrics || self.proof.is_some() {
            return;
        }
        let mut copy_to = None;
        ui.menu_button(self.text.get("menu-lyrics"), |ui| {
            let modes = [Action::LyricsWindow, Action::ClickAssignment];
            let moves: [&[Action]; 2] = [
                &[Action::LyricsLater, Action::LyricsLaterToGap],
                &[Action::LyricsEarlier, Action::LyricsEarlierToGap],
            ];
            self.items(ui, &[&modes, moves[0], moves[1]], chosen);
            ui.separator();
            self.items(ui, &[&[Action::LyricNumber]], chosen);
            ui.menu_button(self.text.get("lyrics-auto-number"), |ui| {
                let kinds = [
                    Action::NumberVerses,
                    Action::NumberChoruses,
                    Action::NumberSections,
                ];
                self.items(ui, &[&kinds], chosen);
            });
            ui.separator();
            let sides = [LyricSide::Left, LyricSide::Centre, LyricSide::Right];
            let can_move = self.has_typed_word();
            ui.add_enabled_ui(can_move, |ui| {
                ui.menu_button(self.text.get("lyrics-text-side"), |ui| {
                    self.items(ui, &[&sides.map(Action::LyricText)], chosen);
                });
                ui.menu_button(self.text.get("lyrics-note-side"), |ui| {
                    self.items(ui, &[&sides.map(Action::LyricNote)], chosen);
                });
            });
            self.items(ui, &[&[Action::LyricUsualPlace]], chosen);
            ui.separator();
            let from = self.sung_voice();
            let has_words = from.is_some_and(|from| {
                !verse_text(self.editor.document(), from, self.lyric_line).is_empty()
            });
            let others = self.other_staves(from);
            ui.add_enabled_ui(has_words && !others.is_empty(), |ui| {
                let values = line_values(self.lyric_line);
                ui.menu_button(self.text.get_with("lyrics-clone", &values), |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for staff in others {
                            if ui.button(self.name_of_staff(staff)).clicked() {
                                copy_to = from.map(|from| (from, staff));
                            }
                        }
                    });
                });
            });
        });
        if let Some((from, staff)) = copy_to {
            self.stay();
            self.store_typed();
            self.change_words(WordEdit::Clone {
                from,
                to: LyricVoice::first(staff),
                line: self.lyric_line,
            });
        }
    }

    /// The staves of the same piece.
    fn other_staves(&self, voice: Option<LyricVoice>) -> Vec<StaffId> {
        let pieces = &self.editor.document().pieces;
        let own = voice.and_then(|voice| {
            let mut pieces = pieces.iter();
            Some((voice, pieces.find(|own| own.staff(voice.staff).is_some())?))
        });
        let staves = own.map(|(voice, piece)| {
            let staves = piece.staves.iter().map(|staff| staff.id);
            staves.filter(|staff| *staff != voice.staff).collect()
        });
        staves.unwrap_or_default()
    }

    /// The instrument of a staff, with a number if it has more of them.
    fn name_of_staff(&self, staff: StaffId) -> String {
        let pieces = self.editor.document().pieces.iter();
        let mut instruments = pieces.flat_map(|piece| &piece.instruments);
        let found = instruments.find(|own| own.staves.contains(&staff));
        let place = found.and_then(|own| own.staves.iter().position(|own| *own == staff));
        let name = found.map(|own| own.name.to_plain()).unwrap_or_default();
        if !name.is_empty() && found.is_some_and(|own| own.staves.len() == 1) {
            return name;
        }
        let mut values = FluentArgs::new();
        values.set("name", name);
        values.set("number", place.unwrap_or(0) + 1);
        self.text.get_with("lyrics-staff", &values)
    }

    /// Shows the window over the score.
    pub(crate) fn show_lyrics_window(&mut self, ctx: &Context) {
        if self.tool != Tool::Lyrics || self.proof.is_some() || !self.lyrics.is_open {
            return;
        }
        let mut lowered = None;
        let voice = self.sung_voice();
        self.lyrics.voice = voice;
        self.fill_lyrics(voice);
        let area = self.canvas().area();
        let mut is_open = true;
        let mut line = self.lyric_line;
        let (mut has_typed, mut has_come, mut assigns) = (false, false, self.lyrics.assigns);
        let waiting = voice.map_or(0, |voice| {
            waiting_words(self.editor.document(), voice, line)
        });
        egui::Window::new(self.text.get("lyrics-window"))
            .id(Id::unique("lyrics window"))
            .open(&mut is_open)
            .collapsible(false)
            .default_width(340.0)
            .default_pos(area.right_top() + vec2(-376.0, 16.0))
            .constrain_to(area)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    line = choose_line(ui, &self.text, line);
                    if let Some(voice) = voice {
                        ui.separator();
                        let name = self.name_of_staff(voice.staff);
                        ui.add(egui::Label::new(name).truncate());
                    }
                });
                let label = self.text.get_with("lyrics-text", &line_values(line));
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .show(ui, |ui| {
                        let field = TextEdit::multiline(&mut self.lyrics.text)
                            .id(field_id())
                            .desired_rows(7)
                            .desired_width(f32::INFINITY);
                        let field = ui.add_enabled(voice.is_some(), field);
                        has_typed = field.changed();
                        has_come = field.gained_focus();
                    });
                ui.ctx()
                    .accesskit_node_builder(field_id(), |node| node.set_label(label));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut assigns, self.text.get("lyrics-click"));
                    let mut values = FluentArgs::new();
                    values.set("count", waiting);
                    ui.weak(self.text.get_with("lyrics-waiting", &values));
                });
                if assigns {
                    ui.weak(self.text.get("lyrics-click-help"));
                }
                ui.separator();
                lowered = self.lower_fields(ui, voice);
            });
        self.lyrics.is_open = is_open;
        if has_come {
            // One field at a time.
            self.finish_typing();
        }
        if assigns != self.lyrics.assigns {
            self.finish_typing();
            self.lyrics.assigns = assigns;
        }
        if let Some((what, lower)) = lowered {
            self.lower_lyrics(what, lower);
        }
        if has_typed && let Some(voice) = voice {
            self.write_lyrics(voice);
        }
        if line != self.lyric_line {
            self.choose_lyric_line(line);
        }
    }

    /// How far lyrics are lowered, by all, the staff and the system.
    fn lower_fields(&self, ui: &mut Ui, voice: Option<LyricVoice>) -> Option<(Lowered, Length)> {
        let document = self.editor.document();
        let staff = voice.map(|voice| voice.staff);
        // Scroll View has no systems.
        let start = self.typed_entry().filter(|_| !self.in_scroll_view());
        let start = start.and_then(|(entry, _)| words::system_start(document, self.shown(), entry));
        let rows = [
            ("lyrics-lower-all", Some(Lowered::All)),
            ("lyrics-lower-staff", staff.map(Lowered::Staff)),
            (
                "lyrics-lower-system",
                staff
                    .zip(start)
                    .map(|(staff, start)| Lowered::System(staff, start)),
            ),
        ];
        let mut changed = None;
        ui.label(self.text.get("lyrics-lower"));
        egui::Grid::new("lower lyrics")
            .num_columns(2)
            .show(ui, |ui| {
                for (name, what) in rows {
                    let label = ui.label(self.text.get(name));
                    let old = what.map_or(Length::ZERO, |what| self.lowered(what));
                    let mut spaces = old.to_inches() / SPACE.to_inches();
                    let field = egui::DragValue::new(&mut spaces)
                        .range(-10.0..=20.0)
                        .speed(0.05)
                        .max_decimals(2);
                    let field = ui.add_enabled(what.is_some(), field).labelled_by(label.id);
                    if field.changed()
                        && let Some(what) = what
                    {
                        changed = Some((what, SPACE.scale(hundredths(spaces), 100)));
                    }
                    ui.end_row();
                }
            });
        changed
    }

    fn lowered(&self, what: Lowered) -> Length {
        let document = self.editor.document();
        let mut pieces = document.pieces.iter();
        match what {
            Lowered::All => document.styles.lyrics.lower,
            Lowered::Staff(id) => pieces
                .find_map(|piece| piece.staff(id))
                .map_or(Length::ZERO, |staff| staff.lower_lyrics),
            Lowered::System(id, start) => {
                let layout = document.layout(self.layout);
                let mut pieces = layout.into_iter().flat_map(|own| own.pieces.values());
                pieces
                    .find_map(|piece| piece.systems.get(&start)?.staves.get(&id))
                    .map_or(Length::ZERO, |staff| staff.lower_lyrics)
            }
        }
    }

    fn lower_lyrics(&mut self, what: Lowered, lower: Length) {
        self.stay();
        self.store_typed();
        let command = match what {
            Lowered::All => {
                let style = self.editor.document().styles.lyrics;
                Command::Words(WordEdit::Style(LyricStyle { lower, ..style }))
            }
            Lowered::Staff(id) => Command::Words(WordEdit::LowerStaff(id, lower)),
            Lowered::System(id, start) => {
                let edit = SystemEdit::LowerLyrics(id, lower);
                Command::EditLayout {
                    layout: self.layout,
                    edit: LayoutEdit::System(vec![start], edit),
                }
            }
        };
        // Dragging the number is one step.
        let last = self.lyrics.lowered.filter(|(own, _)| *own == what);
        let result = self.editor.run_on(&command, last.map(|(_, state)| state));
        if let Ok(done) = result {
            self.score_changed(done.changed);
            self.lyrics.lowered = Some((what, self.editor.state()));
        }
    }

    /// Shows what the score says, unless that is what was typed here.
    fn fill_lyrics(&mut self, voice: Option<LyricVoice>) {
        let document = self.editor.document();
        let line = self.lyric_line;
        let now = voice.map(|voice| (voice, line, verse_text(document, voice, line)));
        if self.lyrics.seen != now {
            self.lyrics.text = now.as_ref().map_or_else(String::new, |now| now.2.clone());
            self.lyrics.seen = now;
        }
    }

    fn write_lyrics(&mut self, voice: LyricVoice) {
        let line = self.lyric_line;
        let edit = Command::Words(WordEdit::Verse {
            voice,
            line,
            text: self.lyrics.text.clone(),
        });
        self.stay();
        if let Ok(done) = self.editor.run_on(&edit, self.lyrics.typed) {
            self.score_changed(done.changed);
            self.lyrics.typed = Some(self.editor.state());
        }
        let now = verse_text(self.editor.document(), voice, line);
        self.lyrics.seen = Some((voice, line, now));
    }
}

/// Chooses a verse, chorus or section and its number.
pub(crate) fn choose_line(ui: &mut Ui, text: &Text, line: LyricLine) -> LyricLine {
    let mut chosen = line;
    let mut parts = [0, 1, 2];
    if ui.layout().prefer_right_to_left() {
        parts.reverse();
    }
    for part in parts {
        if part == 0 {
            choose_kind(ui, text, line, &mut chosen);
            continue;
        }
        let (sign, name, number) = if part == 1 {
            let before = number(line).saturating_sub(1).max(1);
            ("−", "lyric-line-previous", before)
        } else {
            ("+", "lyric-line-next", number(line).saturating_add(1))
        };
        let name = text.get(name);
        let button = ui.small_button(sign).on_hover_text(name.clone());
        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, name.clone()));
        if button.clicked() {
            chosen = with_number(line, number);
        }
    }
    chosen
}

fn choose_kind(ui: &mut Ui, text: &Text, line: LyricLine, chosen: &mut LyricLine) {
    let name = |line| text.get_with("lyric-line", &line_values(line));
    ui.menu_button(name(line), |ui| {
        for kind in [
            LyricLine::Verse(number(line)),
            LyricLine::Chorus(number(line)),
            LyricLine::Section(number(line)),
        ] {
            if ui.selectable_label(kind == line, name(kind)).clicked() {
                *chosen = kind;
            }
        }
    });
}

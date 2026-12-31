//! Typing lyrics and chord symbols into the score, for the Lyrics and Chord
//! tools: a text field lies over the page at the note that is being given words.

use egui::{
    Align2, Area, Color32, Context, Event, EventFilter, FontId, Id, Key, Margin, Order, Pos2, Rect,
    TextEdit, Ui, UiBuilder,
    text::{CCursor, CCursorRange},
    vec2,
};
use fluent_bundle::FluentArgs;
use melodia_edit::{
    ChordName, ChordTyping, Done, Editor, Go, LyricTyping, Place, Refusal, spell_at,
};
use melodia_model::{ChordNote, Document, EntryId, LyricLine};
use melodia_text::Font;

use crate::{
    App,
    action::{self, Action},
    canvas::{Gesture, Touch},
    cursor::Line,
    lyrics, page, theme,
    tool::Tool,
    words::{self, Field},
};

/// What someone is typing in the score.
pub(crate) struct Typing {
    what: What,
    text: String,
    /// What the score says there.
    stored: String,
    /// The field has just moved here. All of its text gets selected, to be typed
    /// over.
    is_new: bool,
    /// The caret goes behind the text.
    goes_to_end: bool,
    /// The list of suffixes, with the one that is chosen in it.
    list: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum What {
    Lyric(LyricTyping),
    Chord(ChordTyping),
}

impl What {
    fn text(&self, document: &Document) -> String {
        match self {
            Self::Lyric(typing) => typing.text(document),
            Self::Chord(typing) => typing.text(document),
        }
    }

    fn leave(&mut self, editor: &mut Editor, text: &str, go: Go) -> Result<Option<Done>, Refusal> {
        match self {
            Self::Lyric(typing) => typing.leave(editor, text, go),
            Self::Chord(typing) => typing.leave(editor, text, go),
        }
    }
}

/// What a key does while someone types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Go(Go),
    /// Writes it, and ends typing.
    End,
    /// Ends typing. A chord that is half typed is thrown away.
    Escape,
    /// Goes through the list of suffixes.
    Choose(bool),
    Pick,
    Run(Action),
}

/// A space that keeps two syllables together, on one note.
const HARD_SPACE: char = '\u{A0}';

/// The suffixes that `:0` offers, in the order of their numbers from 1.
const SUFFIXES: [&str; 24] = [
    "m", "7", "maj7", "m7", "°", "°7", "ø7", "+", "6", "m6", "9", "m9", "maj9", "11", "13", "sus4",
    "sus2", "7sus4", "add9", "7(b9)", "7(#9)", "7(b5)", "m7(b5)", "m(maj7)",
];

fn field_id() -> Id {
    Id::unique("words in the score")
}

impl App {
    /// Whether clicks choose where to type.
    pub(crate) fn is_typing_tool(&self) -> bool {
        matches!(self.tool, Tool::Lyrics | Tool::Chord) && self.proof.is_none()
    }

    /// The note that is being given words, and their line.
    pub(crate) fn typed_entry(&self) -> Option<(EntryId, LyricLine)> {
        let What::Lyric(typing) = self.typing.as_ref()?.what else {
            return None;
        };
        Some((typing.entry(), typing.line()))
    }

    /// Whether the field for lyrics says something. The score may not know yet.
    pub(crate) fn has_typed_word(&self) -> bool {
        let has_word = |typing: &Typing| !typing.text.trim().is_empty();
        self.typed_entry().is_some() && self.typing.as_ref().is_some_and(has_word)
    }

    /// Takes the keys that place a syllable, before they zoom the page.
    pub(crate) fn press_lyric_keys(&mut self, ctx: &Context) {
        if self.typed_entry().is_none() || !ctx.memory(|memory| memory.has_focus(field_id())) {
            return;
        }
        let actions: Vec<Action> = ctx.input_mut(|input| {
            let keys = action::LYRIC_KEYS.iter();
            let pressed = keys.filter(|(keys, _)| input.consume_shortcut(keys));
            pressed.map(|(_, action)| *action).collect()
        });
        for action in actions {
            self.run(ctx, action);
        }
    }

    fn start_typing(&mut self, what: What) {
        let text = what.text(self.editor.document());
        if let What::Lyric(typing) = &what {
            self.lyric_line = typing.line();
        }
        self.typing = Some(Typing {
            what,
            stored: text.clone(),
            text,
            is_new: true,
            goes_to_end: false,
            list: None,
        });
        self.reveals = true;
    }

    /// Writes what is in the field, and takes the field away.
    pub(crate) fn finish_typing(&mut self) {
        self.write_typed(Go::Stay);
        self.typing = None;
    }

    /// Writes what is in the field, which stays.
    pub(crate) fn store_typed(&mut self) {
        self.write_typed(Go::Stay);
        if let Some(typing) = &mut self.typing {
            // Whoever saves goes on with the same word.
            typing.is_new = false;
        }
    }

    /// Shows in the field what the score says now, as after undo.
    pub(crate) fn refresh_typing(&mut self) {
        let document = self.editor.document();
        let Some(typing) = &mut self.typing else {
            return;
        };
        let is_there = match typing.what {
            What::Lyric(own) => LyricTyping::start(document, own.entry(), own.line()).is_some(),
            What::Chord(own) => ChordTyping::start(document, own.spot()).is_some(),
        };
        if !is_there {
            self.typing = None;
            return;
        }
        typing.stored = typing.what.text(document);
        typing.text.clone_from(&typing.stored);
        typing.is_new = true;
    }

    /// Writes the text into the score and goes on. Tells whether that worked.
    fn write_typed(&mut self, go: Go) -> bool {
        let Some(mut typing) = self.typing.take() else {
            return false;
        };
        if let What::Chord(_) = typing.what {
            typing.text = with_numbered_suffix(&typing.text);
        }
        let before = typing.what;
        let result = typing.what.leave(&mut self.editor, &typing.text, go);
        self.refusal = result.as_ref().err().copied();
        match result {
            Ok(done) => {
                if let Some(done) = done {
                    self.score_changed(done.changed);
                }
                let place = |what| match what {
                    What::Lyric(own) => (Some((own.entry(), own.line())), None),
                    What::Chord(own) => (None, Some(own.spot())),
                };
                let is_end = place(before) == place(typing.what)
                    && matches!(go, Go::Next | Go::Hyphen | Go::NextMeasure);
                // After the last note there is nowhere to go on to.
                if is_end {
                    return true;
                }
                self.start_typing(typing.what);
                true
            }
            Err(Refusal::Gone) => false,
            Err(_) => {
                self.typing = Some(typing);
                false
            }
        }
    }

    /// Whether keys of a MIDI keyboard name the chord that is typed.
    pub(crate) fn names_chords(&self) -> bool {
        let chord = |typing: &Typing| matches!(typing.what, What::Chord(_));
        self.is_typing_tool() && self.typing.as_ref().is_some_and(chord)
    }

    /// Writes the name of a chord that was played into the field.
    pub(crate) fn name_played(&mut self, keys: &[u8]) {
        let document = self.editor.document();
        let Some(typing) = &mut self.typing else {
            return;
        };
        let (What::Chord(own), Some(played)) = (typing.what, melodia_play::name_chord(keys)) else {
            return;
        };
        let spot = own.spot();
        let place = Place::new(spot.staff, spot.measure, spot.at);
        let note = |key: u8| {
            // The key signature decides between sharps and flats.
            let pitch = spell_at(document, place, key + 60).ok()?;
            Some(ChordNote {
                step: pitch.step,
                alteration: pitch.alteration,
            })
        };
        let Some(root) = note(played.root) else {
            return;
        };
        let name = ChordName {
            root: Some(root),
            suffix: played.suffix.to_owned(),
            bass: played.bass.and_then(note),
        };
        typing.text = own.written(document, &name);
        // A space goes on, and another chord takes its place.
        typing.goes_to_end = true;
        self.refusal = None;
    }

    /// Whether the music plays the chord symbols.
    pub(crate) fn plays_chords(&self) -> bool {
        let mut pieces = self.editor.document().pieces.iter();
        pieces.all(|piece| !piece.silent_chords)
    }

    /// The menu of the Chord tool.
    pub(crate) fn chord_menu(&self, ui: &mut Ui, chosen: &mut Option<Action>) {
        if self.tool == Tool::Chord && self.proof.is_none() {
            ui.menu_button(self.text.get("menu-chord"), |ui| {
                self.items(ui, &[&[Action::PlayChords]], chosen);
            });
        }
    }

    /// Whether what is in the field is no chord.
    pub(crate) fn is_no_chord(&self) -> bool {
        let chord = |typing: &Typing| matches!(typing.what, What::Chord(_));
        self.refusal == Some(Refusal::NotPossible) && self.typing.as_ref().is_some_and(chord)
    }

    /// Puts the field where someone clicked.
    pub(crate) fn click_to_type(&mut self, touch: Touch) {
        let clicks = matches!(touch.gesture, Gesture::Click | Gesture::DoubleClick);
        let Some(spot) = touch.spot.filter(|_| clicks) else {
            return;
        };
        let (document, pages) = (self.editor.document(), self.shown());
        // Find it first: writing the last word may move the notes.
        let what = if self.tool == Tool::Lyrics {
            let found = words::lyric_at(document, pages, spot, self.lyric_line);
            found.map(|(entry, line)| {
                LyricTyping::start(document, entry, line)
                    .map(What::Lyric)
                    .ok_or(Refusal::NotPossible)
            })
        } else {
            let found = words::chord_at(document, pages, spot);
            found.and_then(|spot| Some(Ok(What::Chord(ChordTyping::start(document, spot)?))))
        };
        if self.typing.is_some() && !self.write_typed(Go::Stay) {
            return;
        }
        self.typing = None;
        match what {
            Some(Ok(what)) => self.start_typing(what),
            Some(Err(refusal)) => self.refusal = Some(refusal),
            None => {}
        }
    }

    /// Goes on to another line of lyrics.
    pub(crate) fn choose_lyric_line(&mut self, line: LyricLine) {
        self.lyric_line = line;
        let Some(What::Lyric(typing)) = self.typing.as_ref().map(|typing| typing.what) else {
            return;
        };
        if self.write_typed(Go::Stay) {
            let new = LyricTyping::start(self.editor.document(), typing.entry(), line);
            match new {
                Some(new) => self.start_typing(What::Lyric(new)),
                None => self.typing = None,
            }
        }
    }

    /// Where someone types, to keep it in the window.
    pub(crate) fn typed_place(&self) -> Option<Line> {
        let field = self.field()?;
        let (x, y) = (field.x.to_inches(), field.baseline.to_inches());
        let above = field.size.to_inches() * 2.0;
        Some(Line {
            page: field.page,
            x,
            top: y - above,
            bottom: y + above / 2.0,
        })
    }

    fn field(&self) -> Option<Field> {
        let (document, pages) = (self.editor.document(), self.shown());
        match self.typing.as_ref()?.what {
            What::Lyric(typing) => {
                words::lyric_field(document, pages, typing.entry(), typing.line())
            }
            What::Chord(typing) => words::chord_field(document, pages, typing.spot()),
        }
    }

    /// Shows the field, and does what was typed in it.
    pub(crate) fn show_typing(&mut self, ui: &mut Ui) {
        if !self.is_typing_tool() {
            return;
        }
        let field = self.field();
        let canvas = self.canvas();
        let place = field.and_then(|field| {
            let at = canvas.on_screen(field.page, field.x, field.baseline)?;
            let size = page::inches(field.size.to_inches(), canvas.scale());
            Some((at, size, field.is_centred))
        });
        let area = canvas.area();
        let Some(typing) = &mut self.typing else {
            return;
        };
        let ctx = ui.ctx().clone();
        let is_blocked = ctx.memory(|memory| memory.top_modal_layer().is_some())
            || egui::Popup::is_any_open(&ctx);
        let presses = if ctx.memory(|memory| memory.has_focus(field_id())) && !is_blocked {
            pressed(&ctx, typing)
        } else {
            Vec::new()
        };
        // Where the page has scrolled away, the field waits out of sight.
        let place = place.unwrap_or((area.left_top() - vec2(400.0, 400.0), 16.0, false));
        let label = match typing.what {
            What::Lyric(own) => self.text.get_with("typing-lyric", &line_values(own.line())),
            What::Chord(_) => self.text.get("typing-chord"),
        };
        let below = typing.show(ui, area, place, &label, is_blocked);
        let picked = typing.show_list(&ctx, below);

        // Words that were pasted go under one note each.
        let is_lyric = matches!(typing.what, What::Lyric(_));
        while let Some(typing) = &mut self.typing
            && let Some((word, rest, go)) = first_word(&typing.text, is_lyric)
        {
            typing.text = word;
            self.stay();
            if !self.write_typed(go) {
                break;
            }
            if let Some(typing) = &mut self.typing
                && !rest.is_empty()
            {
                (typing.text, typing.is_new) = (rest, false);
                typing.wants_end(&ctx);
            }
            ctx.request_repaint();
        }
        if let Some(suffix) = picked
            && let Some(typing) = &mut self.typing
        {
            typing.pick(&ctx, suffix);
        }
        for press in presses {
            self.stay();
            self.press_typing(&ctx, press);
            ctx.request_repaint();
        }
    }

    fn press_typing(&mut self, ctx: &Context, press: Press) {
        match press {
            Press::Go(go) => {
                self.write_typed(go);
            }
            Press::End => {
                if self.write_typed(Go::Stay) {
                    self.typing = None;
                }
            }
            Press::Escape => {
                let is_lyric = |typing: &Typing| matches!(typing.what, What::Lyric(_));
                if self.typing.as_ref().is_some_and(is_lyric) {
                    self.write_typed(Go::Stay);
                }
                self.typing = None;
                self.refusal = None;
            }
            Press::Choose(down) => {
                if let Some(Typing { list: Some(at), .. }) = &mut self.typing {
                    let last = SUFFIXES.len() - 1;
                    *at = if down {
                        (*at + 1).min(last)
                    } else {
                        at.saturating_sub(1)
                    };
                }
            }
            Press::Pick => {
                if let Some(typing) = &mut self.typing
                    && let Some(at) = typing.list
                {
                    typing.pick(ctx, SUFFIXES[at]);
                }
            }
            Press::Run(action) => self.run(ctx, action),
        }
    }

    /// Chooses the line of lyrics to type in, in the status bar.
    pub(crate) fn lyric_lines(&mut self, ui: &mut Ui) {
        if !self.is_typing_tool() || self.tool != Tool::Lyrics || self.lyrics.is_open {
            return;
        }
        ui.separator();
        let line = lyrics::choose_line(ui, &self.text, self.lyric_line);
        if line != self.lyric_line {
            self.choose_lyric_line(line);
        }
    }
}

pub(crate) fn number(line: LyricLine) -> u8 {
    let (LyricLine::Verse(number) | LyricLine::Chorus(number) | LyricLine::Section(number)) = line;
    number
}

pub(crate) fn with_number(line: LyricLine, number: u8) -> LyricLine {
    match line {
        LyricLine::Verse(_) => LyricLine::Verse(number),
        LyricLine::Chorus(_) => LyricLine::Chorus(number),
        LyricLine::Section(_) => LyricLine::Section(number),
    }
}

pub(crate) fn line_values(line: LyricLine) -> FluentArgs<'static> {
    let mut values = FluentArgs::new();
    let kind = match line {
        LyricLine::Verse(_) => "verse",
        LyricLine::Chorus(_) => "chorus",
        LyricLine::Section(_) => "section",
    };
    values.set("kind", kind);
    values.set("number", number(line));
    values
}

/// The text up to the first space or hyphen, what follows it, and where the
/// rest goes. In a chord symbol a hyphen is a minus.
fn first_word(text: &str, is_lyric: bool) -> Option<(String, String, Go)> {
    let is_end =
        |letter: char| matches!(letter, ' ' | '\n' | '\r' | '\t') || (is_lyric && letter == '-');
    let (at, letter) = text.char_indices().find(|(_, letter)| is_end(*letter))?;
    let word = text[..at].to_owned();
    let mut rest = &text[at + letter.len_utf8()..];
    let go = if letter == '-' { Go::Hyphen } else { Go::Next };
    // The end of a line, or a space after a comma, is one space.
    if go == Go::Next && !rest.trim().is_empty() {
        rest = rest.trim_start();
    }
    Some((word, rest.to_owned(), go))
}

/// `:5` after the root stands for the fifth suffix of the list.
fn with_numbered_suffix(text: &str) -> String {
    let numbered = text.rsplit_once(':').and_then(|(root, number)| {
        let number: usize = number.trim().parse().ok()?;
        let suffix = SUFFIXES.get(number.checked_sub(1)?)?;
        Some(format!("{root}{suffix}"))
    });
    numbered.unwrap_or_else(|| text.to_owned())
}

/// Takes the keys that do more than edit the text.
fn pressed(ctx: &Context, typing: &Typing) -> Vec<Press> {
    let state = egui::text_edit::TextEditState::load(ctx, field_id());
    let range = state.and_then(|state| state.cursor.char_range());
    let length = typing.text.chars().count();
    let is_at = |end: usize| {
        range.is_none_or(|range| range.primary == range.secondary && range.primary.index.0 == end)
    };
    let is_untouched = typing.text == typing.stored;
    let is_lyric = matches!(typing.what, What::Lyric(_));
    let has_list = typing.list.is_some();
    ctx.input_mut(|input| {
        let mut all = Vec::new();
        input.events.retain_mut(|event| {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            let plain = modifiers.is_none();
            let shift = modifiers.shift_only();
            let press = match key {
                Key::ArrowUp | Key::ArrowDown if plain && has_list => {
                    Press::Choose(*key == Key::ArrowDown)
                }
                Key::Enter | Key::Tab if plain && has_list => Press::Pick,
                Key::Enter if plain => Press::End,
                Key::Escape if plain => Press::Escape,
                Key::ArrowUp if plain && is_lyric => Press::Go(Go::LineUp),
                Key::ArrowDown if plain && is_lyric => Press::Go(Go::LineDown),
                Key::Tab if plain && is_lyric => Press::Go(Go::Right),
                Key::Tab if shift && is_lyric => Press::Go(Go::Left),
                Key::Tab if plain => Press::Go(Go::NextMeasure),
                Key::Tab if shift => Press::Go(Go::PreviousMeasure),
                Key::ArrowLeft if plain && is_at(0) => Press::Go(Go::Left),
                Key::ArrowRight if plain && is_at(length) => Press::Go(Go::Right),
                Key::Backspace if plain && length == 0 => Press::Go(Go::Left),
                Key::Space if shift => Press::Go(Go::Left),
                // Until something is typed, undo belongs to the score.
                Key::Z if modifiers.command_only() && is_untouched => Press::Run(Action::Undo),
                Key::Y if modifiers.command_only() && is_untouched => Press::Run(Action::Redo),
                Key::Space if modifiers.command_only() && is_lyric => {
                    *event = Event::Text(HARD_SPACE.to_string());
                    return true;
                }
                _ => return true,
            };
            all.push(press);
            false
        });
        if all.contains(&Press::Go(Go::Left)) {
            // Shift with the space bar types a space too.
            input
                .events
                .retain(|event| !matches!(event, Event::Text(text) if text == " "));
        }
        all
    })
}

impl Typing {
    /// Shows the field, and returns where something under it can go.
    fn show(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        (at, size, is_centred): (Pos2, f32, bool),
        label: &str,
        is_blocked: bool,
    ) -> Pos2 {
        let font = FontId::new(size, theme::words(false, false));
        let color = Color32::from_rgb(110, 20, 145);
        let measured = ui.fonts_mut(|fonts| {
            let shown = self.text.replace(' ', "\u{A0}");
            fonts.layout_no_wrap(shown, font.clone(), color)
        });
        let width = measured.size().x.max(size * 0.5) + 2.0;
        let serif = Font::get(melodia_text::FontId::serif(false, false));
        #[expect(clippy::cast_precision_loss, reason = "font units are small")]
        let ascent = size * serif.ascent() as f32 / serif.units_per_em() as f32;
        let left = if is_centred { at.x - width / 2.0 } else { at.x };
        let corner = Pos2::new(left, at.y - ascent);
        let height = measured.size().y;
        let rect = Rect::from_min_size(corner, vec2(width, height));

        let mut over = ui.new_child(UiBuilder::new().max_rect(rect));
        over.set_clip_rect(area.intersect(ui.clip_rect()));
        // The paper hides what the page says here.
        let paper = rect.expand2(vec2(size * 0.15, 1.0));
        over.painter()
            .rect_filled(paper, 2.0, Color32::from_rgb(246, 238, 250));
        // The page is white, whatever the theme of the window.
        over.visuals_mut().selection.bg_fill = Color32::from_rgb(222, 196, 236);
        over.visuals_mut().selection.stroke.color = color;
        over.visuals_mut().text_cursor.stroke.color = color;
        let field = TextEdit::singleline(&mut self.text)
            .id(field_id())
            .font(font)
            .text_color(color)
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .clip_text(false)
            .event_filter(EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            })
            .desired_width(width);
        let mut output = field.show(&mut over);
        let is_free = ui.memory(|memory| memory.focused().is_none());
        if self.is_new || (is_free && !is_blocked) {
            output.response.request_focus();
        }
        if self.is_new {
            self.is_new = false;
            let all = CCursorRange::select_all(&output.galley);
            output.state.cursor.set_char_range(Some(all));
            output.state.store(ui.ctx(), field_id());
            ui.ctx().request_repaint();
        }
        if std::mem::take(&mut self.goes_to_end) {
            self.wants_end(ui.ctx());
            ui.ctx().request_repaint();
        }
        let is_chord = matches!(self.what, What::Chord(_));
        if output.response.changed() {
            self.list = (is_chord && self.text.ends_with(":0")).then_some(0);
        }
        let said = label.to_owned();
        ui.ctx()
            .accesskit_node_builder(field_id(), |node| node.set_label(said));
        rect.left_bottom()
    }

    /// Puts the caret at the end of the text once it is shown.
    fn wants_end(&self, ctx: &Context) {
        let mut state = egui::text_edit::TextEditState::load(ctx, field_id()).unwrap_or_default();
        let end = CCursor::new(self.text.chars().count());
        state.cursor.set_char_range(Some(CCursorRange::one(end)));
        state.store(ctx, field_id());
    }

    /// Shows the suffixes to pick from, and returns the one that was clicked.
    fn show_list(&mut self, ctx: &Context, below: Pos2) -> Option<&'static str> {
        let chosen = self.list?;
        let mut picked = None;
        Area::new(Id::unique("chord suffixes"))
            .order(Order::Foreground)
            .pivot(Align2::LEFT_TOP)
            .fixed_pos(below + vec2(0.0, 4.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(330.0);
                    ui.columns(3, |columns| {
                        let rows = SUFFIXES.len().div_ceil(3);
                        for (index, suffix) in SUFFIXES.iter().enumerate() {
                            let ui = &mut columns[index / rows];
                            let name = format!("{}  {suffix}", index + 1);
                            if ui.selectable_label(index == chosen, name).clicked() {
                                picked = Some(*suffix);
                            }
                        }
                    });
                });
            });
        picked
    }

    fn pick(&mut self, ctx: &Context, suffix: &str) {
        self.list = None;
        if let Some((root, _)) = self.text.rsplit_once(':') {
            self.text = format!("{root}{suffix}");
            self.wants_end(ctx);
        }
        ctx.memory_mut(|memory| memory.request_focus(field_id()));
    }
}

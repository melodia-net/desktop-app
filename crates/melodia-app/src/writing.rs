//! Writing music in the window: the entry tools, undo, new scores, and care for
//! work that is not saved.

use egui::{Context, Key, Modifiers, ViewportCommand};
use fluent_bundle::FluentArgs;
use melodia_edit::{
    Changed, Corner, Editor, Place, Reaction, Refusal, SimpleEntry, Stroke, look_up, spell_at,
};
use melodia_midi::{Chords, KeyEvent, Played};
use melodia_model::{Alteration, Document, Grace, Placement, Surroundings};
use web_time::Instant;

use crate::{
    App, Moment, NAME,
    canvas::{Gesture, Touch},
    dialog::{self, Button},
    file::LaidOut,
    ink,
    keys::Press,
    metatool::{self, Meaning},
    on_note,
    player::Player,
    text::Text,
    tool::{Choice, Modifier, Tool},
};

/// What waits until someone decided about unsaved work.
pub(crate) enum Next {
    New,
    NewEmpty,
    Show {
        name: String,
        path: Option<String>,
        score: Box<LaidOut>,
    },
    Close,
}

/// Unsaved work, and what would throw it away.
pub(crate) struct Leaving {
    next: Next,
    /// Whether it is being saved now. Nobody is asked any more then.
    is_saving: bool,
}

fn surroundings(text: &Text, now: Moment, file: Option<&str>) -> Surroundings {
    let mut values = FluentArgs::new();
    // As a text, so that it gets no comma after the thousands.
    values.set("year", now.year.to_string());
    values.set("month", now.month);
    values.set("day", now.day);
    let name = file.and_then(|file| std::path::Path::new(file).file_stem());
    Surroundings {
        file_name: name.unwrap_or_default().to_string_lossy().into_owned(),
        date: text.get_with("text-today", &values),
        time: format!("{:02}:{:02}", now.hour, now.minute),
    }
}

impl App {
    /// Whether keys and clicks write music.
    pub(crate) fn is_writing(&self) -> bool {
        // The proof's pages are made up, and belong to no score.
        self.tool == Tool::SimpleEntry && self.proof.is_none()
    }

    /// Whether a button in a palette looks pressed.
    pub(crate) fn has(&self, choice: Choice) -> bool {
        let extras = &self.simple.extras;
        match choice {
            Choice::Tool(tool) => self.tool == tool,
            Choice::Duration(duration) => self.simple.value == duration.value(),
            Choice::Shape(shape) => self.shape == shape,
            Choice::Modifier(modifier) => match modifier {
                Modifier::Dot => extras.dots > 0,
                Modifier::Rest => extras.rest,
                Modifier::Tie => extras.tie,
                Modifier::Tuplet => extras.tuplet,
                Modifier::GraceNote => extras.grace.is_some(),
                Modifier::Eraser => self.erases,
                Modifier::Sharp | Modifier::Flat | Modifier::Natural => {
                    extras.accidental.is_some() && extras.accidental == alteration(modifier)
                }
            },
        }
    }

    pub(crate) fn pick(&mut self, choice: Choice) {
        self.finish_chord();
        let is_on = self.has(choice);
        let extras = &mut self.simple.extras;
        match choice {
            Choice::Tool(tool) => return self.pick_tool(tool),
            Choice::Shape(shape) => {
                self.shape = shape;
                return self.pick_tool(Tool::SmartShape);
            }
            Choice::Duration(duration) => {
                self.simple.value = duration.value();
                self.erases = false;
            }
            Choice::Modifier(modifier) => match modifier {
                Modifier::Dot => extras.dots = u8::from(!is_on),
                Modifier::Rest => extras.rest = !is_on,
                Modifier::Tie => extras.tie = !is_on,
                Modifier::Tuplet => extras.tuplet = !is_on,
                Modifier::GraceNote => {
                    extras.grace = (!is_on).then_some(Grace { slashed: false });
                }
                Modifier::Eraser => self.erases = !is_on,
                Modifier::Sharp | Modifier::Flat | Modifier::Natural => {
                    extras.accidental = alteration(modifier).filter(|_| !is_on);
                }
            },
        }
        // Whoever picks a note wants to write it.
        self.pick_tool(Tool::SimpleEntry);
    }

    pub(crate) fn pick_tool(&mut self, tool: Tool) {
        if self.tool == tool {
            return;
        }
        self.finish_typing();
        self.finish_page_text();
        self.tool = tool;
        self.held = None;
        self.waits = None;
        self.refusal = None;
        if self.proof.is_some() {
            return;
        }
        // The tool before may have left a measure without its rests.
        let finished = [
            self.simple.finish(&mut self.editor),
            self.speedy.finish(&mut self.editor),
        ];
        for changed in finished.into_iter().flatten() {
            self.score_changed(changed);
        }
        self.start_tool();
    }

    /// Brings the caret or the frame of a writing tool back.
    pub(crate) fn start_tool(&mut self) {
        if self.is_writing() {
            self.simple.start(&self.editor);
        } else if self.is_speedy() {
            self.speedy.start(&self.editor);
        }
        self.keep_to_layout();
        self.reveals = true;
    }

    /// Does what keys ask for.
    pub(crate) fn press(&mut self, press: Press) {
        self.finish_chord();
        self.waits = None;
        match press {
            Press::Stroke(stroke) => self.write(|simple, editor| simple.press(editor, stroke)),
            Press::Layer(layer) => self.simple.choose_layer(layer),
            Press::Wait(tool) => {
                self.refusal = None;
                self.waits = Some(tool);
            }
            Press::Escape if self.simple.caret().is_none() && self.simple.entry().is_none() => {
                self.pick_tool(Tool::Selection);
            }
            Press::Escape => self.write(|simple, editor| simple.press(editor, Stroke::Leave)),
        }
    }

    /// Takes the key that says what to write with the note, and what is on it in
    /// another tool.
    pub(crate) fn press_waiting(&mut self, ctx: &Context) {
        let Some(tool) = self.waits else {
            return;
        };
        let is_over = ctx.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Escape)
                || input.consume_key(Modifiers::NONE, Key::Backspace)
        });
        if is_over {
            self.waits = None;
            return;
        }
        let pressed = metatool::pressed(ctx, &mut self.held);
        self.held = None;
        let Some(press) = pressed.first() else {
            return;
        };
        self.stay();
        self.waits = None;
        let document = self.editor.document();
        // The note that was just written, or that is selected.
        let entry = self.simple.entry();
        let on = entry.and_then(|entry| Some(look_up(document, entry)?.0));
        let caret = self.simple.caret().map(|caret| caret.place);
        let is_signature = !matches!(tool, Tool::Articulation | Tool::Expression);
        let place = if is_signature {
            caret.or(on)
        } else {
            on.or(caret)
        };
        let Some(place) = place else {
            self.refusal = Some(Refusal::NotPossible);
            return;
        };
        let corner = Corner {
            staff: place.staff,
            measure: place.measure,
            at: place.at,
        };
        let meaning = match press {
            metatool::Press::Open => None,
            metatool::Press::Hold(key) | metatool::Press::Assign(key) => {
                let meaning = self.preferences.metatools.get(tool, *key);
                if meaning.is_none() {
                    self.refusal = Some(Refusal::NotPossible);
                    return;
                }
                meaning
            }
        };
        match (tool, meaning) {
            (Tool::Articulation, None) => {
                let entries = entry.into_iter().collect();
                self.open_on_note(on_note::Purpose::Write(entries), None);
            }
            (Tool::Expression, None) => self.express_at(corner),
            (_, None) => self.open_signature_at(tool, place),
            (_, Some(Meaning::OnNote(what))) => {
                self.put_on_notes(what, entry.into_iter().collect(), Placement::Auto);
            }
            (_, Some(Meaning::Expression(kind))) => self.express(kind.into(), vec![corner]),
            (_, Some(Meaning::Line(_))) => {}
            (_, Some(Meaning::Signature(signature))) => self.sign_at(&signature, place),
        }
    }

    /// Does what a click on the score asks for.
    pub(crate) fn click(&mut self, click: Touch) {
        let clicks = matches!(click.gesture, Gesture::Click | Gesture::DoubleClick);
        let Some(spot) = click.spot.filter(|_| clicks) else {
            return;
        };
        self.waits = None;
        self.finish_chord();
        let pages = self.shown();
        let document = self.editor.document();
        let hit = ink::hit(document, pages, spot);
        let selects = click.modifiers.command;
        if self.erases || selects {
            if let Some(hit) = hit {
                self.write(|simple, editor| {
                    if selects {
                        simple.select_at(editor, hit.entry, hit.note)
                    } else {
                        simple.erase(editor, hit.entry, hit.note)
                    }
                });
            }
            return;
        }
        let layer = self.simple.layer();
        if let Some(target) = ink::target(document, pages, spot) {
            let entry = ink::entry_above_or_below(document, pages, spot, layer);
            self.write(|simple, editor| {
                simple.click(editor, target.staff, target.measure, entry, target.line)
            });
        }
    }

    /// Writes what was played on a MIDI keyboard since the last time.
    pub(crate) fn write_played(&mut self, ctx: &Context, is_in_front: bool) {
        let Some(keyboards) = &mut self.keyboards else {
            return;
        };
        let (played, held) = (keyboards.take(), keyboards.held());
        let has_dialog = ctx.memory(|memory| memory.top_modal_layer().is_some());
        // Whoever plays along with the music does not want to change it.
        let is_playing = self.player.as_ref().is_some_and(Player::is_playing);
        let is_free = is_in_front && !has_dialog && !is_playing;
        self.speedy.held.clear();
        if is_free && self.is_speedy() {
            let is_pressed = |key: &Played| matches!(key.event, KeyEvent::Pressed { .. });
            self.speedy.uses_midi |= played.iter().any(is_pressed);
            if let Some(frame) = self.speedy.frame() {
                let (document, place) = (self.editor.document(), frame.place());
                let held = held.into_iter();
                let held = held.filter_map(|key| spell_at(document, place, key).ok());
                self.speedy.held = held.collect();
            }
        }
        let names_chords = self.names_chords();
        if !is_free || !(self.is_writing() || names_chords) {
            self.chords = Chords::default();
            return;
        }
        let now = Instant::now();
        for keys in self.chords.add(&played, now) {
            if names_chords {
                self.stay();
                self.name_played(&keys);
            } else {
                self.write_keys(&keys);
            }
        }
        if let Some(wait) = self.chords.wait(now) {
            ctx.request_repaint_after(wait);
        }
    }

    /// Writes the chord that could still grow, before something else happens.
    pub(crate) fn finish_chord(&mut self) {
        if let Some(keys) = self.chords.end() {
            self.write_keys(&keys);
        }
    }

    fn write_keys(&mut self, keys: &[u8]) {
        if self.names_chords() {
            return self.name_played(keys);
        }
        self.stay();
        self.write(|simple, editor| {
            let reaction = simple.play(editor, keys)?;
            // The keyboard was heard already.
            Ok(Reaction {
                heard: None,
                ..reaction
            })
        });
    }

    fn write(
        &mut self,
        write: impl FnOnce(&mut SimpleEntry, &mut Editor) -> Result<Reaction, Refusal>,
    ) {
        let result = write(&mut self.simple, &mut self.editor);
        self.react(result);
    }

    /// Shows and plays what came of writing.
    pub(crate) fn react(&mut self, result: Result<Reaction, Refusal>) {
        self.reveals = true;
        self.refusal = result.as_ref().err().copied();
        let Ok(reaction) = result else {
            return;
        };
        if let Some(changed) = reaction.changed {
            self.score_changed(changed);
        }
        let document = self.editor.document();
        let heard = reaction.heard.and_then(|entry| look_up(document, entry));
        if let Some((place, entry)) = heard
            && let Some(player) = &mut self.player
        {
            player.sound(document, place.staff, &entry.notes);
        }
    }

    pub(crate) fn undo(&mut self) {
        if let Some(changed) = self.editor.undo() {
            self.stepped(changed);
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(changed) = self.editor.redo() {
            self.stepped(changed);
        }
    }

    fn stepped(&mut self, changed: Changed) {
        self.simple.refresh(&self.editor);
        self.speedy.refresh(&self.editor);
        self.refusal = None;
        self.reveals = true;
        self.score_changed(changed);
        self.refresh_typing();
    }

    /// Notes that the pages no longer show the score as it is.
    pub(crate) fn score_changed(&mut self, changed: Changed) {
        if changed.is_unseen() {
            if let Some(player) = &mut self.player {
                player.mix_changed(self.editor.document());
            }
            return;
        }
        self.edited = Some(match self.edited.take() {
            Some(before) => before.and(changed),
            None => changed,
        });
        self.strips_are_old = true;
        self.marking.look_again();
        if let Some(player) = &mut self.player {
            player.score_changed(self.editor.document());
        }
    }

    /// Tells the score the name of its file, the day and the time, if a text
    /// shows them.
    pub(crate) fn look_around(&mut self) {
        if !self.editor.document().shows_surroundings() {
            return;
        }
        let new = surroundings(&self.text, (self.clock)(), self.file_name.as_deref());
        let is_new = self.editor.surround(new);
        if is_new {
            // The music stays as it is, so playback goes on.
            self.edited = Some(Changed::Everything);
            self.strips_are_old = true;
        }
    }

    /// Lays out what is about to be shown, if it was edited. The other view waits
    /// until someone looks at it.
    /// Lays out what changed since the last time.
    pub(crate) fn update_pages(&mut self) {
        if let Some(edited) = self.edited.take() {
            let document = self.editor.document();
            let changed = self.pages.update(document, self.layout, &edited);
            self.page_view.show_edited(&changed, self.pages.all().len());
        }
    }

    pub(crate) fn lay_out(&mut self) {
        self.keep_to_layout();
        let document = self.editor.document();
        let scroll = self.in_scroll_view();
        if scroll && self.strips_are_old {
            let new = document
                .layout(self.layout)
                .map_or_else(Vec::new, |layout| {
                    melodia_engrave::strips_of(document, layout)
                });
            let count = new.len();
            let is_other = |index: &usize| self.strips.get(*index) != new.get(*index);
            let changed: Vec<_> = (0..count).filter(is_other).collect();
            self.scroll_view.show_edited(&changed, count);
            self.strips = new;
            self.strips_are_old = false;
        } else if !scroll {
            self.update_pages();
        }
        if std::mem::take(&mut self.reveals) {
            let (document, pages) = (self.editor.document(), self.shown());
            let line = if self.is_writing() {
                let caret = self.simple.caret().map(|caret| caret.place);
                let entry = self.simple.entry();
                let place = caret.or_else(|| Some(look_up(document, entry?)?.0));
                place.and_then(|place| ink::line_at(document, pages, place))
            } else if self.is_speedy() {
                let frame = self.speedy.frame();
                frame.and_then(|frame| ink::line_at(document, pages, frame.place()))
            } else if self.typing.is_some() {
                self.typed_place()
            } else if self.is_text_tool() {
                self.written_place()
            } else if self.is_selecting() {
                let focus = self.selecting.focus();
                focus.and_then(|focus| {
                    let place = Place::new(focus.staff, focus.measure, focus.from);
                    ink::line_at(document, pages, place)
                })
            } else {
                None
            };
            if let Some(line) = line {
                self.canvas().reveal(line);
            }
        }
    }

    /// Goes on to something that ends the work on this score, or asks first if
    /// there is work to lose.
    pub(crate) fn leave_for(&mut self, ctx: &Context, next: Next) {
        if self.editor.has_unsaved_changes() {
            self.leaving = Some(Leaving {
                next,
                is_saving: false,
            });
        } else {
            self.go_on(ctx, next);
        }
    }

    fn go_on(&mut self, ctx: &Context, next: Next) {
        match next {
            Next::New => self.wizard.open(),
            Next::NewEmpty => {
                self.show_unnamed(ctx, LaidOut::new(Document::default(), Vec::new()));
            }
            Next::Show { name, path, score } => {
                self.show_score(*score);
                self.belongs_to(ctx, &name, path);
            }
            Next::Close => {
                self.may_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Shows a score that belongs to no file yet.
    pub(crate) fn show_unnamed(&mut self, ctx: &Context, score: LaidOut) {
        self.show_score(score);
        (self.file_name, self.path) = (None, None);
        ctx.send_viewport_cmd(ViewportCommand::Title(NAME.to_owned()));
    }

    /// Asks before the window closes on unsaved work.
    pub(crate) fn watch_closing(&mut self, ctx: &Context) {
        let closes = ctx.input(|input| input.viewport().close_requested());
        if closes && !self.may_close && self.editor.has_unsaved_changes() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.leave_for(ctx, Next::Close);
        }
    }

    /// Goes on once the score was saved, if someone wanted to.
    pub(crate) fn after_saving(&mut self, ctx: &Context, is_saved: bool) {
        let Some(leaving) = self.leaving.take_if(|leaving| leaving.is_saving) else {
            return;
        };
        if is_saved {
            // More may have been written meanwhile.
            self.leave_for(ctx, leaving.next);
        }
    }

    /// Someone who does something else after choosing to save does not leave.
    pub(crate) fn stay(&mut self) {
        self.leaving.take_if(|leaving| leaving.is_saving);
    }

    /// Shows the question about unsaved work.
    pub(crate) fn ask_about_leaving(&mut self, ctx: &Context) {
        if self
            .leaving
            .as_ref()
            .is_none_or(|leaving| leaving.is_saving)
        {
            return;
        }
        let pressed = dialog::modal(ctx, &self.text, "ask-save", |ui| {
            ui.set_width(400.0);
            ui.label(match &self.file_name {
                Some(name) => {
                    let mut values = FluentArgs::new();
                    values.set("name", name.as_str());
                    self.text.get_with("ask-save", &values)
                }
                None => self.text.get("ask-save-new"),
            });
            ui.separator();
            let all = [Button::Cancel, Button::Discard, Button::Save];
            dialog::row(ui, |ui| dialog::buttons(ui, &self.text, &all))
        });
        match pressed {
            Some(Button::Cancel) => self.leaving = None,
            Some(Button::Discard) => {
                if let Some(leaving) = self.leaving.take() {
                    self.go_on(ctx, leaving.next);
                }
            }
            // Enter counts as OK.
            Some(_) => {
                if let Some(leaving) = &mut self.leaving {
                    leaving.is_saving = true;
                }
                self.save_score();
            }
            None => {}
        }
    }

    /// What to tell someone whose key or click did nothing.
    pub(crate) fn refusal(&self) -> Option<&'static str> {
        if self.is_no_chord() {
            return Some("refusal-no-chord");
        }
        if self.has_no_words() {
            return Some("refusal-no-words");
        }
        Some(match self.refusal? {
            Refusal::Gone => "refusal-gone",
            Refusal::TooLong => "refusal-too-long",
            Refusal::OutOfRange => "refusal-out-of-range",
            Refusal::NotPossible => "refusal-not-possible",
            Refusal::NothingToDo => return None,
        })
    }
}

fn alteration(modifier: Modifier) -> Option<Alteration> {
    match modifier {
        Modifier::Sharp => Some(Alteration::SHARP),
        Modifier::Flat => Some(Alteration::FLAT),
        Modifier::Natural => Some(Alteration::NATURAL),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_reads_as_in_its_language() {
        let now = Moment {
            year: 2027,
            month: 2,
            day: 1,
            hour: 8,
            minute: 5,
        };
        for (language, date) in [("en", "February 1, 2027"), ("fr", "1er février 2027")] {
            let text = Text::new(&[language.to_owned()]);
            let own = surroundings(&text, now, Some("Elegy.v2.melodia"));
            assert_eq!(own.date, date);
            assert_eq!(
                (own.time.as_str(), own.file_name.as_str()),
                ("08:05", "Elegy.v2")
            );
        }
    }
}

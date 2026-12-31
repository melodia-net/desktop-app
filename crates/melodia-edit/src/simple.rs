//! Simple Entry: what Finale's keys and clicks mean, one note after another.

use std::collections::HashMap;

use melodia_model::{
    AccidentalDisplay, Alteration, Beam, Document, Duration, EntryId, Fraction, Grace, MeasureId,
    Note, NoteId, NoteValue, Pitch, StaffId, StemDirection, Step, Tie, Tuplet, timed,
};

use crate::find::{self, Slot};
use crate::nodes::Group;
use crate::{
    Changed, Command, Editor, EntryEdit, NewEntry, NoteEdit, Place, Refusal, State, pitch_at,
    spell_at,
};

/// Something that a key, a menu or a MIDI keyboard asks for.
///
/// "The note" is the one that is selected. Right after a note was entered, it
/// is that one, so that it can still be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    /// Enters the nearest note of this name. Without the caret, changes the
    /// note to it.
    Letter(Step),
    /// Adds the nearest note of this name to the chord.
    AddLetter(Step),
    /// Enters the caret's note. Without the caret, brings it to the note.
    Enter,
    /// Adds the caret's note to the chord.
    AddCaret,
    /// Enters a rest.
    Rest,
    /// Chooses the length of what comes next.
    Length(NoteValue),
    /// Enters a rest of a length of its own.
    RestOf(NoteValue),
    /// Changes the length of the note.
    ChangeLength(NoteValue),
    /// Adds a dot.
    Dot,
    /// Adds a note this many lines and spaces above, or below when negative.
    Interval(i32),
    /// Gives the note an accidental.
    Accidental(Alteration),
    /// Raises or lowers the note by semitones, on its line.
    Semitones(i8),
    /// Shows a courtesy accidental, or hides it again.
    Courtesy,
    /// Puts the accidental in parentheses, or takes them off.
    Parentheses,
    /// Spells the note as its neighbour.
    Respell,
    /// Moves the caret up by lines and spaces. Without it, moves the note.
    Move(i32),
    /// Moves the note, and the caret with it.
    MoveNote(i32),
    /// Goes to the entry before.
    Previous,
    /// Goes to the next entry.
    Next,
    /// Goes to the measure before.
    PreviousMeasure,
    /// Goes to the next measure.
    NextMeasure,
    /// Goes to the next note up in the chord, then to the staff above.
    Above,
    /// Goes to the next note down in the chord, then to the staff below.
    Below,
    /// Ties the note to the next one, or not any more.
    Tie,
    /// Ties the note to the one before it, or not any more.
    TieBack,
    /// Makes the note the first of a triplet.
    Tuplet,
    /// Makes it a grace note, then a slashed one, then an ordinary one again.
    Grace,
    /// Turns the note into a rest, or a rest into the caret's note.
    ToggleRest,
    /// Turns the stem around.
    FlipStem,
    /// Lets the stem go where it goes by itself.
    AutoStem,
    /// Breaks the beam before the note, or joins it.
    Beam,
    /// Beams by the time signature.
    AutoBeam,
    /// Hides the note or shows it again.
    Hide,
    /// Takes the note out.
    Delete,
    /// Lets go of the note and the caret.
    Leave,
}

/// Where the next note goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caret {
    /// Its place in the music.
    pub place: Place,
    /// The line or space that it is on, as it is read. See [`pitch_at`].
    pub line: i32,
}

/// What the next entries get besides their length, until it is switched off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// Dots.
    pub dots: u8,
    /// An accidental in place of the key's.
    pub accidental: Option<Alteration>,
    /// A tie to the note after it.
    pub tie: bool,
    /// Starts a triplet.
    pub tuplet: bool,
    /// Makes it a grace note.
    pub grace: Option<Grace>,
    /// Makes it a rest.
    pub rest: bool,
}

/// What came of a stroke or a click.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reaction {
    /// What looks different now, if the score was changed.
    pub changed: Option<Changed>,
    /// An entry to play, because it is new or sounds different.
    pub heard: Option<EntryId>,
}

/// Where someone is while they write with Simple Entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Spot {
    caret: Option<Caret>,
    entry: Option<EntryId>,
    note: Option<NoteId>,
}

/// Someone writing with Simple Entry.
#[derive(Debug)]
pub struct SimpleEntry {
    /// The length of the next entry.
    pub value: NoteValue,
    /// What the next entry gets besides.
    pub extras: Extras,
    spot: Spot,
    /// The layer to write in, from 0 to 3.
    layer: usize,
    /// Where someone was after each step, to go back there with undo.
    spots: HashMap<State, Spot>,
    /// The voice that was changed last. It gets its rests once someone goes on
    /// to another measure.
    open: Option<Place>,
}

impl Default for SimpleEntry {
    fn default() -> Self {
        Self {
            value: NoteValue::Quarter,
            extras: Extras::default(),
            spot: Spot::default(),
            layer: 0,
            spots: HashMap::new(),
            open: None,
        }
    }
}

/// The middle line of a treble staff, for a caret that has been nowhere yet.
const MIDDLE: i32 = 4;

impl SimpleEntry {
    /// The caret, unless a note is selected without it.
    #[must_use]
    pub const fn caret(&self) -> Option<Caret> {
        self.spot.caret
    }

    /// The entry that was entered or selected last.
    #[must_use]
    pub const fn entry(&self) -> Option<EntryId> {
        self.spot.entry
    }

    /// The note in that entry that strokes change. A rest has none.
    #[must_use]
    pub const fn note(&self) -> Option<NoteId> {
        self.spot.note
    }

    /// The layer to write in, from 0 to 3.
    #[must_use]
    pub const fn layer(&self) -> usize {
        self.layer
    }

    /// Writes in another layer, at the same moment.
    pub fn choose_layer(&mut self, layer: usize) {
        self.layer = layer.min(melodia_model::LAYERS - 1);
        if let Some(caret) = &mut self.spot.caret {
            caret.place.layer = self.layer;
            self.spot.entry = None;
            self.spot.note = None;
        }
    }

    /// Brings the caret back to where it was, or to the start of the score.
    pub fn start(&mut self, editor: &Editor) {
        self.refresh(editor);
        if self.spot != Spot::default() {
            return;
        }
        let document = editor.document();
        let first = document
            .pieces
            .first()
            .and_then(|piece| Some((piece.staves.first()?.id, piece.measures.first()?.id)));
        if let Some((staff, measure)) = first {
            self.put_caret(document, staff, measure, Fraction::ZERO);
        }
    }

    /// Moves the caret to another staff, at the start of the same measure.
    pub fn go_to_staff(&mut self, editor: &Editor, staff: StaffId) {
        if let Some(caret) = self.spot.caret {
            let measure = caret.place.measure;
            self.put_caret(editor.document(), staff, measure, Fraction::ZERO);
        }
    }

    /// Puts the caret at a moment, on the middle line.
    fn put_caret(&mut self, document: &Document, staff: StaffId, measure: MeasureId, at: Fraction) {
        let place = Place {
            layer: self.layer,
            ..Place::new(staff, measure, at)
        };
        let line = find::measure(document, measure).map_or(0, |(piece, index)| {
            document.pieces[piece]
                .clef_at(staff, index, at)
                .bottom_line()
        });
        let line = line + MIDDLE;
        self.spot = Spot {
            caret: Some(Caret { place, line }),
            ..Spot::default()
        };
    }

    /// Forgets the score, but not the length and the layer that are chosen.
    pub fn forget(&mut self) {
        self.spot = Spot::default();
        self.spots.clear();
        self.open = None;
    }

    /// Finds back where someone was after undo, redo or a change by another
    /// tool.
    pub fn refresh(&mut self, editor: &Editor) {
        if let Some(spot) = self.spots.get(&editor.state()) {
            self.spot = *spot;
        }
        let document = editor.document();
        let place_is_gone = |caret: &Caret| {
            let found = find::measure(document, caret.place.measure);
            // A new time signature can make a measure shorter.
            found.map_or(true, |(piece, index)| {
                caret.place.at > document.pieces[piece].measure_length(index)
            })
        };
        if self.spot.caret.as_ref().is_some_and(place_is_gone) {
            self.spot.caret = None;
        }
        let entry = self
            .spot
            .entry
            .and_then(|id| find::entry(document, id).ok());
        let Some((slot, index)) = entry else {
            self.spot.entry = None;
            self.spot.note = None;
            return;
        };
        let notes = &slot.entries(document).1[index].notes;
        if !notes.iter().any(|note| Some(note.id) == self.spot.note) {
            self.spot.note = notes.last().map(|note| note.id);
        }
    }

    /// Fills the measure that someone wrote in with rests, as when they choose
    /// another tool.
    pub fn finish(&mut self, editor: &mut Editor) -> Option<Changed> {
        let place = self.open.take()?;
        let done = editor.run(&Command::FillWithRests(vec![place])).ok()?;
        self.remember(editor);
        Some(done.changed)
    }

    /// Does what a stroke asks for.
    ///
    /// # Errors
    /// Says why nothing was changed.
    pub fn press(&mut self, editor: &mut Editor, stroke: Stroke) -> Result<Reaction, Refusal> {
        self.spots.insert(editor.state(), self.spot);
        let mut reaction = self.react(editor, stroke)?;
        self.leave_measure(editor, &mut reaction);
        self.remember(editor);
        Ok(reaction)
    }

    /// Enters what was played on a MIDI keyboard at the caret, as one chord. The
    /// keys are heard pitches, numbered as in MIDI, and the key signature
    /// decides how to write them.
    ///
    /// # Errors
    /// Says why nothing was changed.
    pub fn play(&mut self, editor: &mut Editor, keys: &[u8]) -> Result<Reaction, Refusal> {
        self.spots.insert(editor.state(), self.spot);
        let mut reaction = self.enter_keys(editor, keys)?;
        self.leave_measure(editor, &mut reaction);
        self.remember(editor);
        Ok(reaction)
    }

    fn remember(&mut self, editor: &Editor) {
        self.spots.insert(editor.state(), self.spot);
    }

    /// Fills the last measure with rests if this is another one.
    fn leave_measure(&mut self, editor: &mut Editor, reaction: &mut Reaction) {
        let document = editor.document();
        let entry = self
            .spot
            .entry
            .and_then(|id| find::place_of(document, id).ok());
        let here = self.spot.caret.map(|caret| caret.place).or(entry);
        if let Some(open) = self.open
            && here.is_none_or(|here| !is_same_voice(open, here))
        {
            let filled = self.finish(editor);
            reaction.changed = both(reaction.changed.take(), filled);
        }
    }

    fn react(&mut self, editor: &mut Editor, stroke: Stroke) -> Result<Reaction, Refusal> {
        match stroke {
            Stroke::Letter(step) => {
                if let Some(caret) = self.spot.caret {
                    self.enter(editor, nearest(caret.line, step))
                } else {
                    let line = nearest(self.line(editor)?, step);
                    self.change_line(editor, line)
                }
            }
            Stroke::AddLetter(step) => {
                let line = nearest(self.line(editor)?, step);
                self.add(editor, line)
            }
            Stroke::Enter => {
                if let Some(caret) = self.spot.caret {
                    return self.enter(editor, caret.line);
                }
                let id = self.selected()?;
                let place = find::place_of(editor.document(), id)?;
                let line = self.line(editor).ok();
                self.put_caret(editor.document(), place.staff, place.measure, place.at);
                if let Some(caret) = &mut self.spot.caret {
                    caret.place = place;
                    caret.line = line.unwrap_or(caret.line);
                }
                Ok(Reaction::default())
            }
            Stroke::AddCaret => {
                let caret = self.spot.caret.ok_or(Refusal::NotPossible)?;
                self.add(editor, caret.line)
            }
            Stroke::Rest => self.enter_rest(editor, Duration::dotted(self.value, self.extras.dots)),
            Stroke::RestOf(value) => self.enter_rest(editor, value.into()),
            Stroke::Length(value) => {
                self.value = value;
                self.extras.dots = 0;
                Ok(Reaction::default())
            }
            Stroke::ChangeLength(value) => {
                self.edit_entry(editor, EntryEdit::Duration(value.into()))
            }
            Stroke::Move(steps) => {
                if let Some(caret) = &mut self.spot.caret {
                    caret.line = (caret.line + steps).clamp(0, 70);
                    return Ok(Reaction::default());
                }
                self.move_note(editor, steps)
            }
            Stroke::MoveNote(steps) => self.move_note(editor, steps),
            Stroke::Interval(steps) => {
                let line = self.line(editor)? + steps;
                self.add(editor, line)
            }
            Stroke::Tuplet => {
                let Some(entry) = self.spot.entry else {
                    self.extras.tuplet = !self.extras.tuplet;
                    return Ok(Reaction::default());
                };
                let tuplet = triplet(self.current(editor)?.duration.value);
                self.run_and_follow(editor, &Command::StartTuplet { entry, tuplet })
            }
            Stroke::Delete => self.delete(editor),
            Stroke::Leave => {
                self.spot = Spot::default();
                Ok(Reaction::default())
            }
            Stroke::Previous
            | Stroke::Next
            | Stroke::PreviousMeasure
            | Stroke::NextMeasure
            | Stroke::Above
            | Stroke::Below => self.walk(editor, stroke),
            _ => self.decorate(editor, stroke),
        }
    }

    /// Strokes that change what a note looks like or is tied to.
    fn decorate(&mut self, editor: &mut Editor, stroke: Stroke) -> Result<Reaction, Refusal> {
        let Some(_) = self.spot.entry else {
            return self.choose(stroke);
        };
        let entry = self.current(editor)?.clone();
        let note = |id| entry.notes.iter().find(|note: &&Note| Some(note.id) == id);
        let note = note(self.spot.note);
        let shown = |wanted: AccidentalDisplay| {
            let is_on = note.is_some_and(|note| note.accidental == wanted);
            NoteEdit::Accidental(if is_on {
                AccidentalDisplay::Auto
            } else {
                wanted
            })
        };
        match stroke {
            Stroke::Dot => {
                let duration = Duration {
                    dots: entry.duration.dots + 1,
                    ..entry.duration
                };
                self.edit_entry(editor, EntryEdit::Duration(duration))
            }
            Stroke::Accidental(alteration) => {
                self.edit_note(editor, NoteEdit::Alteration(alteration))
            }
            Stroke::Semitones(by) => self.edit_note(editor, NoteEdit::Semitones(by)),
            Stroke::Respell => self.edit_note(editor, NoteEdit::Respell),
            Stroke::Courtesy => self.edit_note(editor, shown(AccidentalDisplay::Shown)),
            Stroke::Parentheses => self.edit_note(editor, shown(AccidentalDisplay::Parenthesised)),
            Stroke::Tie => {
                let is_tied = note.ok_or(Refusal::NotPossible)?.tie.is_some();
                let tie = (!is_tied).then(Tie::default);
                self.tie(editor, &entry.notes, tie)
            }
            Stroke::TieBack => self.tie_back(editor, &entry.notes),
            Stroke::Grace => {
                let next = match entry.grace {
                    None => Some(Grace { slashed: false }),
                    Some(Grace { slashed: false }) => Some(Grace { slashed: true }),
                    Some(_) => None,
                };
                self.edit_entry(editor, EntryEdit::Grace(next))
            }
            Stroke::ToggleRest if entry.is_rest() => {
                let line = self.line(editor)?;
                self.add(editor, line)
            }
            Stroke::ToggleRest => self.edit_entry(editor, EntryEdit::Rest),
            Stroke::FlipStem => {
                let flipped = match entry.stem {
                    StemDirection::Up => StemDirection::Down,
                    StemDirection::Down => StemDirection::Up,
                    _ if self.points_down(editor)? => StemDirection::Up,
                    _ => StemDirection::Down,
                };
                self.edit_entry(editor, EntryEdit::Stem(flipped))
            }
            Stroke::AutoStem => self.edit_entry(editor, EntryEdit::Stem(StemDirection::Auto)),
            Stroke::Beam => {
                let next = match entry.beam {
                    Beam::Auto | Beam::Join | Beam::Partial(_) => Beam::Break,
                    Beam::Break => Beam::Join,
                };
                self.edit_entry(editor, EntryEdit::Beam(next))
            }
            Stroke::AutoBeam => self.edit_entry(editor, EntryEdit::Beam(Beam::Auto)),
            Stroke::Hide => self.edit_entry(editor, EntryEdit::Hidden(!entry.hidden)),
            _ => Err(Refusal::NotPossible),
        }
    }

    /// Without a note, some strokes choose what the next one gets.
    fn choose(&mut self, stroke: Stroke) -> Result<Reaction, Refusal> {
        let extras = &mut self.extras;
        match stroke {
            Stroke::Dot => extras.dots = (extras.dots + 1) % 4,
            Stroke::Accidental(new) => {
                extras.accidental = (extras.accidental != Some(new)).then_some(new);
            }
            Stroke::Tie => extras.tie = !extras.tie,
            Stroke::Grace => {
                extras.grace = match extras.grace {
                    None => Some(Grace { slashed: false }),
                    Some(Grace { slashed: false }) => Some(Grace { slashed: true }),
                    Some(_) => None,
                };
            }
            _ => return Err(Refusal::NotPossible),
        }
        Ok(Reaction::default())
    }

    fn selected(&self) -> Result<EntryId, Refusal> {
        self.spot.entry.ok_or(Refusal::NotPossible)
    }

    fn current<'a>(&self, editor: &'a Editor) -> Result<&'a melodia_model::Entry, Refusal> {
        let (slot, index) = find::entry(editor.document(), self.selected()?)?;
        Ok(&slot.entries(editor.document()).1[index])
    }

    /// The line that the note is on. For a rest, the caret's or the middle one.
    fn line(&self, editor: &Editor) -> Result<i32, Refusal> {
        let document = editor.document();
        if let Some(note) = self.spot.note {
            return line_of(document, note);
        }
        if let Some(caret) = self.spot.caret {
            return Ok(caret.line);
        }
        let place = find::place_of(document, self.selected()?)?;
        let (piece, index) = find::measure(document, place.measure)?;
        let clef = document.pieces[piece].clef_at(place.staff, index, place.at);
        Ok(clef.bottom_line() + MIDDLE)
    }

    fn enter(&mut self, editor: &mut Editor, line: i32) -> Result<Reaction, Refusal> {
        let caret = self.spot.caret.ok_or(Refusal::NotPossible)?;
        self.write(editor, caret.place, line)
    }

    /// Writes a note, with everything that is chosen.
    fn write(&mut self, editor: &mut Editor, place: Place, line: i32) -> Result<Reaction, Refusal> {
        let extras = self.extras;
        let mut pitch = pitch_at(editor.document(), place, line).ok_or(Refusal::OutOfRange)?;
        if let Some(alteration) = extras.accidental {
            pitch = altered(editor.document(), place, pitch, alteration)?;
        }
        let duration = Duration::dotted(self.value, extras.dots);
        let mut entry = NewEntry::notes(duration, &[pitch]);
        entry.tie = extras.tie;
        entry.grace = extras.grace;
        self.write_entry(editor, place, entry, Some(line))
    }

    fn enter_keys(&mut self, editor: &mut Editor, keys: &[u8]) -> Result<Reaction, Refusal> {
        let place = self.spot.caret.ok_or(Refusal::NotPossible)?.place;
        let duration = Duration::dotted(self.value, self.extras.dots);
        if self.extras.rest {
            return self.enter_rest(editor, duration);
        }
        let mut keys = keys.to_vec();
        keys.sort_unstable();
        let pitches = keys.into_iter();
        let pitches = pitches.map(|key| spell_at(editor.document(), place, key));
        let pitches = pitches.collect::<Result<Vec<Pitch>, Refusal>>()?;
        if pitches.is_empty() {
            return Err(Refusal::NothingToDo);
        }
        let mut entry = NewEntry::notes(duration, &pitches);
        entry.tie = self.extras.tie;
        entry.grace = self.extras.grace;
        let reaction = self.write_entry(editor, place, entry, None)?;
        // The letters go on from the top note.
        let highest = self.current(editor)?.notes.last().map(|note| note.id);
        self.spot.note = highest.or(self.spot.note);
        let line = self.line(editor)?;
        if let Some(caret) = &mut self.spot.caret {
            caret.line = line;
        }
        Ok(reaction)
    }

    fn enter_rest(&mut self, editor: &mut Editor, duration: Duration) -> Result<Reaction, Refusal> {
        let caret = self.spot.caret.ok_or(Refusal::NotPossible)?;
        self.write_entry(editor, caret.place, NewEntry::rest(duration), None)
    }

    fn write_entry(
        &mut self,
        editor: &mut Editor,
        place: Place,
        entry: NewEntry,
        line: Option<i32>,
    ) -> Result<Reaction, Refusal> {
        // The notes after the first one go inside.
        let command = if self.extras.tuplet && !is_in_tuplet(editor.document(), place)? {
            Command::EnterTuplet {
                place,
                tuplet: triplet(entry.duration.value),
                entry,
            }
        } else {
            Command::Enter { place, entry }
        };
        let done = editor.run(&command)?;
        let line = line
            .or(self.spot.caret.map(|caret| caret.line))
            .unwrap_or_default();
        self.spot = Spot {
            caret: Some(Caret { place, line }),
            entry: done.entry,
            note: done.note,
        };
        self.open = Some(place);
        let changed = self.advance(editor, done.changed)?;
        Ok(Reaction {
            changed: Some(changed),
            heard: done.note.and(done.entry),
        })
    }

    /// Puts the caret right after the entry. A piece grows when it reaches the
    /// end.
    fn advance(&mut self, editor: &mut Editor, changed: Changed) -> Result<Changed, Refusal> {
        let id = self.selected()?;
        let Some(caret) = &mut self.spot.caret else {
            return Ok(changed);
        };
        let (place, is_last) = after(editor.document(), id)?;
        if !is_last {
            caret.place = place;
            return Ok(changed);
        }
        let measure = place.measure;
        let more = Command::AddMeasures {
            piece_of: measure,
            count: 1,
        };
        let added = editor.add_to_last(&more)?;
        caret.place = after(editor.document(), id)?.0;
        Ok(both(Some(changed), Some(added.changed)).unwrap_or(Changed::Everything))
    }

    fn run(&mut self, editor: &mut Editor, command: &Command) -> Result<Reaction, Refusal> {
        let done = editor.run(command)?;
        if done.note.is_some() {
            self.spot.note = done.note;
        }
        if let Some(entry) = self.spot.entry {
            self.open = find::place_of(editor.document(), entry).ok().or(self.open);
        }
        Ok(Reaction {
            changed: Some(done.changed),
            heard: None,
        })
    }

    /// Runs a command that changes how long the entry is.
    fn run_and_follow(
        &mut self,
        editor: &mut Editor,
        command: &Command,
    ) -> Result<Reaction, Refusal> {
        let mut reaction = self.run(editor, command)?;
        if self.spot.caret.is_some()
            && let Some(changed) = reaction.changed.take()
        {
            reaction.changed = Some(self.advance(editor, changed)?);
        }
        Ok(reaction)
    }

    fn edit_entry(&mut self, editor: &mut Editor, edit: EntryEdit) -> Result<Reaction, Refusal> {
        let entries = vec![self.selected()?];
        let kept = self.spot.note;
        let command = Command::EditEntries { entries, edit };
        let reaction = self.run_and_follow(editor, &command)?;
        self.spot.note = if edit == EntryEdit::Rest { None } else { kept };
        Ok(reaction)
    }

    fn edit_note(&mut self, editor: &mut Editor, edit: NoteEdit) -> Result<Reaction, Refusal> {
        let notes = vec![self.spot.note.ok_or(Refusal::NotPossible)?];
        let reaction = self.run(editor, &Command::EditNotes { notes, edit })?;
        let is_heard = !matches!(edit, NoteEdit::Accidental(_) | NoteEdit::Tie(_));
        Ok(Reaction {
            heard: self.spot.entry.filter(|_| is_heard),
            ..reaction
        })
    }

    fn move_note(&mut self, editor: &mut Editor, steps: i32) -> Result<Reaction, Refusal> {
        let edit = match i8::try_from(steps / 7) {
            Ok(octaves) if steps % 7 == 0 => NoteEdit::Octaves(octaves),
            _ => NoteEdit::Steps(steps),
        };
        let reaction = self.edit_note(editor, edit)?;
        let line = self.line(editor)?;
        if let Some(caret) = &mut self.spot.caret {
            caret.line = line;
        }
        Ok(reaction)
    }

    fn change_line(&mut self, editor: &mut Editor, line: i32) -> Result<Reaction, Refusal> {
        let steps = line - self.line(editor)?;
        self.edit_note(editor, NoteEdit::Steps(steps))
    }

    /// Adds a note to the entry. It can then be changed itself.
    fn add(&mut self, editor: &mut Editor, line: i32) -> Result<Reaction, Refusal> {
        let entry = self.selected()?;
        let place = find::place_of(editor.document(), entry)?;
        let pitch = pitch_at(editor.document(), place, line).ok_or(Refusal::OutOfRange)?;
        let pitches = vec![pitch];
        let reaction = self.run(editor, &Command::AddNotes { entry, pitches })?;
        Ok(Reaction {
            heard: Some(entry),
            ..reaction
        })
    }

    /// Ties one note, or the whole chord right after it was entered.
    fn tie(
        &mut self,
        editor: &mut Editor,
        chord: &[Note],
        tie: Option<Tie>,
    ) -> Result<Reaction, Refusal> {
        let is_new = self.spot.caret.is_some();
        let chosen = |note: &&Note| is_new || Some(note.id) == self.spot.note;
        let notes = chord.iter().filter(chosen).map(|note| note.id).collect();
        let edit = NoteEdit::Tie(tie);
        self.keep_note(editor, &Command::EditNotes { notes, edit })
    }

    fn tie_back(&mut self, editor: &mut Editor, chord: &[Note]) -> Result<Reaction, Refusal> {
        let document = editor.document();
        let before = step(document, self.selected()?, false)?.ok_or(Refusal::NotPossible)?;
        let (slot, index) = find::entry(document, before)?;
        let is_new = self.spot.caret.is_some();
        let pitches: Vec<_> = chord
            .iter()
            .filter(|note| is_new || Some(note.id) == self.spot.note)
            .map(|note| note.pitch)
            .collect();
        let same = slot.entries(document).1[index].notes.iter();
        let same: Vec<_> = same.filter(|note| pitches.contains(&note.pitch)).collect();
        let is_tied = same.first().ok_or(Refusal::NotPossible)?.tie.is_some();
        let edit = NoteEdit::Tie((!is_tied).then(Tie::default));
        let notes = same.into_iter().map(|note| note.id).collect();
        self.keep_note(editor, &Command::EditNotes { notes, edit })
    }

    /// Runs a command that is also about other notes.
    fn keep_note(&mut self, editor: &mut Editor, command: &Command) -> Result<Reaction, Refusal> {
        let kept = self.spot.note;
        let reaction = self.run(editor, command)?;
        self.spot.note = kept;
        Ok(reaction)
    }

    /// Takes out the note, or the entry if it is the only one.
    fn delete(&mut self, editor: &mut Editor) -> Result<Reaction, Refusal> {
        let document = editor.document();
        let id = self.selected()?;
        let entry = self.current(editor)?;
        let is_chord = entry.notes.len() > 1;
        if let Some(note) = self.spot.note.filter(|_| is_chord) {
            let reaction = self.run(editor, &Command::DeleteNotes(vec![note]))?;
            self.refresh_note(editor);
            return Ok(reaction);
        }
        let place = find::place_of(document, id)?;
        let (before, next) = (step(document, id, false)?, step(document, id, true)?);
        let line = self.line(editor)?;
        let done = editor.run(&Command::Delete(vec![id]))?;
        self.open = Some(place);
        // What follows moves here. At the end, the caret waits for a new note.
        let document = editor.document();
        let still_there = |id: &EntryId| find::entry(document, *id).is_ok();
        let is_here = |id: &EntryId| {
            still_there(id) && find::place_of(document, *id).is_ok_and(|other| other == place)
        };
        let next = next.filter(is_here);
        let had_caret = self.spot.caret.is_some();
        self.spot = Spot::default();
        if next.is_none() || had_caret {
            self.spot.caret = Some(Caret { place, line });
            self.spot.entry = before.filter(still_there).filter(|_| had_caret);
        } else {
            self.spot.entry = next;
        }
        self.refresh_note(editor);
        Ok(Reaction {
            changed: Some(done.changed),
            heard: None,
        })
    }

    fn refresh_note(&mut self, editor: &Editor) {
        let notes = self.current(editor).map(|entry| entry.notes.as_slice());
        self.spot.note = notes.ok().and_then(|notes| Some(notes.last()?.id));
    }

    /// Whether the stem goes down by itself, seen from the note alone.
    fn points_down(&self, editor: &Editor) -> Result<bool, Refusal> {
        let document = editor.document();
        let place = find::place_of(document, self.selected()?)?;
        let (piece, index) = find::measure(document, place.measure)?;
        let clef = document.pieces[piece].clef_at(place.staff, index, place.at);
        let middle = clef.bottom_line() + MIDDLE;
        let lines = self.current(editor)?.notes.iter();
        let lines: Vec<_> = lines
            .filter_map(|note| line_of(document, note.id).ok())
            .map(|line| line - middle)
            .collect();
        let (low, high) = (lines.iter().min(), lines.iter().max());
        Ok(low.zip(high).is_some_and(|(low, high)| low + high >= 0))
    }

    /// Goes to another entry, measure, note or staff.
    fn walk(&mut self, editor: &Editor, stroke: Stroke) -> Result<Reaction, Refusal> {
        let document = editor.document();
        match stroke {
            Stroke::Previous => {
                // The note that was just entered comes first.
                let target = match (self.spot.caret, self.spot.entry) {
                    (Some(_), Some(entry)) => Some(entry),
                    (Some(caret), None) => entry_before(document, caret.place)?,
                    (None, _) => step(document, self.selected()?, false)?,
                };
                self.select(document, target.ok_or(Refusal::NothingToDo)?)
            }
            Stroke::Next => {
                if let Some(caret) = self.spot.caret {
                    let target = entry_from(document, caret.place)?;
                    return self.select(document, target.ok_or(Refusal::NothingToDo)?);
                }
                let id = self.selected()?;
                if let Some(next) = step(document, id, true)? {
                    return self.select(document, next);
                }
                // After the last note, the caret waits.
                let line = self.line(editor)?;
                let (place, is_last) = after(document, id)?;
                if is_last {
                    return Err(Refusal::NothingToDo);
                }
                self.spot.caret = Some(Caret { place, line });
                Ok(Reaction::default())
            }
            Stroke::PreviousMeasure | Stroke::NextMeasure => {
                let forward = stroke == Stroke::NextMeasure;
                let here = self.place(document)?;
                let (piece, index) = find::measure(document, here.measure)?;
                let target = if forward {
                    Some(index + 1)
                } else if here.at > Fraction::ZERO {
                    Some(index)
                } else {
                    index.checked_sub(1)
                };
                let measures = &document.pieces[piece].measures;
                let measure = target
                    .and_then(|index| measures.get(index))
                    .ok_or(Refusal::NothingToDo)?;
                self.go_to(
                    document,
                    here.staff,
                    measure.id,
                    Fraction::ZERO,
                    here.second,
                )
            }
            _ => {
                let up = stroke == Stroke::Above;
                if self.spot.caret.is_none()
                    && let Some(note) = self.spot.note
                {
                    let notes = &self.current(editor)?.notes;
                    let index = notes.iter().position(|other| other.id == note);
                    let next = index.and_then(|index| {
                        let index = if up { index + 1 } else { index.checked_sub(1)? };
                        notes.get(index)
                    });
                    if let Some(next) = next {
                        self.spot.note = Some(next.id);
                        return Ok(Reaction::default());
                    }
                }
                let here = self.place(document)?;
                let (piece, _) = find::measure(document, here.measure)?;
                let staves = &document.pieces[piece].staves;
                let index = staves.iter().position(|staff| staff.id == here.staff);
                let staff = index
                    .and_then(|index| {
                        if up {
                            index.checked_sub(1)
                        } else {
                            Some(index + 1)
                        }
                    })
                    .and_then(|index| staves.get(index))
                    .ok_or(Refusal::NothingToDo)?;
                self.go_to(document, staff.id, here.measure, here.at, false)
            }
        }
    }

    fn place(&self, document: &Document) -> Result<Place, Refusal> {
        match self.spot.caret {
            Some(caret) => Ok(caret.place),
            None => find::place_of(document, self.selected()?),
        }
    }

    /// Goes to a moment on a staff, with the caret or with the selection.
    fn go_to(
        &mut self,
        document: &Document,
        staff: StaffId,
        measure: MeasureId,
        at: Fraction,
        second: bool,
    ) -> Result<Reaction, Refusal> {
        let place = Place {
            layer: self.layer,
            second,
            ..Place::new(staff, measure, at)
        };
        let had_caret = self.spot.caret.is_some();
        let found = entry_at(document, place)?;
        if let Some(entry) = found
            && !had_caret
        {
            return self.select(document, entry);
        }
        let at = match found {
            Some(entry) => find::place_of(document, entry)?.at,
            None => end_of_voice(document, place)?.min(at),
        };
        let old = self.spot.caret.map(|caret| caret.place.staff);
        let line = self.spot.caret.map(|caret| caret.line);
        self.put_caret(document, staff, measure, at);
        if let Some(caret) = &mut self.spot.caret {
            caret.place.second = second;
            // Another staff may have another clef.
            if old == Some(staff) {
                caret.line = line.unwrap_or(caret.line);
            }
        }
        Ok(Reaction::default())
    }

    /// Selects an entry. The caret goes away.
    fn select(&mut self, document: &Document, id: EntryId) -> Result<Reaction, Refusal> {
        let (slot, index) = find::entry(document, id)?;
        self.layer = slot.layer;
        let notes = &slot.entries(document).1[index].notes;
        self.spot = Spot {
            caret: None,
            entry: Some(id),
            note: notes.last().map(|note| note.id),
        };
        Ok(Reaction::default())
    }

    /// Selects an entry, or one note of it, that someone clicked on.
    ///
    /// # Errors
    /// Fails if it is no longer in the score.
    pub fn select_at(
        &mut self,
        editor: &mut Editor,
        entry: EntryId,
        note: Option<NoteId>,
    ) -> Result<Reaction, Refusal> {
        let mut reaction = self.select(editor.document(), entry)?;
        self.spot.note = note.or(self.spot.note);
        self.leave_measure(editor, &mut reaction);
        self.remember(editor);
        Ok(reaction)
    }

    /// Writes where someone clicked: on an entry, or after all entries of the
    /// voice in that measure.
    ///
    /// On a chord, a click adds a note. On a note, it changes its length. On a
    /// rest, it writes over it.
    ///
    /// # Errors
    /// Says why nothing was changed.
    pub fn click(
        &mut self,
        editor: &mut Editor,
        staff: StaffId,
        measure: MeasureId,
        entry: Option<EntryId>,
        line: i32,
    ) -> Result<Reaction, Refusal> {
        self.spots.insert(editor.state(), self.spot);
        let before = self.open;
        let mut reaction = self.write_at(editor, staff, measure, entry, line)?;
        if let Some(before) = before {
            // The measure that someone wrote in before gets its rests.
            let is_here_still = matches!(self.open, Some(open) if is_same_voice(open, before));
            let fill = Command::FillWithRests(vec![before]);
            if !is_here_still && let Ok(filled) = editor.add_to_last(&fill) {
                reaction.changed = both(reaction.changed.take(), Some(filled.changed));
            }
        }
        self.leave_measure(editor, &mut reaction);
        self.remember(editor);
        Ok(reaction)
    }

    fn write_at(
        &mut self,
        editor: &mut Editor,
        staff: StaffId,
        measure: MeasureId,
        entry: Option<EntryId>,
        line: i32,
    ) -> Result<Reaction, Refusal> {
        let document = editor.document();
        let duration = Duration::dotted(self.value, self.extras.dots);
        let on = match entry {
            None => None,
            Some(id) => {
                let (slot, index) = find::entry(document, id)?;
                let entry = &slot.entries(document).1[index];
                // Another layer is written in beside this one.
                (slot.layer == self.layer).then_some(entry)
            }
        };
        let place = match (on, entry) {
            (Some(entry), _) => find::place_of(document, entry.id)?,
            (None, Some(other)) => Place {
                layer: self.layer,
                second: false,
                ..find::place_of(document, other)?
            },
            (None, None) => {
                let place = Place {
                    layer: self.layer,
                    ..Place::new(staff, measure, Fraction::ZERO)
                };
                Place {
                    at: next_free(document, place)?,
                    ..place
                }
            }
        };
        if self.extras.rest {
            return self.write_entry(editor, place, NewEntry::rest(duration), Some(line));
        }
        let is_new = on.is_none_or(melodia_model::Entry::is_rest)
            || (self.extras.tuplet && !is_in_tuplet(document, place)?)
            || self.extras.grace.is_some();
        let Some(entry) = on.filter(|_| !is_new) else {
            return self.write(editor, place, line);
        };
        let id = entry.id;
        let mut commands = Vec::new();
        if entry.duration != duration {
            commands.push(Command::EditEntries {
                entries: vec![id],
                edit: EntryEdit::Duration(duration),
            });
        }
        let on_line = |note: &&Note| line_of(document, note.id) == Ok(line);
        if let Some(note) = entry.notes.iter().find(on_line) {
            if let Some(alteration) = self.extras.accidental {
                commands.push(Command::EditNotes {
                    notes: vec![note.id],
                    edit: NoteEdit::Alteration(alteration),
                });
            }
            if self.extras.tie {
                commands.push(Command::EditNotes {
                    notes: vec![note.id],
                    edit: NoteEdit::Tie(note.tie.is_none().then(Tie::default)),
                });
            }
        } else {
            let mut pitch = pitch_at(document, place, line).ok_or(Refusal::OutOfRange)?;
            if let Some(alteration) = self.extras.accidental {
                pitch = altered(document, place, pitch, alteration)?;
            }
            commands.push(Command::AddNotes {
                entry: id,
                pitches: vec![pitch],
            });
        }
        let done = editor.run_all(&commands)?;
        self.spot = Spot {
            caret: Some(Caret { place, line }),
            entry: Some(id),
            note: done.note,
        };
        self.open = Some(place);
        let changed = self.advance(editor, done.changed)?;
        Ok(Reaction {
            changed: Some(changed),
            heard: Some(id),
        })
    }

    /// Takes out the note or rest that someone clicked on with the eraser.
    ///
    /// # Errors
    /// Fails if it is no longer in the score.
    pub fn erase(
        &mut self,
        editor: &mut Editor,
        entry: EntryId,
        note: Option<NoteId>,
    ) -> Result<Reaction, Refusal> {
        self.spots.insert(editor.state(), self.spot);
        self.select(editor.document(), entry)?;
        self.spot.note = note.or(self.spot.note);
        let mut reaction = self.delete(editor)?;
        self.leave_measure(editor, &mut reaction);
        self.remember(editor);
        Ok(reaction)
    }
}

/// Does to an entry what a stroke says, without a caret.
pub(crate) fn decorate(
    editor: &mut Editor,
    entry: EntryId,
    note: Option<NoteId>,
    stroke: Stroke,
) -> Result<Reaction, Refusal> {
    let mut hand = SimpleEntry::default();
    hand.spot.entry = Some(entry);
    hand.spot.note = note;
    hand.decorate(editor, stroke)
}

fn is_same_voice(one: Place, other: Place) -> bool {
    (one.staff, one.measure, one.layer) == (other.staff, other.measure, other.layer)
}

fn triplet(unit: NoteValue) -> Tuplet {
    Tuplet::new(3, 2, unit)
}

/// Two changes as one.
pub(crate) fn both(one: Option<Changed>, other: Option<Changed>) -> Option<Changed> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.and(other)),
        (one, other) => one.or(other),
    }
}

/// The line or space that a note is read on, counted in steps from C0.
///
/// # Errors
/// Fails if the note is no longer in the score.
pub fn line_of(document: &Document, note: NoteId) -> Result<i32, Refusal> {
    let (slot, entry, note) = find::note(document, note)?;
    let place = find::place_of(document, entry)?;
    let piece = &document.pieces[slot.piece];
    let interval = find::written(document, piece, slot.measure, place);
    Ok(note.pitch.transposed(interval).diatonic())
}

/// The line of a note name that is no more than a fourth away.
fn nearest(line: i32, step: Step) -> i32 {
    let up = (step as i32 - line).rem_euclid(7);
    if up > 3 { line + up - 7 } else { line + up }
}

/// A pitch with another accidental in front of it, as it is read.
fn altered(
    document: &Document,
    place: Place,
    pitch: melodia_model::Pitch,
    alteration: Alteration,
) -> Result<melodia_model::Pitch, Refusal> {
    let (piece, index) = find::measure(document, place.measure)?;
    let interval = find::written(document, &document.pieces[piece], index, place);
    let written = pitch.transposed(interval);
    let written = melodia_model::Pitch {
        alteration,
        ..written
    };
    Ok(written.transposed(interval.inverted()))
}

/// The moment after an entry, in the next measure if this one is full, and
/// whether the piece ends there instead.
fn after(document: &Document, id: EntryId) -> Result<(Place, bool), Refusal> {
    let place = find::place_of(document, id)?;
    let (slot, index) = find::entry(document, id)?;
    let (start, entries) = slot.entries(document);
    let entry = timed(start, entries)[index];
    let at = entry.at + entry.length;
    let piece = &document.pieces[slot.piece];
    if at < piece.measure_length(slot.measure) {
        return Ok((Place { at, ..place }, false));
    }
    Ok(match piece.measures.get(slot.measure + 1) {
        Some(next) => {
            let next = Place {
                measure: next.id,
                at: Fraction::ZERO,
                second: false,
                ..place
            };
            (next, false)
        }
        None => (Place { at, ..place }, true),
    })
}

/// The first voice that a place is in.
fn voice(document: &Document, place: Place) -> Result<Slot, Refusal> {
    let (piece, measure) = find::measure(document, place.measure)?;
    Ok(Slot {
        piece,
        measure,
        staff: place.staff,
        layer: place.layer.min(melodia_model::LAYERS - 1),
        passage: None,
    })
}

/// When the entries of a voice end.
fn end_of_voice(document: &Document, place: Place) -> Result<Fraction, Refusal> {
    let (start, entries) = voice(document, place)?.entries(document);
    let timed = timed(start, entries);
    Ok(timed.last().map_or(start, |last| last.at + last.length))
}

/// Where a voice has room for more: after its entries or, in a full measure, at
/// the rests that it ends with.
fn next_free(document: &Document, place: Place) -> Result<Fraction, Refusal> {
    let end = end_of_voice(document, place)?;
    let (piece, index) = find::measure(document, place.measure)?;
    if end < document.pieces[piece].measure_length(index) {
        return Ok(end);
    }
    let (start, entries) = voice(document, place)?.entries(document);
    let timed = timed(start, entries);
    let rests = timed.iter().rev().take_while(|timed| timed.entry.is_rest());
    Ok(rests.last().map_or(end, |first| first.at))
}

fn is_in_tuplet(document: &Document, place: Place) -> Result<bool, Refusal> {
    let (start, entries) = voice(document, place)?.entries(document);
    Ok(Group::read(entries.to_vec()).is_in_tuplet(place.at - start))
}

/// The entry that sounds at a moment.
fn entry_at(document: &Document, place: Place) -> Result<Option<EntryId>, Refusal> {
    let (start, entries) = voice(document, place)?.entries(document);
    let timed = timed(start, entries);
    let covers = |timed: &&melodia_model::TimedEntry<'_>| {
        timed.at <= place.at && place.at < timed.at + timed.length
    };
    Ok(timed.iter().find(covers).map(|timed| timed.entry.id))
}

/// The entry before or after another one in its voice, in any measure.
fn step(document: &Document, id: EntryId, forward: bool) -> Result<Option<EntryId>, Refusal> {
    let (slot, index) = find::entry(document, id)?;
    let entries = slot.entries(document).1;
    let near = if forward {
        entries.get(index + 1)
    } else {
        index.checked_sub(1).and_then(|index| entries.get(index))
    };
    if let Some(near) = near {
        return Ok(Some(near.id));
    }
    let first = Slot {
        passage: None,
        ..slot
    };
    Ok(search(document, first, forward))
}

/// The nearest entry of a voice in the measures before or after one.
fn search(document: &Document, from: Slot, forward: bool) -> Option<EntryId> {
    let count = document.pieces[from.piece].measures.len();
    let entries = |measure| Slot { measure, ..from }.entries(document).1;
    if forward {
        let first = |measure| Some(entries(measure).first()?.id);
        (from.measure + 1..count).find_map(first)
    } else {
        let last = |measure| Some(entries(measure).last()?.id);
        (0..from.measure).rev().find_map(last)
    }
}

/// The last entry that starts before a moment.
fn entry_before(document: &Document, place: Place) -> Result<Option<EntryId>, Refusal> {
    let slot = voice(document, place)?;
    let (start, entries) = slot.entries(document);
    let timed = timed(start, entries);
    let here = timed.iter().rfind(|timed| timed.at < place.at);
    let here = here.map(|timed| timed.entry.id);
    Ok(here.or_else(|| search(document, slot, false)))
}

/// The first entry that starts at a moment or later.
fn entry_from(document: &Document, place: Place) -> Result<Option<EntryId>, Refusal> {
    let slot = voice(document, place)?;
    let (start, entries) = slot.entries(document);
    let timed = timed(start, entries);
    let here = timed.iter().find(|timed| timed.at >= place.at);
    let here = here.map(|timed| timed.entry.id);
    Ok(here.or_else(|| search(document, slot, true)))
}

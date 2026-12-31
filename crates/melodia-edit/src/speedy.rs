//! Speedy Entry: a frame around one measure, a bar that goes from entry to
//! entry, a crossbar for the pitch, and numbers for the lengths.

use std::collections::HashMap;

use melodia_model::{
    Document, Entry, EntryId, Fraction, Grace, LAYERS, MeasureId, NoteId, NoteValue, Pitch,
    StaffId, Step, Tie, Tuplet, timed,
};

use crate::find;
use crate::simple::{both, decorate};
use crate::{
    Command, Editor, EntryEdit, NewEntry, NoteEdit, Place, Reaction, Refusal, State, Stroke,
    line_of, pitch_at,
};

/// Something that a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedyStroke {
    /// Writes with this length after the last entry, or gives it to the entry at
    /// the bar.
    Length(NoteValue),
    /// The same with a rest.
    Rest(NoteValue),
    /// Moves the crossbar up by lines and spaces, or down when negative.
    Move(i32),
    /// Puts the crossbar on a note, so many octaves above the one from middle C.
    Pitch(Step, i32),
    /// Goes to the entry before.
    Previous,
    /// Goes to the next entry.
    Next,
    /// Goes to the first entry of the measure.
    First,
    /// Goes after the last entry of the measure.
    Last,
    /// Goes to the measure before.
    PreviousMeasure,
    /// Goes to the next measure.
    NextMeasure,
    /// Goes to the staff above.
    Above,
    /// Goes to the staff below.
    Below,
    /// Goes to the second voice of the layer, or back to the first.
    Voice,
    /// Goes to the next layer.
    Layer,
    /// Goes to a layer, counted from 0.
    ToLayer(usize),
    /// Lengths now push later entries along, or no longer.
    Insert,
    /// Makes what comes next a tuplet of so many notes.
    Tuplet(u16),
    /// Adds the crossbar's note to the chord, or turns a rest into it.
    AddNote,
    /// Takes the crossbar's note out of the chord. A single note becomes a rest.
    RemoveNote,
    /// Takes the entry out.
    Delete,
    /// Makes it a slashed grace note, or an ordinary note again.
    SlashedGrace,
    /// Leaves the frame, or opens it again where it was.
    Leave,
    /// Changes how the note looks, as in Simple Entry.
    Change(Stroke),
}

/// Where the frame, the bar and the crossbar are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The staff.
    pub staff: StaffId,
    /// The measure.
    pub measure: MeasureId,
    /// The layer, from 0 to 3.
    pub layer: usize,
    /// Whether it is the second voice.
    pub second: bool,
    /// The entry at the bar. Nothing after the last one.
    pub entry: Option<EntryId>,
    /// The moment at the bar.
    pub at: Fraction,
    /// The line or space of the crossbar, as it is read. See [`pitch_at`].
    pub line: i32,
    /// The entry that was just written, which can still be changed while the
    /// bar is after it.
    last: Option<EntryId>,
    /// Where a tuplet ends that is being filled. The rests in it give way.
    fills: Option<Fraction>,
}

impl Frame {
    /// The place in the music where the bar is.
    #[must_use]
    pub fn place(&self) -> Place {
        Place {
            layer: self.layer,
            second: self.second,
            ..Place::new(self.staff, self.measure, self.at)
        }
    }
}

/// Someone writing with Speedy Entry.
#[derive(Debug)]
pub struct SpeedyEntry {
    /// The keys that are held on a MIDI keyboard. A length writes them.
    pub held: Vec<Pitch>,
    /// Whether a length writes a rest while no MIDI key is held.
    pub uses_midi: bool,
    /// Whether the frame goes on to the next measure once one is full.
    pub jumps: bool,
    inserts: bool,
    frame: Option<Frame>,
    /// The frame that was left last.
    before: Option<Frame>,
    tuplet: Option<u16>,
    /// Where someone was after each step, to go back there with undo.
    frames: HashMap<State, Option<Frame>>,
    /// The voice that was changed last. It gets its rests once someone goes on
    /// to another measure.
    open: Option<Place>,
}

impl Default for SpeedyEntry {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            uses_midi: false,
            jumps: true,
            inserts: false,
            frame: None,
            before: None,
            tuplet: None,
            frames: HashMap::new(),
            open: None,
        }
    }
}

/// The middle line of a staff, counted from its bottom one.
const MIDDLE: i32 = 4;
/// Middle C, counted in steps from C0.
const MIDDLE_C: i32 = 28;

/// The entries of a voice in one measure.
fn row<'a>(document: &'a Document, frame: &Frame) -> Vec<(Fraction, Fraction, &'a Entry)> {
    let Ok((piece, measure)) = find::measure(document, frame.measure) else {
        return Vec::new();
    };
    let measure = &document.pieces[piece].measures[measure];
    let Some(music) = measure.music.get(&frame.staff) else {
        return Vec::new();
    };
    let layer = &music.layers[frame.layer];
    let all = |start, entries| {
        let timed = timed(start, entries).into_iter();
        timed.map(|own| (own.at, own.at + own.length, own.entry))
    };
    if frame.second {
        let passages = layer.second.iter();
        return passages
            .flat_map(|passage| all(passage.at, &passage.entries))
            .collect();
    }
    all(Fraction::ZERO, &layer.first).collect()
}

impl SpeedyEntry {
    /// Where someone is, if the frame is open.
    #[must_use]
    pub const fn frame(&self) -> Option<Frame> {
        self.frame
    }

    /// Whether lengths push later entries along.
    #[must_use]
    pub const fn inserts(&self) -> bool {
        self.inserts
    }

    /// The tuplet that the next length starts, by its number of notes.
    #[must_use]
    pub const fn tuplet(&self) -> Option<u16> {
        self.tuplet
    }

    /// Opens the frame where it was, or at the start of the score.
    pub fn start(&mut self, editor: &Editor) {
        self.refresh(editor);
        if self.frame.is_some() {
            return;
        }
        let document = editor.document();
        if let Some(before) = self.before.take()
            && find::measure(document, before.measure).is_ok()
        {
            self.frame = Some(before);
            self.follow(document);
            return;
        }
        let first = document
            .pieces
            .first()
            .and_then(|piece| Some((piece.staves.first()?.id, piece.measures.first()?.id)));
        if let Some((staff, measure)) = first {
            self.open_at(document, staff, measure, 0);
        }
    }

    /// Forgets the score, but not the choices.
    pub fn forget(&mut self) {
        (self.frame, self.before, self.open) = (None, None, None);
        self.frames.clear();
        self.tuplet = None;
    }

    /// Finds back where someone was after undo, redo or a change by another
    /// tool.
    pub fn refresh(&mut self, editor: &Editor) {
        if let Some(frame) = self.frames.get(&editor.state()) {
            self.frame = *frame;
        }
        self.open = None;
        self.follow(editor.document());
    }

    /// Fills the last measure with rests, because someone goes on with another
    /// tool.
    pub fn finish(&mut self, editor: &mut Editor) -> Option<crate::Changed> {
        let fill = Command::FillWithRests(vec![self.open.take()?]);
        let done = editor.add_to_last(&fill).ok()?;
        self.remember(editor);
        Some(done.changed)
    }

    fn remember(&mut self, editor: &Editor) {
        self.frames.insert(editor.state(), self.frame);
    }

    /// Keeps the bar on its entry, or at the end, after a change.
    fn follow(&mut self, document: &Document) {
        let Some(frame) = &mut self.frame else {
            return;
        };
        let piece = find::measure(document, frame.measure);
        if !piece.is_ok_and(|(piece, _)| document.pieces[piece].staff(frame.staff).is_some()) {
            self.frame = None;
            return;
        }
        let row = row(document, frame);
        let is_there = |id: EntryId| row.iter().find(|(.., entry)| entry.id == id);
        if let Some(entry) = frame.entry {
            if let Some((at, ..)) = is_there(entry) {
                frame.at = *at;
                return;
            }
            // Something else is there now.
            let next = row.iter().find(|(at, ..)| *at >= frame.at);
            frame.entry = next.map(|(.., entry)| entry.id);
            if let Some((at, ..)) = next {
                frame.at = *at;
                return;
            }
        }
        match row.last() {
            Some((_, end, _)) => frame.at = *end,
            None if !frame.second => frame.at = Fraction::ZERO,
            // The second voice can start anywhere.
            None => {}
        }
    }

    /// Opens the frame at the first entry of a measure.
    fn open_at(&mut self, document: &Document, staff: StaffId, measure: MeasureId, layer: usize) {
        let old = self.frame.filter(|frame| frame.staff == staff);
        let line = old.map(|frame| frame.line).or_else(|| {
            let (piece, index) = find::measure(document, measure).ok()?;
            let clef = document.pieces[piece].clef_at(staff, index, Fraction::ZERO);
            Some(clef.bottom_line() + MIDDLE)
        });
        let mut frame = Frame {
            staff,
            measure,
            layer,
            second: false,
            entry: None,
            at: Fraction::ZERO,
            line: line.unwrap_or(MIDDLE_C),
            last: None,
            fills: None,
        };
        frame.entry = row(document, &frame).first().map(|(.., entry)| entry.id);
        self.frame = Some(frame);
    }

    /// Moves the frame to another staff, in the same measure.
    pub fn go_to_staff(&mut self, editor: &Editor, staff: StaffId) {
        if let Some(frame) = self.frame {
            self.open_at(editor.document(), staff, frame.measure, frame.layer);
        }
    }

    /// Does what a key asks for.
    ///
    /// # Errors
    /// Says why nothing was changed.
    pub fn press(
        &mut self,
        editor: &mut Editor,
        stroke: SpeedyStroke,
    ) -> Result<Reaction, Refusal> {
        self.frames.insert(editor.state(), self.frame);
        if stroke == SpeedyStroke::Leave && self.frame.is_none() {
            self.start(editor);
            return Ok(Reaction::default());
        }
        let mut reaction = self.react(editor, stroke)?;
        self.leave_measure(editor, &mut reaction);
        self.remember(editor);
        Ok(reaction)
    }

    /// Opens the frame where someone clicked, or moves the bar and the crossbar
    /// there. `entry` is the one above or below that point.
    ///
    /// # Errors
    /// Fails if that is no longer in the score.
    pub fn click(
        &mut self,
        editor: &mut Editor,
        staff: StaffId,
        measure: MeasureId,
        entry: Option<EntryId>,
        line: i32,
    ) -> Result<Reaction, Refusal> {
        self.frames.insert(editor.state(), self.frame);
        let document = editor.document();
        let layer = self.frame.map_or(0, |frame| frame.layer);
        self.open_at(document, staff, measure, layer);
        let place = entry
            .map(|entry| find::place_of(document, entry))
            .transpose()?;
        if let Some(frame) = &mut self.frame {
            frame.line = line;
            frame.entry = entry;
            if let Some(place) = place {
                (frame.layer, frame.second) = (place.layer, place.second);
            }
        }
        self.follow(document);
        let mut reaction = Reaction::default();
        self.leave_measure(editor, &mut reaction);
        self.remember(editor);
        Ok(reaction)
    }

    /// Fills the measure that someone wrote in with rests if this is another one.
    fn leave_measure(&mut self, editor: &mut Editor, reaction: &mut Reaction) {
        let is_here = |open: Place| {
            self.frame.is_some_and(|frame| {
                (frame.staff, frame.measure, frame.layer) == (open.staff, open.measure, open.layer)
            })
        };
        if self.open.is_some_and(|open| !is_here(open)) {
            let filled = self.finish(editor);
            reaction.changed = both(reaction.changed.take(), filled);
        }
    }

    fn react(&mut self, editor: &mut Editor, stroke: SpeedyStroke) -> Result<Reaction, Refusal> {
        let frame = self.frame.ok_or(Refusal::NotPossible)?;
        let document = editor.document();
        match stroke {
            SpeedyStroke::Length(value) => self.write(editor, frame, value, false),
            SpeedyStroke::Rest(value) => self.write(editor, frame, value, true),
            SpeedyStroke::Move(steps) => {
                self.move_to_line(frame.line + steps);
                Ok(Reaction::default())
            }
            SpeedyStroke::Pitch(step, octaves) => {
                self.move_to_line(MIDDLE_C + octaves * 7 + step as i32);
                Ok(Reaction::default())
            }
            SpeedyStroke::Insert => {
                self.inserts = !self.inserts;
                Ok(Reaction::default())
            }
            SpeedyStroke::Tuplet(count) => {
                self.tuplet = (self.tuplet != Some(count)).then_some(count);
                Ok(Reaction::default())
            }
            SpeedyStroke::Leave => {
                self.before = self.frame.take();
                self.tuplet = None;
                Ok(Reaction::default())
            }
            SpeedyStroke::AddNote => {
                let entry = target(document, &frame)?.id;
                let place = find::place_of(document, entry)?;
                let pitch = pitch_at(document, place, frame.line).ok_or(Refusal::OutOfRange)?;
                let pitches = vec![pitch];
                let done = self.run(editor, &[Command::AddNotes { entry, pitches }])?;
                Ok(Reaction {
                    heard: Some(entry),
                    ..done
                })
            }
            SpeedyStroke::RemoveNote => {
                let entry = target(document, &frame)?;
                let command = if entry.notes.len() > 1 {
                    let note = on_line(document, entry, frame.line);
                    Command::DeleteNotes(vec![note.ok_or(Refusal::NotPossible)?])
                } else {
                    Command::EditEntries {
                        entries: vec![entry.id],
                        edit: EntryEdit::Rest,
                    }
                };
                self.run(editor, &[command])
            }
            SpeedyStroke::Delete => {
                let id = target(document, &frame)?.id;
                // What follows comes to the bar.
                let row = row(document, &frame);
                let index = row.iter().position(|(.., entry)| entry.id == id);
                let next = index.and_then(|index| Some(row.get(index + 1)?.2.id));
                let before = self.frame;
                if let Some(frame) = &mut self.frame {
                    (frame.last, frame.fills) = (None, None);
                    frame.entry = next;
                }
                let done = self.run(editor, &[Command::Delete(vec![id])]);
                if done.is_err() {
                    self.frame = before;
                }
                done
            }
            SpeedyStroke::SlashedGrace => {
                let entry = target(document, &frame)?;
                let slashed = Grace { slashed: true };
                let edit = EntryEdit::Grace((entry.grace != Some(slashed)).then_some(slashed));
                let entries = vec![entry.id];
                self.run(editor, &[Command::EditEntries { entries, edit }])
            }
            SpeedyStroke::Change(Stroke::ToggleRest) if target(document, &frame)?.is_rest() => {
                self.react(editor, SpeedyStroke::AddNote)
            }
            SpeedyStroke::Change(stroke) => self.change(editor, frame, stroke),
            _ => self.walk(document, frame, stroke),
        }
    }

    fn move_to_line(&mut self, line: i32) {
        if let Some(frame) = &mut self.frame {
            frame.line = line.clamp(0, 70);
        }
    }

    /// Runs commands as one step, and keeps the bar where it was.
    fn run(&mut self, editor: &mut Editor, commands: &[Command]) -> Result<Reaction, Refusal> {
        let done = editor.run_all(commands)?;
        self.follow(editor.document());
        self.open = self.frame.map(|frame| frame.place());
        Ok(Reaction {
            changed: Some(done.changed),
            heard: None,
        })
    }

    fn change(
        &mut self,
        editor: &mut Editor,
        frame: Frame,
        stroke: Stroke,
    ) -> Result<Reaction, Refusal> {
        let document = editor.document();
        let entry = target(document, &frame)?;
        let note = on_line(document, entry, frame.line);
        if stroke == Stroke::Tie && note.is_none() && !entry.is_rest() {
            // Beside the notes, the crossbar means all of them.
            let is_tied = entry.notes.iter().any(|note| note.tie.is_some());
            let edit = NoteEdit::Tie((!is_tied).then(Tie::default));
            let notes = entry.notes.iter().map(|note| note.id).collect();
            return self.run(editor, &[Command::EditNotes { notes, edit }]);
        }
        let note = note.or(entry.notes.last().map(|note| note.id));
        let mut reaction = decorate(editor, entry.id, note, stroke)?;
        self.follow(editor.document());
        self.open = self.frame.map(|frame| frame.place());
        // A dot can fill the measure.
        if frame.entry.is_none() {
            self.go_on(editor, &mut reaction)?;
        }
        Ok(reaction)
    }

    fn write(
        &mut self,
        editor: &mut Editor,
        frame: Frame,
        value: NoteValue,
        is_rest: bool,
    ) -> Result<Reaction, Refusal> {
        let document = editor.document();
        let place = frame.place();
        let own = frame.entry.map(|id| entry(document, id)).transpose()?;
        let is_new = own.is_none_or(|own| frame.fills.is_some() && own.is_rest());
        let tuplet = self.tuplet.map(|count| tuplet(count, value));
        if let Some(own) = own.filter(|_| !is_new && !self.inserts) {
            // The entry gets the length, and what is held.
            let entries = || vec![own.id];
            let mut commands = vec![Command::EditEntries {
                entries: entries(),
                edit: EntryEdit::Duration(value.into()),
            }];
            if is_rest || !self.held.is_empty() {
                let edit = EntryEdit::Rest;
                commands.push(Command::EditEntries {
                    entries: entries(),
                    edit,
                });
            }
            if !is_rest && !self.held.is_empty() {
                commands.push(Command::AddNotes {
                    entry: own.id,
                    pitches: self.held.clone(),
                });
            }
            if let Some(tuplet) = tuplet {
                commands.push(Command::StartTuplet {
                    entry: own.id,
                    tuplet,
                });
            }
            let id = own.id;
            let is_heard = !own.is_rest() || !self.held.is_empty();
            let done = match self.run(editor, &commands) {
                // It has that length already, so only go on.
                Err(Refusal::NothingToDo) => Reaction::default(),
                done => done?,
            };
            self.tuplet = None;
            self.go_after(editor.document(), id);
            return Ok(Reaction {
                heard: (is_heard && !is_rest).then_some(id),
                ..done
            });
        }
        let pitches = match (is_rest, self.held.as_slice()) {
            (true, _) => Vec::new(),
            (false, []) if self.uses_midi => Vec::new(),
            (false, []) => {
                vec![pitch_at(document, place, frame.line).ok_or(Refusal::OutOfRange)?]
            }
            (false, held) => held.to_vec(),
        };
        let entry = if pitches.is_empty() {
            NewEntry::rest(value)
        } else {
            NewEntry::notes(value, &pitches)
        };
        let is_full = place.at >= length(document, frame.measure)?;
        if is_new && is_full {
            return Err(Refusal::TooLong);
        }
        let command = match tuplet {
            _ if !is_new => Command::Insert { place, entry },
            Some(tuplet) if frame.fills.is_none() => Command::EnterTuplet {
                place,
                tuplet,
                entry,
            },
            _ => Command::Enter { place, entry },
        };
        let done = editor.run(&command)?;
        self.open = Some(place);
        let mut reaction = Reaction {
            changed: Some(done.changed),
            heard: done.note.and(done.entry),
        };
        if !is_new {
            // The bar stays at the entry that was pushed along.
            self.follow(editor.document());
            return Ok(reaction);
        }
        let document = editor.document();
        if let (Some(frame), Some(tuplet)) = (&mut self.frame, tuplet)
            && frame.fills.is_none()
        {
            frame.fills = Some(place.at + tuplet.real_length());
        }
        self.tuplet = None;
        if let Some(entry) = done.entry {
            self.go_after(document, entry);
        }
        self.go_on(editor, &mut reaction)?;
        Ok(reaction)
    }

    /// Puts the bar after an entry, which can still be changed there.
    fn go_after(&mut self, document: &Document, id: EntryId) {
        let Some(frame) = &mut self.frame else {
            return;
        };
        let row = row(document, frame);
        let Some(index) = row.iter().position(|(.., entry)| entry.id == id) else {
            return;
        };
        let end = row[index].1;
        frame.entry = row.get(index + 1).map(|(.., entry)| entry.id);
        frame.at = end;
        frame.last = Some(id);
        if frame.fills.is_some_and(|fills| end >= fills) {
            frame.fills = None;
        }
    }

    /// Goes to the next measure once this one is full. A piece grows at its end.
    fn go_on(&mut self, editor: &mut Editor, reaction: &mut Reaction) -> Result<(), Refusal> {
        let Some(frame) = self.frame.filter(|_| self.jumps) else {
            return Ok(());
        };
        let document = editor.document();
        if frame.entry.is_some() || frame.at < length(document, frame.measure)? {
            return Ok(());
        }
        if neighbour(document, frame.measure, true)?.is_none() {
            let more = Command::AddMeasures {
                piece_of: frame.measure,
                count: 1,
            };
            let added = editor.add_to_last(&more)?;
            reaction.changed = both(reaction.changed.take(), Some(added.changed));
        }
        let document = editor.document();
        if let Some(next) = neighbour(document, frame.measure, true)? {
            self.open_at(document, frame.staff, next, frame.layer);
            if let Some(new) = &mut self.frame {
                new.last = frame.last;
            }
        }
        Ok(())
    }

    fn walk(
        &mut self,
        document: &Document,
        frame: Frame,
        stroke: SpeedyStroke,
    ) -> Result<Reaction, Refusal> {
        let row = row(document, &frame);
        let here = frame
            .entry
            .and_then(|id| row.iter().position(|(.., entry)| entry.id == id))
            .unwrap_or(row.len());
        let next_measure = |forward| {
            let next = neighbour(document, frame.measure, forward)?;
            next.ok_or(Refusal::NothingToDo)
        };
        match stroke {
            SpeedyStroke::Previous if here == 0 => {
                let measure = next_measure(false)?;
                self.open_at(document, frame.staff, measure, frame.layer);
                self.go_to(document, usize::MAX);
            }
            SpeedyStroke::Previous => self.go_to(document, here - 1),
            SpeedyStroke::Next if here == row.len() => {
                self.open_at(document, frame.staff, next_measure(true)?, frame.layer);
                self.go_to(document, 0);
            }
            SpeedyStroke::Next => self.go_to(document, here + 1),
            SpeedyStroke::First => self.go_to(document, 0),
            SpeedyStroke::Last => self.go_to(document, row.len()),
            SpeedyStroke::PreviousMeasure | SpeedyStroke::NextMeasure => {
                let measure = next_measure(stroke == SpeedyStroke::NextMeasure)?;
                self.open_at(document, frame.staff, measure, frame.layer);
            }
            SpeedyStroke::Above | SpeedyStroke::Below => {
                let (piece, _) = find::measure(document, frame.measure)?;
                let staves = &document.pieces[piece].staves;
                let index = staves.iter().position(|staff| staff.id == frame.staff);
                let next = index.and_then(|index| {
                    if stroke == SpeedyStroke::Above {
                        index.checked_sub(1)
                    } else {
                        Some(index + 1)
                    }
                });
                let staff = next.and_then(|index| staves.get(index));
                let staff = staff.ok_or(Refusal::NothingToDo)?.id;
                self.open_at(document, staff, frame.measure, frame.layer);
            }
            SpeedyStroke::Voice => self.go_to_voice(document, frame.layer, !frame.second),
            SpeedyStroke::Layer => {
                self.go_to_voice(document, (frame.layer + 1) % LAYERS, false);
            }
            SpeedyStroke::ToLayer(layer) => {
                self.go_to_voice(document, layer.min(LAYERS - 1), false);
            }
            _ => return Err(Refusal::NotPossible),
        }
        Ok(Reaction::default())
    }

    /// Puts the bar at an entry by its index, and the crossbar on its upper
    /// note. Past the last one, it goes after it.
    fn go_to(&mut self, document: &Document, index: usize) {
        let Some(frame) = &mut self.frame else {
            return;
        };
        let row = row(document, frame);
        let index = if index == usize::MAX {
            row.len().saturating_sub(1)
        } else {
            index
        };
        let entry = row.get(index).map(|(.., entry)| *entry);
        frame.entry = entry.map(|entry| entry.id);
        (frame.last, frame.fills) = (None, None);
        let note = entry.and_then(|entry| entry.notes.last());
        if let Some(line) = note.and_then(|note| line_of(document, note.id).ok()) {
            frame.line = line;
        }
        self.follow(document);
    }

    /// Goes to another voice at the same moment.
    fn go_to_voice(&mut self, document: &Document, layer: usize, second: bool) {
        let Some(frame) = &mut self.frame else {
            return;
        };
        (frame.layer, frame.second) = (layer, second);
        (frame.last, frame.fills) = (None, None);
        let row = row(document, frame);
        let here = row
            .iter()
            .find(|(at, end, _)| *at <= frame.at && frame.at < *end);
        frame.entry = here.map(|(.., entry)| entry.id);
        if !second || here.is_some() {
            self.follow(document);
        }
    }
}

/// The entry that strokes are about: the one at the bar, or else the one that
/// was just written.
fn target<'a>(document: &'a Document, frame: &Frame) -> Result<&'a Entry, Refusal> {
    let row = || row(document, frame);
    let last = || row().last().map(|(.., entry)| entry.id);
    let id = frame.last;
    let id = id.filter(|_| frame.entry.is_none() || frame.fills.is_some());
    let id = id.or(frame.entry).or_else(last);
    entry(document, id.ok_or(Refusal::NotPossible)?)
}

fn entry(document: &Document, id: EntryId) -> Result<&Entry, Refusal> {
    let (slot, index) = find::entry(document, id)?;
    Ok(&slot.entries(document).1[index])
}

/// The note of a chord on a line or space.
fn on_line(document: &Document, entry: &Entry, line: i32) -> Option<NoteId> {
    let notes = entry.notes.iter().map(|note| note.id);
    notes
        .into_iter()
        .find(|note| line_of(document, *note) == Ok(line))
}

fn length(document: &Document, measure: MeasureId) -> Result<Fraction, Refusal> {
    let (piece, index) = find::measure(document, measure)?;
    Ok(document.pieces[piece].measure_length(index))
}

/// The measure after or before another one.
fn neighbour(
    document: &Document,
    measure: MeasureId,
    forward: bool,
) -> Result<Option<MeasureId>, Refusal> {
    let (piece, index) = find::measure(document, measure)?;
    let index = if forward {
        Some(index + 1)
    } else {
        index.checked_sub(1)
    };
    let measures = &document.pieces[piece].measures;
    Ok(index
        .and_then(|index| measures.get(index))
        .map(|measure| measure.id))
}

/// The usual tuplet of so many notes: in the time of the next smaller power of
/// two, and of three for two, four and eight.
fn tuplet(count: u16, unit: NoteValue) -> Tuplet {
    let normal = match count {
        2 | 4 => 3,
        8 => 6,
        3 => 2,
        5..8 => 4,
        _ => count.next_power_of_two() / 2,
    };
    Tuplet::new(count, normal, unit)
}

use std::collections::BTreeSet;
use std::sync::Arc;

use melodia_model::{Document, MeasureId, Surroundings};

use crate::change::{Change, Log};
use crate::command::{Command, Done, Refusal};
use crate::simple::both;

/// The part of a score that a step changed.
///
/// It names what is different in the score. What is drawn can also change next
/// to it, as where a tie arrives from the measure before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changed {
    /// Only what is in these measures, and the lines over them.
    Measures(BTreeSet<MeasureId>),
    /// Possibly all of it, as after a new key.
    Everything,
}

impl Changed {
    /// Whether the score still looks the same, as after a change of the mixer.
    #[must_use]
    pub fn is_unseen(&self) -> bool {
        matches!(self, Self::Measures(measures) if measures.is_empty())
    }

    /// Two changes as one.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Measures(mut one), Self::Measures(other)) => {
                one.extend(other);
                Self::Measures(one)
            }
            _ => Self::Everything,
        }
    }
}

/// A score that is being written, with all the steps that led to it.
#[derive(Debug)]
pub struct Editor {
    document: Arc<Document>,
    done: Vec<Step>,
    undone: Vec<Step>,
    /// The number of the last step ever made.
    last: u64,
    /// The state that is on the disk.
    saved: State,
}

#[derive(Debug)]
struct Step {
    number: u64,
    commands: Vec<Command>,
    /// What to put back to undo it, or to do it again.
    logs: Vec<Log>,
    changed: Changed,
}

/// Stands for the score as it is after a certain step. Two equal states are the
/// same score.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct State(u64);

impl Editor {
    /// Starts to edit a score that has just been opened or made.
    #[must_use]
    pub fn new(document: impl Into<Arc<Document>>) -> Self {
        Self {
            document: document.into(),
            done: Vec::new(),
            undone: Vec::new(),
            last: 0,
            saved: State(0),
        }
    }

    /// Starts to edit a score that is not on the disk as it is, such as one
    /// from before a crash.
    #[must_use]
    pub fn unsaved(document: impl Into<Arc<Document>>) -> Self {
        Self {
            // No step ever gets this number.
            saved: State(u64::MAX),
            ..Self::new(document)
        }
    }

    /// The score as it is now.
    ///
    /// Someone who keeps a clone, for example to save it, keeps the score as it
    /// is at this moment. The next change then has to copy it, so give it back
    /// soon.
    #[must_use]
    pub const fn document(&self) -> &Arc<Document> {
        &self.document
    }

    /// Runs a command as one step.
    ///
    /// # Errors
    /// Says why nothing was changed.
    pub fn run(&mut self, command: &Command) -> Result<Done, Refusal> {
        self.run_all(std::slice::from_ref(command))
    }

    /// Runs commands that are undone together, and returns what came of the
    /// last one.
    ///
    /// # Errors
    /// If one refuses, none of them changes anything.
    pub fn run_all(&mut self, commands: &[Command]) -> Result<Done, Refusal> {
        let (log, done) = self.change(commands)?;
        self.last += 1;
        self.undone.clear();
        self.done.push(Step {
            number: self.last,
            commands: commands.to_vec(),
            logs: vec![log],
            changed: done.changed.clone(),
        });
        Ok(done)
    }

    /// Tells the score the name of its file, the day and the time. That is no
    /// change to it. Returns whether they are new.
    pub fn surround(&mut self, new: Surroundings) -> bool {
        let is_new = self.document.surroundings != new;
        if is_new {
            Arc::make_mut(&mut self.document).surroundings = new;
        }
        is_new
    }

    /// Runs a command as a part of the last step if the score is still as it was
    /// after that one, given by its state. Someone who types a word undoes it
    /// as a whole.
    ///
    /// # Errors
    /// Says why nothing was changed.
    pub fn run_on(&mut self, command: &Command, state: Option<State>) -> Result<Done, Refusal> {
        if self.done.is_empty() || state != Some(self.state()) {
            return self.run(command);
        }
        // Words that wait for a note are not seen, but still belong together.
        let done = self.join_last(command)?;
        self.undone.clear();
        Ok(done)
    }

    /// Runs a command as a part of the step before it, so that both are undone
    /// together.
    pub(crate) fn add_to_last(&mut self, command: &Command) -> Result<Done, Refusal> {
        // Someone may have used the mixer in between, which is undone by itself.
        if self.done.last().is_none_or(|step| step.changed.is_unseen()) {
            return self.run(command);
        }
        self.join_last(command)
    }

    fn join_last(&mut self, command: &Command) -> Result<Done, Refusal> {
        let Some(mut step) = self.done.pop() else {
            return self.run(command);
        };
        let result = self.change(std::slice::from_ref(command));
        let result = result.map(|(log, done)| {
            // The score is another one than after the step so far.
            self.last += 1;
            step.number = self.last;
            step.logs.push(log);
            let changed = both(Some(step.changed.clone()), Some(done.changed.clone()));
            step.changed = changed.unwrap_or(Changed::Everything);
            done
        });
        self.done.push(step);
        result
    }

    fn change(&mut self, commands: &[Command]) -> Result<(Log, Done), Refusal> {
        let mut change = Change::new(Arc::make_mut(&mut self.document));
        let mut written = (None, None);
        for command in commands {
            match command.apply(&mut change) {
                Ok(done) => written = done,
                Err(refusal) => {
                    change.cancel();
                    return Err(refusal);
                }
            }
        }
        let (log, changed) = change.finish().ok_or(Refusal::NothingToDo)?;
        let (entry, note) = written;
        let done = Done {
            changed,
            entry,
            note,
        };
        Ok((log, done))
    }

    /// Takes the last step back. Nothing if there is none.
    pub fn undo(&mut self) -> Option<Changed> {
        let step = self.done.pop()?;
        let step = self.put_back(step);
        let changed = step.changed.clone();
        self.undone.push(step);
        Some(changed)
    }

    /// Does the last undone step again. Nothing if there is none.
    pub fn redo(&mut self) -> Option<Changed> {
        let step = self.undone.pop()?;
        let step = self.put_back(step);
        let changed = step.changed.clone();
        self.done.push(step);
        Some(changed)
    }

    fn put_back(&mut self, step: Step) -> Step {
        let document = Arc::make_mut(&mut self.document);
        let logs = step.logs.into_iter().rev();
        let logs = logs.map(|log| log.put_back(document)).collect();
        Step { logs, ..step }
    }

    /// The steps that can be undone, from the last one back.
    pub fn undo_steps(&self) -> impl ExactSizeIterator<Item = &[Command]> {
        self.done.iter().rev().map(|step| step.commands.as_slice())
    }

    /// The steps that can be done again, from the next one on.
    pub fn redo_steps(&self) -> impl ExactSizeIterator<Item = &[Command]> {
        let steps = self.undone.iter().rev();
        steps.map(|step| step.commands.as_slice())
    }

    /// The state of the score now, to give to [`Editor::saved`] later.
    #[must_use]
    pub fn state(&self) -> State {
        State(self.done.last().map_or(0, |step| step.number))
    }

    /// Notes that the score was saved as it was in a state.
    pub fn saved(&mut self, state: State) {
        self.saved = state;
    }

    /// Whether the score differs from the one that was saved or opened last.
    #[must_use]
    pub fn has_unsaved_changes(&self) -> bool {
        self.saved != self.state()
    }
}

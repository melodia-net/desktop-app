//! The Articulation, Expression and Smart Shape tools.
//!
//! Their marks have handles to select, move and delete them. A click with a key
//! held writes what is assigned to that key.

use std::collections::BTreeSet;

use egui::{Context, Key, Modifiers};
use melodia_edit::{Command, Corner, Mark, MarkEdit, NewExpression, marks};
use melodia_model::{
    Anchor, ArticulationKind, Document, Dynamic, EntryId, ExpressionKind, Length, LineKind, MarkId,
    Placement, Position, Scope,
};

use crate::{
    App,
    canvas::{Gesture, Pointer, Spot, Touch},
    expression,
    feature::{Feature, Hands},
    ink::{self, Drawn, MarkDrag},
    metatool::{self, AGAIN, Meaning},
    on_note::{self, OnNote},
    tool::Tool,
};

/// Two presses of a key within this many seconds change what is selected.
const TWICE: f64 = 0.4;

/// What the tools with marks keep between frames.
#[derive(Default)]
pub(crate) struct Marking {
    /// Where the marks of the tool are.
    drawn: Vec<Drawn>,
    /// The tool and the view that this is right for, if any.
    drawn_for: Option<(Tool, bool)>,
    chosen: BTreeSet<MarkId>,
    drag: Option<Drag>,
    /// The time of this frame.
    now: f64,
    /// The last click, and when.
    clicked: Option<(Spot, f64)>,
    /// The key that was pressed last, and when.
    pressed: Option<(char, f64)>,
    on_note: Option<on_note::Chooser>,
    expression: Option<expression::Chooser>,
}

#[derive(Clone, Debug)]
enum Drag {
    Box(Spot, Spot),
    Marks(Option<MarkDrag>),
    /// A new line.
    Draw(LineKind, Spot, Spot),
    /// An end of a line goes to a point.
    End(MarkId, bool, Option<Spot>),
}

impl Marking {
    /// Forgets where marks are, because the pages changed.
    pub(crate) fn look_again(&mut self) {
        self.drawn_for = None;
    }

    /// Lets go of everything, for another score.
    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn has_handles(&self) -> bool {
        !self.drawn.is_empty()
    }

    pub(crate) fn ink(
        &self,
        document: &Document,
        pages: &[melodia_engrave::Page],
        drags: &[MarkDrag],
    ) -> Vec<ink::Ink> {
        ink::of_marks(document, pages, &self.drawn, &self.chosen, drags)
    }
}

/// The keys of these tools that write nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Delete,
    Escape,
    /// To the next handle, or back.
    Next(bool),
    Copy(To),
    /// Puts lines on the other side, or on the usual one.
    Flip(bool),
}

/// The staves that an expression is copied to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum To {
    Above,
    Below,
    AllAbove,
    AllBelow,
    All,
}

const KEYS: [(Modifiers, Key, Press); 12] = [
    (
        Modifiers::ALT.plus(Modifiers::SHIFT),
        Key::F,
        Press::Flip(true),
    ),
    (Modifiers::NONE, Key::F, Press::Flip(false)),
    (Modifiers::NONE, Key::Delete, Press::Delete),
    (Modifiers::NONE, Key::Backspace, Press::Delete),
    (Modifiers::NONE, Key::Escape, Press::Escape),
    (Modifiers::NONE, Key::Tab, Press::Next(true)),
    (Modifiers::SHIFT, Key::Tab, Press::Next(false)),
    (Modifiers::COMMAND, Key::ArrowUp, Press::Copy(To::Above)),
    (Modifiers::COMMAND, Key::ArrowDown, Press::Copy(To::Below)),
    (Modifiers::COMMAND, Key::Home, Press::Copy(To::AllAbove)),
    (Modifiers::COMMAND, Key::End, Press::Copy(To::AllBelow)),
    (
        Modifiers::COMMAND.plus(Modifiers::ALT),
        Key::Enter,
        Press::Copy(To::All),
    ),
];

/// Whether a tool has handles on such a mark.
fn is_for(tool: Tool, mark: &Mark<'_>) -> bool {
    match mark {
        Mark::Articulation(..) => tool == Tool::Articulation,
        Mark::Expression(..) => tool == Tool::Expression,
        Mark::Line(_) => tool == Tool::SmartShape,
    }
}

pub(crate) const FEATURE: Feature = Feature {
    hands: Some(Hands {
        tools: &[Tool::Articulation, Tool::Expression, Tool::SmartShape],
        knows_keypad: false,
        // Without handles, Tab goes on to the buttons as everywhere.
        pointer: |app| {
            if app.marking.has_handles() {
                Pointer::Handles
            } else {
                Pointer::Choose
            }
        },
        press: App::press_marks,
        touch: App::touch_marks,
        draw: |app, pages, _| app.marking.ink(app.editor.document(), pages, &app.drags()),
    }),
    prepare: App::find_marks,
    show: |app, ui| app.show_marking(ui.ctx()),
    forget: |app| app.marking.forget(),
    ..Feature::NONE
};

impl App {
    /// Whether one of these tools is in hand.
    pub(crate) fn is_marking(&self) -> bool {
        let has_marks = matches!(
            self.tool,
            Tool::Articulation | Tool::Expression | Tool::SmartShape
        );
        has_marks && self.proof.is_none()
    }

    /// Finds the marks of the tool on the pages.
    fn find_marks(&mut self) {
        let wanted = (self.tool, self.in_scroll_view());
        if !self.is_marking() || self.marking.drawn_for == Some(wanted) {
            return;
        }
        let all = marks(self.editor.document());
        let own = all.filter(|(_, mark)| is_for(self.tool, mark));
        let own: BTreeSet<_> = own.map(|(id, _)| id).collect();
        self.marking.chosen.retain(|id| own.contains(id));
        self.marking.drawn = if self.tool == Tool::SmartShape {
            ink::drawn_lines(self.shown(), &own)
        } else {
            ink::drawn_marks(self.shown(), &own)
        };
        self.marking.drawn_for = Some(wanted);
    }

    /// What dragging would do.
    pub(crate) fn drags(&self) -> Vec<MarkDrag> {
        match self.marking.drag.clone() {
            None => Vec::new(),
            Some(Drag::Box(one, other)) => vec![MarkDrag::Box(one, other)],
            Some(Drag::Marks(to)) => to.into_iter().collect(),
            Some(Drag::Draw(kind, from, to)) => self.preview_line(kind, from, to),
            Some(Drag::End(mark, is_end, to)) => {
                to.map_or(Vec::new(), |to| self.preview_end(mark, is_end, to))
            }
        }
    }

    pub(crate) fn mark(&self, id: MarkId) -> Option<Mark<'_>> {
        let mut all = marks(self.editor.document());
        all.find(|(own, _)| *own == id).map(|(_, mark)| mark)
    }

    /// Takes the keys of this frame.
    fn press_marks(&mut self, ctx: &Context) {
        self.marking.now = ctx.input(|input| input.time);
        let has_chosen = !self.marking.chosen.is_empty();
        let copies = self.tool == Tool::Expression && has_chosen;
        let flips = self.tool == Tool::SmartShape && has_chosen;
        let pressed = ctx.input_mut(|input| {
            let own = KEYS.iter();
            // Without a selection, these keys may mean something else.
            let own = own.filter(|(.., press)| match press {
                Press::Copy(_) => copies,
                Press::Flip(_) => flips,
                _ => true,
            });
            let own = own.filter(|(modifiers, key, _)| input.consume_key(*modifiers, *key));
            own.map(|(.., press)| *press).collect::<Vec<_>>()
        });
        for press in pressed {
            self.stay();
            match press {
                Press::Delete => self.delete_marks(),
                Press::Escape if self.marking.chosen.is_empty() => {
                    self.pick_tool(Tool::Selection);
                }
                Press::Escape => self.marking.chosen.clear(),
                Press::Next(is_forward) => self.choose_next(is_forward),
                Press::Copy(to) => self.copy_expressions(to),
                Press::Flip(is_auto) => {
                    let lines = ink::sides(&self.marking.drawn, &self.marking.chosen);
                    self.flip_lines(&lines, is_auto);
                }
            }
        }
        for press in metatool::pressed(ctx, &mut self.held) {
            self.stay();
            match press {
                metatool::Press::Open => self.open_chosen(),
                metatool::Press::Assign(key) => {
                    self.held = None;
                    self.open_assignment(key);
                }
                metatool::Press::Hold(key) => {
                    let now = self.marking.now;
                    let before = self.marking.pressed.replace((key, now));
                    if before.is_some_and(|(old, at)| old == key && now - at < TWICE) {
                        self.marking.pressed = None;
                        self.change_chosen(key);
                    }
                }
            }
        }
    }

    fn delete_marks(&mut self) {
        let chosen = std::mem::take(&mut self.marking.chosen);
        if !chosen.is_empty() {
            self.edit(&Command::DeleteMarks(chosen.into_iter().collect()));
        }
    }

    pub(crate) fn choose_all_marks(&mut self) {
        let all = self.marking.drawn.iter().map(|own| own.mark);
        self.marking.chosen = all.collect();
    }

    fn choose_next(&mut self, is_forward: bool) {
        let all: Vec<_> = self.marking.drawn.iter().map(|own| own.mark).collect();
        let last = all
            .iter()
            .rposition(|mark| self.marking.chosen.contains(mark));
        let next = match last {
            None => 0,
            Some(last) if is_forward => last + 1,
            Some(last) => last + all.len() - 1,
        };
        if let Some(mark) = all.get(next % all.len().max(1)) {
            self.marking.chosen = BTreeSet::from([*mark]);
        }
    }

    /// Copies the selected expressions to other staves.
    fn copy_expressions(&mut self, to: To) {
        let mut commands = Vec::new();
        for id in &self.marking.chosen {
            let Some(Mark::Expression(measure, mark)) = self.mark(*id) else {
                continue;
            };
            let Scope::Staff(own) = mark.scope else {
                continue;
            };
            let staves = self.staves_with(measure);
            let Some(row) = staves.iter().position(|staff| *staff == own) else {
                continue;
            };
            let rows = match to {
                To::Above => row.saturating_sub(1)..row,
                To::Below => row + 1..(row + 2).min(staves.len()),
                To::AllAbove => 0..row,
                To::AllBelow => row + 1..staves.len(),
                To::All => 0..staves.len(),
            };
            let places = staves[rows].iter().filter(|staff| **staff != own);
            let places = places.map(|staff| Corner {
                staff: *staff,
                measure,
                at: mark.at,
            });
            let places: Vec<_> = places.collect();
            if places.is_empty() {
                continue;
            }
            commands.push(Command::Express {
                places,
                expression: NewExpression {
                    kind: mark.kind.clone(),
                    placement: mark.placement,
                    hidden: mark.hidden,
                },
            });
        }
        if !commands.is_empty() {
            self.edit_all(&commands);
        }
    }

    /// The staves of the piece with a measure, from the top.
    fn staves_with(&self, measure: melodia_model::MeasureId) -> Vec<melodia_model::StaffId> {
        let mut pieces = self.editor.document().pieces.iter();
        let piece = pieces.find(|piece| piece.measure_index(measure).is_some());
        piece.map_or(Vec::new(), |piece| {
            piece.staves.iter().map(|staff| staff.id).collect()
        })
    }

    /// Makes the selected marks what is on a key.
    fn change_chosen(&mut self, key: char) {
        if self.marking.chosen.is_empty() {
            return;
        }
        let marks: Vec<_> = self.marking.chosen.iter().copied().collect();
        let edit = match self.preferences.metatools.get(self.tool, key) {
            Some(Meaning::OnNote(OnNote::Marks(kinds))) => match kinds.as_slice() {
                [kind] => MarkEdit::Articulation(kind.clone(), Placement::Auto),
                _ => return,
            },
            Some(Meaning::Expression(kind)) => MarkEdit::Expression(kind.into()),
            Some(Meaning::Line(kind)) => MarkEdit::Line(kind),
            _ => return,
        };
        self.edit(&Command::EditMarks { marks, edit });
    }

    /// Opens the dialog for the selected mark.
    fn open_chosen(&mut self) {
        let Some(id) = self.marking.chosen.first().copied() else {
            return;
        };
        match self.mark(id) {
            Some(Mark::Articulation(_, mark)) => {
                let now = OnNote::Marks(vec![mark.kind.clone()]);
                let placement = mark.placement;
                let all = self.marking.chosen.iter().copied().collect();
                let purpose = on_note::Purpose::Change(all);
                self.marking.on_note = Some(on_note::Chooser::new(purpose, now, placement));
            }
            Some(Mark::Expression(_, mark)) => {
                let now = NewExpression {
                    kind: mark.kind.clone(),
                    placement: mark.placement,
                    hidden: mark.hidden,
                };
                let purpose = expression::Purpose::Change(id);
                self.marking.expression = Some(expression::Chooser::new(purpose, &now));
            }
            // A line has nothing that a dialog could change yet.
            Some(Mark::Line(_)) | None => {}
        }
    }

    fn open_assignment(&mut self, key: char) {
        if self.tool == Tool::SmartShape {
            // The palette already says which one.
            let shape = Meaning::Line(self.shape.kind());
            return self.preferences.metatools.assign(self.tool, key, shape);
        }
        let now = self.preferences.metatools.get(self.tool, key);
        if self.tool == Tool::Articulation {
            self.open_on_note(on_note::Purpose::Assign(key), now);
        } else {
            self.open_expression(expression::Purpose::Assign(key), now);
        }
    }

    /// Opens the dialog, with what was written last unless there is something
    /// better.
    pub(crate) fn open_on_note(&mut self, purpose: on_note::Purpose, now: Option<Meaning>) {
        let last = || self.preferences.metatools.get(Tool::Articulation, AGAIN);
        let now = match now.or_else(last) {
            Some(Meaning::OnNote(now)) => now,
            _ => OnNote::Marks(vec![ArticulationKind::Staccato]),
        };
        let chooser = on_note::Chooser::new(purpose, now, Placement::Auto);
        self.marking.on_note = Some(chooser);
    }

    pub(crate) fn open_expression(&mut self, purpose: expression::Purpose, now: Option<Meaning>) {
        let last = || self.preferences.metatools.get(Tool::Expression, AGAIN);
        let now = match now.or_else(last) {
            Some(Meaning::Expression(now)) => now,
            _ => ExpressionKind::Dynamic {
                dynamic: Dynamic::Mf,
                words: None,
            },
        };
        let chooser = expression::Chooser::new(purpose, &now.into());
        self.marking.expression = Some(chooser);
    }

    /// Opens the dialog for a new expression.
    pub(crate) fn express_at(&mut self, at: Corner) {
        let staves = self.staves_with(at.measure);
        let all = staves.into_iter().map(|staff| Corner { staff, ..at });
        self.open_expression(expression::Purpose::Write(at, all.collect()), None);
    }

    pub(crate) fn put_on_notes(
        &mut self,
        what: OnNote,
        entries: Vec<EntryId>,
        placement: Placement,
    ) {
        let command = what.on(entries, placement);
        let metatools = &mut self.preferences.metatools;
        metatools.assign(Tool::Articulation, AGAIN, Meaning::OnNote(what));
        self.edit(&command);
    }

    pub(crate) fn express(&mut self, expression: NewExpression, places: Vec<Corner>) {
        let meaning = Meaning::Expression(expression.kind.clone());
        let metatools = &mut self.preferences.metatools;
        metatools.assign(Tool::Expression, AGAIN, meaning);
        self.edit(&Command::Express { places, expression });
    }

    /// The note, chord or rest that a click means.
    pub(crate) fn entry_at(&self, spot: Spot) -> Option<EntryId> {
        let (document, pages) = (self.editor.document(), self.shown());
        let hit = ink::hit(document, pages, spot).map(|hit| hit.entry);
        hit.or_else(|| ink::entry_above_or_below(document, pages, spot, 0))
    }

    fn touch_marks(&mut self, touch: Touch) {
        let held = self
            .held
            .and_then(|key| self.preferences.metatools.get(self.tool, key));
        let under = touch
            .spot
            .and_then(|spot| ink::mark_at(&self.marking.drawn, spot));
        let Some(spot) = touch.spot else {
            match touch.gesture {
                Gesture::Click => self.marking.chosen.clear(),
                Gesture::End => self.finish_drag(held),
                _ => {}
            }
            return;
        };
        match touch.gesture {
            Gesture::Click if held.is_some() => self.write_held(held, spot),
            Gesture::Click if self.tool == Tool::SmartShape && under.is_none() => {
                self.marking.chosen.clear();
                self.marking.clicked = Some((spot, self.marking.now));
            }
            Gesture::Click => match under {
                Some(mark) if touch.modifiers.shift => {
                    if !self.marking.chosen.remove(&mark) {
                        self.marking.chosen.insert(mark);
                    }
                }
                Some(mark) => self.marking.chosen = BTreeSet::from([mark]),
                None => {
                    self.marking.chosen.clear();
                    if self.tool == Tool::Articulation
                        && let Some(entry) = self.entry_at(spot)
                    {
                        self.open_on_note(on_note::Purpose::Write(vec![entry]), None);
                    }
                }
            },
            // The second half of a double-click has nothing more to do.
            Gesture::DoubleClick if held.is_some() => {}
            Gesture::DoubleClick => {
                if let Some(mark) = under {
                    self.marking.chosen = BTreeSet::from([mark]);
                    self.open_chosen();
                } else if self.tool == Tool::Expression
                    && let Some(at) = ink::nearest(self.editor.document(), self.shown(), spot)
                {
                    self.express_at(at);
                } else if self.tool == Tool::SmartShape {
                    self.draw_line(self.shape.kind(), spot, spot);
                }
            }
            Gesture::Start if self.tool == Tool::SmartShape => {
                self.marking.drag = Some(self.start_line(held, under, spot));
            }
            Gesture::Start => {
                self.marking.drag = Some(match under.filter(|_| held.is_none()) {
                    Some(mark) => {
                        if !self.marking.chosen.contains(&mark) {
                            self.marking.chosen = BTreeSet::from([mark]);
                        }
                        Drag::Marks(None)
                    }
                    None => Drag::Box(spot, spot),
                });
            }
            Gesture::Move => {
                self.marking.drag = match self.marking.drag.take() {
                    Some(Drag::Box(from, _)) => Some(Drag::Box(from, spot)),
                    Some(Drag::Marks(_)) => Some(Drag::Marks(self.landing(spot))),
                    Some(Drag::Draw(kind, from, _)) => Some(Drag::Draw(kind, from, spot)),
                    Some(Drag::End(mark, is_end, _)) => Some(Drag::End(mark, is_end, Some(spot))),
                    None => None,
                };
            }
            Gesture::Menu => {}
            Gesture::End => self.finish_drag(held),
        }
    }

    /// What dragging from a point does in the Smart Shape tool.
    fn start_line(&mut self, held: Option<Meaning>, under: Option<MarkId>, spot: Spot) -> Drag {
        let is_held = held.is_some();
        let kind = self.shape_at_hand(held);
        // Finale draws after a double-click whose second half is held.
        let is_twice = self.marking.clicked.take().is_some_and(|(at, when)| {
            let apart = (at.at.x - spot.at.x).abs() + (at.at.y - spot.at.y).abs();
            let is_near = at.page == spot.page && apart <= Length::from_mm(2);
            is_near && self.marking.now - when < TWICE
        });
        if is_held || is_twice {
            return Drag::Draw(kind, spot, spot);
        }
        let end = ink::end_at(&self.marking.drawn, &self.marking.chosen, spot);
        if let Some((mark, is_end)) = end {
            return Drag::End(mark, is_end, None);
        }
        if let Some(mark) = under {
            self.marking.chosen = BTreeSet::from([mark]);
            let end = ink::end_at(&self.marking.drawn, &self.marking.chosen, spot);
            return end.map_or(Drag::Marks(None), |(mark, is_end)| {
                Drag::End(mark, is_end, None)
            });
        }
        // A note is where lines start, so this needs no double-click.
        if ink::hit(self.editor.document(), self.shown(), spot).is_some() {
            return Drag::Draw(kind, spot, spot);
        }
        Drag::Box(spot, spot)
    }

    /// Where the dragged mark would go. Several do not go to one place.
    fn landing(&self, spot: Spot) -> Option<MarkDrag> {
        if self.marking.chosen.len() != 1 {
            return None;
        }
        let (document, pages) = (self.editor.document(), self.shown());
        if self.tool == Tool::Articulation {
            self.entry_at(spot).map(MarkDrag::ToEntry)
        } else {
            ink::nearest(document, pages, spot).map(MarkDrag::ToMoment)
        }
    }

    fn write_held(&mut self, held: Option<Meaning>, spot: Spot) {
        match held {
            Some(Meaning::OnNote(what)) => {
                if let Some(entry) = self.entry_at(spot) {
                    self.put_on_notes(what, vec![entry], Placement::Auto);
                }
            }
            Some(Meaning::Expression(kind)) => {
                let at = ink::nearest(self.editor.document(), self.shown(), spot);
                if let Some(at) = at {
                    self.express(kind.into(), vec![at]);
                }
            }
            Some(Meaning::Line(kind)) => self.draw_line(kind, spot, spot),
            _ => {}
        }
    }

    fn finish_drag(&mut self, held: Option<Meaning>) {
        match self.marking.drag.take() {
            Some(Drag::Box(one, other)) => {
                let (document, pages) = (self.editor.document(), self.shown());
                let entries = ink::entries_in(document, pages, one, other);
                if let Some(meaning) = held {
                    if let Meaning::OnNote(what) = meaning
                        && !entries.is_empty()
                    {
                        self.put_on_notes(what, entries, Placement::Auto);
                    }
                    return;
                }
                let marks = ink::marks_in(&self.marking.drawn, one, other);
                let is_empty = marks.is_empty();
                self.marking.chosen = marks.into_iter().collect();
                if is_empty && !entries.is_empty() && self.tool == Tool::Articulation {
                    self.open_on_note(on_note::Purpose::Write(entries), None);
                }
            }
            Some(Drag::Marks(Some(to))) => {
                let to = match to {
                    MarkDrag::ToEntry(entry) => Anchor::Entry(entry),
                    MarkDrag::ToMoment(at) => Anchor::Position(Position {
                        staff: at.staff,
                        measure: at.measure,
                        at: at.at,
                    }),
                    MarkDrag::Box(..) | MarkDrag::Stroke(..) => return,
                };
                let marks = self.marking.chosen.iter().copied().collect();
                let edit = MarkEdit::Attach(to);
                self.edit(&Command::EditMarks { marks, edit });
            }
            Some(Drag::Draw(kind, from, to)) => self.draw_line(kind, from, to),
            Some(Drag::End(mark, is_end, Some(to))) => self.move_end(mark, is_end, to),
            Some(Drag::Marks(None) | Drag::End(.., None)) | None => {}
        }
    }

    fn show_marking(&mut self, ctx: &Context) {
        if let Some(mut chooser) = self.marking.on_note.take() {
            match chooser.show(ctx, &self.text) {
                None => self.marking.on_note = Some(chooser),
                Some(true) => self.keep_on_note(chooser),
                Some(false) => {}
            }
        }
        if let Some(mut chooser) = self.marking.expression.take() {
            match chooser.show(ctx, &self.text) {
                None => self.marking.expression = Some(chooser),
                Some(true) => self.keep_expression(&chooser),
                Some(false) => {}
            }
        }
    }

    fn keep_on_note(&mut self, chooser: on_note::Chooser) {
        let (chosen, placement) = (chooser.chosen, chooser.placement);
        match chooser.purpose {
            on_note::Purpose::Write(entries) => self.put_on_notes(chosen, entries, placement),
            on_note::Purpose::Change(marks) => {
                if let OnNote::Marks(kinds) = chosen
                    && let Some(kind) = kinds.into_iter().next()
                {
                    let edit = MarkEdit::Articulation(kind, placement);
                    self.edit(&Command::EditMarks { marks, edit });
                }
            }
            on_note::Purpose::Assign(key) => {
                let metatools = &mut self.preferences.metatools;
                metatools.assign(Tool::Articulation, key, Meaning::OnNote(chosen));
            }
        }
    }

    fn keep_expression(&mut self, chooser: &expression::Chooser) {
        let Some(chosen) = chooser.chosen() else {
            return;
        };
        match &chooser.purpose {
            expression::Purpose::Write(..) => self.express(chosen, chooser.places()),
            expression::Purpose::Change(mark) => {
                self.edit(&Command::EditMarks {
                    marks: vec![*mark],
                    edit: MarkEdit::Expression(chosen),
                });
            }
            expression::Purpose::Assign(key) => {
                let metatools = &mut self.preferences.metatools;
                metatools.assign(Tool::Expression, *key, Meaning::Expression(chosen.kind));
            }
        }
    }
}

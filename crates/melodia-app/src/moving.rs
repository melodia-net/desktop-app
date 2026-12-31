//! Moves marks by hand: drags and nudges them, shapes slurs, and puts things
//! back where they go by themselves.

use std::collections::BTreeSet;

use melodia_edit::{Command, Corner, Editor, LayoutEdit, Mark, MarkEdit, look_up};
use melodia_engrave::{Page, Point};
use melodia_model::{
    Anchor, Document, Element, Handle, Length, MarkId, Offset, Position, Scope, Segment, StaffId,
};

use crate::{
    App,
    canvas::Spot,
    ink::{self, Drawn, Grip, MarkDrag},
    shape::mark_of,
};

/// The space between two staff lines at full size.
const SPACE: Length = Length::from_evpu(24);
/// How far an arrow key moves something.
const NUDGE: Length = SPACE.scale(1, 6);
/// Nobody sees whether something is this near to where it was dropped.
const NEAR: Length = Length::from_evpu(1);
/// The controls of a slur are measured as if its ends were this far apart.
const CURVE_WIDTH: Length = Length::from_evpu(2048);

/// Something that goes to another place on the paper.
struct Goal {
    mark: MarkId,
    element: Element,
    handle: Handle,
    /// Which part of a line this is, counted from the first system.
    part: usize,
    /// How far, as it is on the paper.
    by: Offset,
    /// Where the mark belongs. Places are measured from there, because the
    /// staves may move too.
    near: Corner,
}

/// The place of a part of a mark that has the handle.
fn place(drawn: &[Drawn], goal: &Goal) -> Option<Spot> {
    let mut own = drawn.iter().filter(|own| own.mark == goal.mark);
    let own = own.clone().nth(goal.part).or_else(|| own.next_back())?;
    let [start, end] = own.ends.unwrap_or_default();
    let at = match goal.handle {
        Handle::Start => start?,
        Handle::End => end?,
        _ => own.from,
    };
    Some(Spot { page: own.page, at })
}

fn minus(one: Point, other: Point) -> Offset {
    Offset {
        x: one.x - other.x,
        y: one.y - other.y,
    }
}

fn plus(one: Offset, other: Offset) -> Offset {
    Offset {
        x: one.x + other.x,
        y: one.y + other.y,
    }
}

/// What a length on the paper is at full size, where a space is `space` high.
fn at_full_size(by: Offset, space: Length) -> Offset {
    let scale = |length: Length| length.scale(SPACE.units(), space.units().max(1));
    Offset {
        x: scale(by.x),
        y: scale(by.y),
    }
}

/// Where a control of a slur is: along the line from one end to the other, and
/// away from it.
fn control(from: Point, to: Point, end: Point, control: Point, space: Length) -> Option<Offset> {
    let inches = |length: Length| length.to_inches();
    let (dx, dy) = (inches(to.x - from.x), inches(to.y - from.y));
    let (x, y) = (inches(control.x - end.x), inches(control.y - end.y));
    let square = dx * dx + dy * dy;
    (square > 0.0).then(|| {
        let along = (x * dx + y * dy) / square;
        let away = (y * dx - x * dy) / square.sqrt();
        let away = ink::inches(away).scale(SPACE.units(), space.units().max(1));
        Offset {
            x: ink::inches(CURVE_WIDTH.to_inches() * along),
            y: away,
        }
    })
}

impl App {
    /// Where a mark belongs, in the first measure that has to do with it.
    fn home(&self, document: &Document, id: MarkId, handle: Handle) -> Option<Corner> {
        let mut all = melodia_edit::marks(document);
        let (_, mark) = all.find(|(own, _)| *own == id)?;
        let of_anchor = |anchor| match anchor {
            Anchor::Entry(entry) => {
                let (place, _) = look_up(document, entry)?;
                Some(Corner {
                    staff: place.staff,
                    measure: place.measure,
                    at: place.at,
                })
            }
            Anchor::Position(at) => Some(Corner {
                staff: at.staff,
                measure: at.measure,
                at: at.at,
            }),
        };
        match mark {
            Mark::Articulation(entry, _) => of_anchor(Anchor::Entry(entry)),
            Mark::Expression(measure, mark) => {
                let staff = match mark.scope {
                    Scope::Staff(staff) => staff,
                    Scope::Piece => self.first_staff()?,
                };
                Some(Corner {
                    staff,
                    measure,
                    at: mark.at,
                })
            }
            Mark::Line(line) if handle == Handle::End => of_anchor(line.end),
            Mark::Line(line) => of_anchor(line.start),
        }
    }

    /// The staff at the top.
    fn first_staff(&self) -> Option<StaffId> {
        let area = self.shown().iter().find_map(|page| page.measures.first())?;
        Some(area.staves.first()?.staff)
    }

    /// The goals for taking all of some marks along.
    fn all_of(&self, marks: &BTreeSet<MarkId>, by: Offset) -> Vec<Goal> {
        let mut goals: Vec<Goal> = Vec::new();
        for mark in marks {
            let Some(near) = self.home(self.editor.document(), *mark, Handle::Whole) else {
                continue;
            };
            let own = self.marking.drawn.iter().filter(|own| own.mark == *mark);
            for (part, own) in own.enumerate() {
                let element = match own.ends {
                    None => Element::Mark(*mark),
                    Some(_) => Element::Line(*mark, Segment(u16::from(part > 0))),
                };
                if goals.iter().all(|goal| goal.element != element) {
                    goals.push(Goal {
                        mark: *mark,
                        element,
                        handle: Handle::Whole,
                        part,
                        by,
                        near,
                    });
                }
            }
        }
        goals
    }

    /// The goal for an end of a line.
    fn end_goal(&self, mark: MarkId, is_end: bool, by: Offset) -> Option<Goal> {
        let handle = if is_end { Handle::End } else { Handle::Start };
        let own = self.marking.drawn.iter().filter(|own| own.mark == mark);
        let part = if is_end { own.count().max(1) - 1 } else { 0 };
        Some(Goal {
            mark,
            element: Element::Line(mark, Segment(u16::from(part > 0))),
            handle,
            part,
            by,
            near: self.home(self.editor.document(), mark, handle)?,
        })
    }

    fn move_to(&self, element: Element, handle: Handle, to: Option<Offset>) -> Command {
        Command::EditLayout {
            layout: self.layout,
            edit: LayoutEdit::Move(element, handle, to),
        }
    }

    fn moved_by(&self, element: Element, handle: Handle) -> Option<Offset> {
        let layout = self.open_layout()?;
        let document = self.editor.document();
        document.adjustment(layout, element, handle)
    }

    /// Runs commands and then moves marks to their goals, as one step.
    ///
    /// Something that is moved by hand no longer makes way for the notes, so
    /// its automatic place may be another one than before. That is why this
    /// tries the move, and corrects it by what is missing.
    fn reach(&mut self, first: Vec<Command>, mut goals: Vec<Goal>) {
        self.lay_out();
        self.find_marks();
        let wanted: BTreeSet<_> = goals.iter().map(|goal| goal.mark).collect();
        let mut trial = Editor::new(Document::clone(self.editor.document()));
        if !first.is_empty() && trial.run_all(&first).is_err() {
            // This says why.
            self.edit_all(&first);
            return;
        }
        if !first.is_empty() {
            for goal in &mut goals {
                if let Some(near) = self.home(trial.document(), goal.mark, goal.handle) {
                    goal.near = near;
                }
            }
            trial.undo();
        }
        let from_home = |document: &Document, pages: &[Page], drawn: &[Drawn], goal: &Goal| {
            let (home, space) = ink::home(document, pages, goal.near)?;
            let place = place(drawn, goal)?;
            let is_there = place.page == home.page;
            is_there.then(|| (minus(place.at, home.at), space))
        };
        let document = self.editor.document();
        let targets: Vec<_> = goals
            .iter()
            .map(|goal| {
                let (from, space) = from_home(document, self.shown(), &self.marking.drawn, goal)?;
                Some((plus(from, goal.by), space))
            })
            .collect();
        let mut offsets: Vec<Offset> = goals
            .iter()
            .zip(&targets)
            .map(|(goal, target)| {
                let now = self.moved_by(goal.element, goal.handle).unwrap_or_default();
                let space = target.map_or(SPACE, |(_, space)| space);
                plus(now, at_full_size(goal.by, space))
            })
            .collect();
        let mut best: Option<(Length, Vec<Command>)> = None;
        for _ in 0..3 {
            let moves = goals.iter().zip(&offsets);
            let moves = moves.map(|(goal, to)| self.move_to(goal.element, goal.handle, Some(*to)));
            let commands: Vec<_> = first.iter().cloned().chain(moves).collect();
            let Ok(done) = trial.run_all(&commands) else {
                break;
            };
            let missing = self.with_trial(trial.document(), &done.changed, |pages| {
                let drawn = ink::all_drawn(pages, &wanted);
                let each = goals.iter().zip(&targets).map(|(goal, target)| {
                    let (target, _) = (*target)?;
                    let (now, space) = from_home(trial.document(), pages, &drawn, goal)?;
                    let missing = Offset {
                        x: target.x - now.x,
                        y: target.y - now.y,
                    };
                    Some((missing, space))
                });
                each.collect::<Vec<_>>()
            });
            let known = missing.iter().flatten();
            let worst = known.map(|(by, _)| by.x.abs().max(by.y.abs())).max();
            let worst = worst.unwrap_or(Length::ZERO);
            if best.as_ref().is_none_or(|(before, _)| worst < *before) {
                best = Some((worst, commands));
            }
            if worst <= NEAR {
                break;
            }
            for (offset, missing) in offsets.iter_mut().zip(missing) {
                if let Some((by, space)) = missing {
                    *offset = plus(*offset, at_full_size(by, space));
                }
            }
            trial.undo();
        }
        if let Some((_, commands)) = best {
            self.edit_all(&commands);
        }
    }

    /// Nudges what is selected.
    pub(crate) fn nudge(&mut self, right: i32, down: i32) {
        let marks = std::mem::take(&mut self.marking.chosen);
        let near = marks.iter().next();
        let near = near.and_then(|id| self.home(self.editor.document(), *id, Handle::Whole));
        let space = near.and_then(|near| ink::home(self.editor.document(), self.shown(), near));
        let step = NUDGE.scale(
            space.map_or(SPACE, |(_, space)| space).units(),
            SPACE.units(),
        );
        let by = Offset {
            x: step * right,
            y: step * down,
        };
        let goals = self.all_of(&marks, by);
        if !goals.is_empty() {
            self.reach(Vec::new(), goals);
        }
        self.marking.chosen = marks;
    }

    /// Puts the selected marks back where they go by themselves, and tells
    /// whether any was moved.
    pub(crate) fn put_back(&mut self) -> bool {
        let Some(layout) = self.open_layout() else {
            return false;
        };
        let mut elements = BTreeSet::new();
        for (element, ..) in layout.adjustments.iter() {
            if let Element::Mark(mark) | Element::Line(mark, _) = element
                && self.marking.chosen.contains(&mark)
            {
                elements.insert(element);
            }
        }
        if elements.is_empty() {
            return false;
        }
        let edit = LayoutEdit::PutBack(elements.into_iter().collect());
        let layout = self.layout;
        self.edit(&Command::EditLayout { layout, edit })
    }

    /// Where an expression would belong after someone dragged it. The place
    /// follows the mark and not the mouse, which may hold it anywhere.
    fn landing(&self, from: Spot, to: Spot) -> Option<Corner> {
        let mut marks = self.marking.chosen.iter();
        let id = marks.next().filter(|_| marks.next().is_none())?;
        let Some(Mark::Expression(_, mark)) = self.mark(*id) else {
            return None;
        };
        let document = self.editor.document();
        let now = self.home(document, *id, Handle::Whole)?;
        let (home, space) = ink::home(document, self.shown(), now)?;
        let spot = Spot {
            page: to.page,
            at: Point {
                x: home.at.x + to.at.x - from.at.x,
                y: to.at.y,
            },
        };
        let is_below = from.at.y > home.at.y + space * 2;
        let mut there = ink::nearest_beside(self.shown(), spot, is_below)?;
        if mark.scope == Scope::Piece {
            there.staff = now.staff;
        }
        (there != now).then_some(there)
    }

    /// What dragging marks from one point to another shows.
    pub(crate) fn preview_carry(&self, from: Spot, to: Spot, keeps: bool) -> Vec<MarkDrag> {
        if !keeps && let Some(entry) = self.other_note(to) {
            return vec![MarkDrag::ToEntry(entry)];
        }
        let mut all = vec![MarkDrag::Shifted(minus(to.at, from.at))];
        if !keeps && let Some(there) = self.landing(from, to) {
            all.push(MarkDrag::ToMoment(there));
        }
        all
    }

    /// The note of another chord under the mouse, for an articulation.
    fn other_note(&self, to: Spot) -> Option<melodia_model::EntryId> {
        let mut marks = self.marking.chosen.iter();
        let id = marks.next().filter(|_| marks.next().is_none())?;
        let Some(Mark::Articulation(own, _)) = self.mark(*id) else {
            return None;
        };
        let hit = ink::hit(self.editor.document(), self.shown(), to)?;
        (hit.entry != own).then_some(hit.entry)
    }

    /// Drops the selected marks. With `keeps`, they still belong where they did.
    pub(crate) fn carry_marks(&mut self, from: Spot, to: Spot, keeps: bool) {
        let marks = self.marking.chosen.clone();
        let list = || marks.iter().copied().collect();
        if !keeps && let Some(entry) = self.other_note(to) {
            // There it finds its own place.
            let mut commands = vec![Command::EditMarks {
                marks: list(),
                edit: MarkEdit::Attach(Anchor::Entry(entry)),
            }];
            for mark in &marks {
                let element = Element::Mark(*mark);
                if self.moved_by(element, Handle::Whole).is_some() {
                    commands.push(self.move_to(element, Handle::Whole, None));
                }
            }
            self.edit_all(&commands);
            return;
        }
        if from.page != to.page {
            return;
        }
        let there = self.landing(from, to).filter(|_| !keeps);
        let first = there.map(|at| Command::EditMarks {
            marks: list(),
            edit: MarkEdit::Attach(Anchor::Position(Position {
                staff: at.staff,
                measure: at.measure,
                at: at.at,
            })),
        });
        let goals = self.all_of(&marks, minus(to.at, from.at));
        self.reach(first.into_iter().collect(), goals);
    }

    /// Whether an end of a line that is dragged goes to another note or moment.
    fn goes_elsewhere(&self, mark: MarkId, is_end: bool, from: Spot, to: Spot) -> bool {
        let there = self.end_of_line(mark, is_end, to);
        there.is_some() && there != self.end_of_line(mark, is_end, from)
    }

    pub(crate) fn preview_end(
        &self,
        mark: MarkId,
        is_end: bool,
        (from, to): (Spot, Spot),
        keeps: bool,
    ) -> Vec<MarkDrag> {
        let mut all = vec![MarkDrag::Stroke(from, to)];
        if !keeps && self.goes_elsewhere(mark, is_end, from, to) {
            all.extend(self.end_of_line(mark, is_end, to).map(mark_of));
        }
        all
    }

    /// Drops an end of a line: on another note or moment, or just beside where
    /// it goes by itself.
    pub(crate) fn move_end(
        &mut self,
        mark: MarkId,
        is_end: bool,
        (from, to): (Spot, Spot),
        keeps: bool,
    ) {
        let goal = self.end_goal(mark, is_end, minus(to.at, from.at));
        if !keeps && self.goes_elsewhere(mark, is_end, from, to) {
            let Some(anchor) = self.end_of_line(mark, is_end, to) else {
                return;
            };
            let edit = if is_end {
                MarkEdit::Ends(None, Some(anchor))
            } else {
                MarkEdit::Ends(Some(anchor), None)
            };
            let marks = vec![mark];
            let mut commands = vec![Command::EditMarks { marks, edit }];
            if let Some(Goal {
                element, handle, ..
            }) = goal
                && self.moved_by(element, handle).is_some()
            {
                commands.push(self.move_to(element, handle, None));
            }
            self.edit_all(&commands);
        } else if from.page == to.page
            && let Some(goal) = goal
        {
            self.reach(Vec::new(), vec![goal]);
        }
    }

    /// The curve of a slur, when someone pulls at it.
    pub(crate) fn bent(&self, mark: MarkId, grip: Grip, by: Offset) -> Option<[Point; 4]> {
        let mut own = self.marking.drawn.iter().filter(|own| own.mark == mark);
        let [start, mut first, mut second, end] = own.next()?.bow?;
        let pull = |control: &mut Point, by: Offset| {
            control.x += by.x;
            control.y += by.y;
        };
        match grip {
            Grip::First => pull(&mut first, by),
            Grip::Second => pull(&mut second, by),
            Grip::Middle => {
                // The middle of the curve goes three quarters as far.
                let more = Offset {
                    x: by.x.scale(4, 3),
                    y: by.y.scale(4, 3),
                };
                pull(&mut first, more);
                pull(&mut second, more);
            }
        }
        Some([start, first, second, end])
    }

    pub(crate) fn bend(&mut self, mark: MarkId, grip: Grip, from: Spot, to: Spot) {
        if from.page != to.page {
            return;
        }
        let document = self.editor.document();
        let space = self
            .home(document, mark, Handle::Whole)
            .and_then(|near| ink::home(document, self.shown(), near))
            .map_or(SPACE, |(_, space)| space);
        let Some([start, first, second, end]) = self.bent(mark, grip, minus(to.at, from.at)) else {
            return;
        };
        let element = Element::Line(mark, Segment(0));
        let controls = [
            (Handle::ControlStart, start, first),
            (Handle::ControlEnd, end, second),
        ];
        let commands: Vec<_> = controls
            .into_iter()
            .filter_map(|(handle, from, at)| {
                let to = control(start, end, from, at, space)?;
                Some(self.move_to(element, handle, Some(to)))
            })
            .collect();
        if !commands.is_empty() {
            self.edit_all(&commands);
        }
    }
}

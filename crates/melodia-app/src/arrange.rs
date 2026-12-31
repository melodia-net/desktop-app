//! Measures on lines and lines on pages, arranged by hand: the Utilities menu
//! and the keys of the Selection tool.

use std::ops::Range;

use melodia_edit::{Command, LayoutEdit};
use melodia_engrave::Page;
use melodia_model::{MeasureId, PieceId, SystemStart};

use crate::{
    App, News,
    action::Action,
    prompt::{Prompt, Question},
    tool::Tool,
};

/// The most measures that someone may ask for on a line, and the most empty
/// pages at one place.
const MOST_MEASURES: u32 = 100;
const MOST_PAGES: u32 = 20;

/// The measures of a system, as indices in their piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct System {
    pub(crate) piece: PieceId,
    pub(crate) measures: Range<usize>,
}

/// What someone wants to arrange: measures of one piece.
struct Work {
    piece: PieceId,
    measures: Range<usize>,
}

/// The systems of pages in order. `count` tells how many measures a piece has.
fn systems(pages: &[Page], count: impl Fn(PieceId) -> usize) -> Vec<System> {
    let mut systems: Vec<System> = Vec::new();
    for page in pages {
        let mut last = None;
        for area in &page.measures {
            let place = (area.piece, area.top_left.y);
            if last == Some(place) {
                continue;
            }
            last = Some(place);
            let end = count(area.piece);
            if let Some(before) = systems.last_mut()
                && before.piece == area.piece
            {
                // Also counts what a long rest stands for.
                before.measures.end = area.index;
            }
            systems.push(System {
                piece: area.piece,
                measures: area.index..end,
            });
        }
    }
    systems
}

/// Where systems start, and what comes after them, once measures moved to the
/// system before.
fn moved_up(before: &Range<usize>, own: &Range<usize>, last: usize) -> (Vec<usize>, usize) {
    let mut starts = vec![before.start];
    if last + 1 < own.end {
        starts.push(last + 1);
    }
    (starts, own.end)
}

/// The same for measures that move to the system after, or to a new one.
fn moved_down(
    own: &Range<usize>,
    after: Option<&Range<usize>>,
    first: usize,
) -> Option<(Vec<usize>, usize)> {
    let end = after.map_or(own.end, |after| after.end);
    if first == own.start {
        // All of it, which only makes sense when there is a system to join.
        return after.map(|_| (vec![own.start], end));
    }
    Some((vec![own.start, first], end))
}

impl App {
    /// The systems on the pages as they are now.
    pub(crate) fn systems(&mut self) -> Vec<System> {
        self.update_pages();
        let document = self.editor.document();
        let count = |piece| {
            document
                .piece(piece)
                .map_or(0, |piece| piece.measures.len())
        };
        systems(self.pages.all(), count)
    }

    /// The selected measures.
    fn chosen_measures(&self) -> Option<Work> {
        if !self.is_selecting() {
            return None;
        }
        let document = self.editor.document();
        let measures = self.selecting.region(&self.editor)?.measures(document);
        let (first, last) = (*measures.first()?, *measures.last()?);
        let mut pieces = document.pieces.iter();
        pieces.find_map(|piece| {
            Some(Work {
                piece: piece.id,
                measures: piece.measure_index(first)?..piece.measure_index(last)? + 1,
            })
        })
    }

    /// The selected measures, or else those of all pieces.
    fn measures_to_arrange(&self) -> Vec<Work> {
        if let Some(chosen) = self.chosen_measures() {
            return vec![chosen];
        }
        let document = self.editor.document();
        let excluded = |piece| {
            let own = document.layout(self.layout)?.pieces.get(&piece)?;
            Some(own.excluded)
        };
        let pieces = document.pieces.iter();
        let shown = pieces.filter(|piece| excluded(piece.id) != Some(true));
        shown
            .map(|piece| Work {
                piece: piece.id,
                measures: 0..piece.measures.len(),
            })
            .collect()
    }

    fn measure_at(&self, piece: PieceId, index: usize) -> Option<MeasureId> {
        let piece = self.editor.document().piece(piece)?;
        piece.measures.get(index).map(|measure| measure.id)
    }

    fn edit_layout(&mut self, edit: LayoutEdit) -> bool {
        self.edit(&Command::EditLayout {
            layout: self.layout,
            edit,
        })
    }

    /// Puts measures on systems that start at these.
    fn systems_from(&self, piece: PieceId, starts: &[usize], end: usize) -> LayoutEdit {
        let starts = starts.iter();
        LayoutEdit::Systems {
            starts: starts
                .filter_map(|&start| self.measure_at(piece, start))
                .collect(),
            until: self.measure_at(piece, end),
        }
    }

    /// Whether something in the Utilities menu has anything to work on.
    pub(crate) fn can_arrange(&self, action: Action) -> bool {
        if self.proof.is_some() {
            return false;
        }
        match action {
            Action::MeasuresUp | Action::MeasuresDown | Action::BreakPage => {
                self.tool == Tool::Selection && self.chosen_measures().is_some()
            }
            Action::InsertSystem | Action::DeleteSystem => self.has_system(),
            _ => true,
        }
    }

    pub(crate) fn arrange_measures(&mut self, action: Action) {
        if !self.can_arrange(action) {
            return;
        }
        match action {
            Action::FitMeasures => {
                let question = if self.chosen_measures().is_some() {
                    Question::MeasuresChosen
                } else {
                    Question::Measures
                };
                self.prompt = Some(Prompt::new(question, 4, MOST_MEASURES));
            }
            Action::LockSystems => self.lock_systems(),
            Action::UnlockSystems => self.unlock_systems(),
            Action::MeasuresUp => self.move_measures(true),
            Action::MeasuresDown => self.move_measures(false),
            Action::RenewLayout => {
                if self.edit_layout(LayoutEdit::Redo) {
                    self.news = Some(News::done("status-renewed", ""));
                }
            }
            Action::BreakPage => self.break_page(),
            Action::SpaceSystems => self.space_systems(),
            Action::InsertSystem => self.insert_system(),
            Action::DeleteSystem => self.delete_system(),
            Action::BlankPages => {
                let (question, now) = self.blank_pages();
                self.prompt = Some(Prompt::new(question, now, MOST_PAGES).or_zero());
            }
            _ => {}
        }
    }

    fn lock_systems(&mut self) {
        let systems = self.systems();
        let mut edits = Vec::new();
        for work in self.measures_to_arrange() {
            let own = systems.iter().filter(|system| {
                system.piece == work.piece
                    && system.measures.start < work.measures.end
                    && work.measures.start < system.measures.end
            });
            let own: Vec<_> = own.map(|system| system.measures.clone()).collect();
            let Some(end) = own.last().map(|last| last.end) else {
                continue;
            };
            let starts: Vec<usize> = own.iter().map(|system| system.start).collect();
            edits.push(self.systems_from(work.piece, &starts, end));
        }
        if self.edit_layout_all(edits) {
            self.news = Some(News::done("status-locked", ""));
        }
    }

    fn unlock_systems(&mut self) {
        let systems = self.systems();
        let work = self.measures_to_arrange();
        let starts = systems.iter().filter(|system| {
            work.iter().any(|work| {
                system.piece == work.piece
                    && system.measures.start < work.measures.end
                    && work.measures.start < system.measures.end
            })
        });
        let starts: Vec<_> = starts
            .filter_map(|system| self.measure_at(system.piece, system.measures.start))
            .collect();
        if self.edit_layout(LayoutEdit::Unlock(starts)) {
            self.news = Some(News::done("status-unlocked", ""));
            self.reveals = true;
        }
    }

    /// Moves the selected measures, and those before them on the line, to the
    /// system before. Or them and those after them to the system after.
    fn move_measures(&mut self, up: bool) {
        let Some(work) = self.chosen_measures() else {
            return;
        };
        let systems = self.systems();
        let (first, last) = (work.measures.start, work.measures.end - 1);
        let holder = if up { last } else { first };
        let index = systems
            .iter()
            .position(|system| system.piece == work.piece && system.measures.contains(&holder));
        let Some(index) = index else {
            return;
        };
        let own = &systems[index].measures;
        let other = if up {
            index.checked_sub(1)
        } else {
            index.checked_add(1)
        };
        let other = other
            .and_then(|other| systems.get(other))
            .filter(|other| other.piece == work.piece)
            .map(|other| &other.measures);
        let moved = if up {
            other.map(|before| moved_up(before, own, last))
        } else {
            moved_down(own, other, first)
        };
        if let Some((starts, end)) = moved {
            let edit = self.systems_from(work.piece, &starts, end);
            self.reveals |= self.edit_layout(edit);
        }
    }

    /// Whether the first selected measure starts a page because someone asked.
    pub(crate) fn breaks_page(&self) -> bool {
        let start = || {
            let work = self.chosen_measures()?;
            let measure = self.measure_at(work.piece, work.measures.start)?;
            let layout = self.editor.document().layout(self.layout)?;
            Some(layout.pieces.get(&work.piece)?.systems.get(&measure)?.start)
        };
        start() == Some(SystemStart::Page)
    }

    fn break_page(&mut self) {
        let start = if self.breaks_page() {
            SystemStart::Auto
        } else {
            SystemStart::Page
        };
        let work = self.chosen_measures();
        let measure = work.and_then(|work| self.measure_at(work.piece, work.measures.start));
        if let Some(measure) = measure
            && self.edit_layout(LayoutEdit::Break(measure, start))
        {
            self.reveals = true;
        }
    }

    /// Where blank pages would go, and how many there are.
    fn blank_pages(&self) -> (Question, u32) {
        let layout = self.editor.document().layout(self.layout);
        let Some(work) = self.chosen_measures() else {
            let count = layout.map_or(0, |layout| layout.blank_pages_after);
            return (Question::BlankPagesAfter, count.into());
        };
        let count = || {
            let measure = self.measure_at(work.piece, work.measures.start)?;
            let own = layout?.pieces.get(&work.piece)?;
            Some(own.systems.get(&measure)?.blank_pages)
        };
        (Question::BlankPagesBefore, count().unwrap_or(0).into())
    }

    /// Acts on the number that someone typed.
    pub(crate) fn arrange_with(&mut self, question: Question, number: u32) {
        match question {
            Question::Measures | Question::MeasuresChosen => {
                let mut edits = Vec::new();
                for work in self.measures_to_arrange() {
                    let last = work.measures.end.saturating_sub(1);
                    let from = self.measure_at(work.piece, work.measures.start);
                    let Some((from, to)) = from.zip(self.measure_at(work.piece, last)) else {
                        continue;
                    };
                    edits.push(LayoutEdit::FitMeasures {
                        from,
                        to,
                        count: number as usize,
                    });
                }
                self.reveals |= self.edit_layout_all(edits);
            }
            Question::BlankPagesBefore | Question::BlankPagesAfter => {
                let work = self.chosen_measures();
                let work = work.filter(|_| question == Question::BlankPagesBefore);
                let before = work.and_then(|work| self.measure_at(work.piece, work.measures.start));
                self.edit_layout(LayoutEdit::BlankPages {
                    before,
                    count: u16::try_from(number).unwrap_or(u16::MAX),
                });
            }
            Question::Zoom | Question::Page => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_move_with_those_between_them_and_the_other_system() {
        assert_eq!(moved_up(&(0..4), &(4..8), 4), (vec![0, 5], 8));
        assert_eq!(moved_up(&(0..4), &(4..8), 7), (vec![0], 8), "all of them");
        assert_eq!(moved_down(&(0..4), Some(&(4..8)), 3), Some((vec![0, 3], 8)));
        assert_eq!(moved_down(&(0..4), Some(&(4..8)), 0), Some((vec![0], 8)));
        assert_eq!(
            moved_down(&(4..8), None, 6),
            Some((vec![4, 6], 8)),
            "a new one"
        );
        assert_eq!(moved_down(&(4..8), None, 4), None);
    }
}

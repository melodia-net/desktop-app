//! The Selection tool: choosing a region with the mouse and the keyboard, and
//! what the Edit menu does with it.

use std::sync::Arc;

use egui::{Context, Event, Key};
use melodia_edit::{Clip, Command, Corner, Editor, Extend, Refusal, Region, Selection, Stretch};
use melodia_engrave::Page;
use melodia_model::StaffId;

use crate::{
    App, NAME,
    action::Action,
    canvas::{Gesture, Pointer, Spot, Touch},
    feature::{Feature, Hands},
    ink::{self, Ink},
    keys::digit,
    shortcuts::Shortcuts,
    tool::Tool,
};

/// What is selected, and what was copied.
#[derive(Default)]
pub(crate) struct Selecting {
    selection: Option<Selection>,
    /// The selection before the last click, for when it becomes a double-click.
    before: Option<Selection>,
    drag: Option<Drag>,
    clip: Option<Arc<Clip>>,
    /// The staves of the open part. Nothing when all of them are shown.
    shown: Option<Vec<StaffId>>,
}

enum Drag {
    /// Selects from where it began.
    Select,
    /// Takes the selected music to where it ends.
    Carry(Arc<Clip>),
}

/// What a key does with the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Extend(Extend),
    Run(Action),
    Escape,
}

impl Selecting {
    /// The selected region, if it is still in the score.
    pub(crate) fn region(&self, editor: &Editor) -> Option<Region> {
        let mut region = self.selection?.region(editor.document())?;
        // Nobody wants to change music of other parts without seeing it.
        if let Some(shown) = &self.shown {
            region.staves.retain(|staff| shown.contains(staff));
        }
        (!region.staves.is_empty()).then_some(region)
    }

    /// Keeps to the staves of a part.
    pub(crate) fn show_only(&mut self, staves: Option<Vec<StaffId>>) {
        self.shown = staves;
    }

    /// The end of the selection that moves.
    pub(crate) fn focus(&self) -> Option<Stretch> {
        Some(self.selection?.focus)
    }

    /// Lets go of a score that is closed. What was copied from it stays.
    pub(crate) fn forget(&mut self) {
        (self.selection, self.before, self.drag) = (None, None, None);
    }

    /// Where the music that is being dragged would go.
    pub(crate) fn target(&self, editor: &Editor, spot: Option<Corner>) -> Option<Region> {
        let Some(Drag::Carry(clip)) = &self.drag else {
            return None;
        };
        let region = self.region(editor)?;
        let at = landing(editor, &region, spot?)?;
        clip.region_at(editor.document(), at)
    }
}

/// Where a region goes when it is put at a place. Whole measures go to the
/// start of a measure.
fn landing(editor: &Editor, region: &Region, corner: Corner) -> Option<Corner> {
    let document = editor.document();
    let stretch = if region.is_whole_measures(document) {
        Stretch::measure(document, corner.staff, corner.measure)?
    } else {
        Stretch::at(document, corner)?
    };
    Some(Corner {
        at: stretch.from,
        ..corner
    })
}

/// Takes the keys that work on a selection.
pub(crate) fn pressed(ctx: &Context, shortcuts: &Shortcuts) -> Vec<Press> {
    ctx.input_mut(|input| {
        let mut all = Vec::new();
        input.events.retain(|event| {
            let press = match event {
                // The window makes these from Ctrl+C, X and V.
                Event::Copy => Some(Press::Run(Action::Copy)),
                Event::Cut => Some(Press::Run(Action::Cut)),
                Event::Paste(_) | Event::PasteImage(_) => Some(Press::Run(Action::Paste)),
                Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat,
                    modifiers,
                } => {
                    let press = shortcuts.meaning(*key, *physical_key, *modifiers);
                    // Only growing and moving go on while a key is held.
                    let goes_on = match press {
                        Some(Press::Extend(_)) => true,
                        Some(Press::Run(action)) => matches!(
                            action,
                            Action::StepUp
                                | Action::StepDown
                                | Action::OctaveUp
                                | Action::OctaveDown
                        ),
                        _ => false,
                    };
                    if *repeat && press.is_some() && !goes_on {
                        return false;
                    }
                    press
                }
                _ => None,
            };
            all.extend(press);
            press.is_none()
        });
        all
    })
}

pub(crate) fn meaning(
    key: Key,
    physical: Option<Key>,
    modifiers: egui::Modifiers,
) -> Option<Press> {
    let (ctrl, alt, shift) = (modifiers.command, modifiers.alt, modifiers.shift);
    if alt {
        return None;
    }
    // As in Simple Entry, digits go by their place.
    if !shift && let Some(digit) = digit(key, physical) {
        return Some(Press::Run(match digit {
            6 => Action::StepDown,
            7 => Action::StepUp,
            8 => Action::OctaveDown,
            9 => Action::OctaveUp,
            _ => return None,
        }));
    }
    let extend = match (key, ctrl, shift) {
        (Key::Escape, false, false) => return Some(Press::Escape),
        (Key::Backspace, false, false) => return Some(Press::Run(Action::Clear)),
        (Key::Delete, false, false) => return Some(Press::Run(Action::DeleteMeasures)),
        (Key::ArrowUp, false, false) => return Some(Press::Run(Action::MeasuresUp)),
        (Key::ArrowDown, false, false) => return Some(Press::Run(Action::MeasuresDown)),
        (Key::L, false, false) => return Some(Press::Run(Action::LockSystems)),
        (Key::U, false, false) => return Some(Press::Run(Action::UnlockSystems)),
        (Key::ArrowLeft, false, true) => Extend::Left,
        (Key::ArrowRight, false, true) => Extend::Right,
        (Key::ArrowLeft, true, true) => Extend::MeasureLeft,
        (Key::ArrowRight, true, true) => Extend::MeasureRight,
        (Key::ArrowUp, false, true) => Extend::Up,
        (Key::ArrowDown, false, true) => Extend::Down,
        (Key::Home, false, true) => Extend::Start,
        (Key::End, false, true) => Extend::End,
        (Key::PageUp, false, true) => Extend::Top,
        (Key::PageDown, false, true) => Extend::Bottom,
        _ => return None,
    };
    Some(Press::Extend(extend))
}

pub(crate) const FEATURE: Feature = Feature {
    hands: Some(Hands {
        tools: &[Tool::Selection],
        knows_keypad: false,
        pointer: |_| Pointer::Choose,
        press: App::press_selecting,
        touch: App::touch_selection,
        draw: App::draw_selection,
    }),
    forget: |app| app.selecting.forget(),
    ..Feature::NONE
};

impl App {
    /// Whether keys and clicks select.
    pub(crate) fn is_selecting(&self) -> bool {
        (self.tool == Tool::Selection && self.proof.is_none()) || self.is_signing()
    }

    fn select(&mut self, selection: Option<Selection>) {
        self.selecting.selection = selection;
        self.refusal = None;
    }

    /// Takes the keys of this frame.
    pub(crate) fn press_selecting(&mut self, ctx: &Context) {
        for press in pressed(ctx, &self.preferences.shortcuts) {
            self.stay();
            self.press_selected(ctx, press);
        }
    }

    pub(crate) fn draw_selection(&self, pages: &[Page], hovered: Option<Spot>) -> Vec<Ink> {
        let (document, selecting) = (self.editor.document(), &self.selecting);
        let region = selecting.region(&self.editor);
        let corner = hovered.and_then(|spot| ink::corner(document, pages, spot));
        let target = selecting.target(&self.editor, corner);
        ink::of_selection(document, pages, region.as_ref(), target.as_ref())
    }

    fn press_selected(&mut self, ctx: &Context, press: Press) {
        match press {
            Press::Escape => self.select(None),
            // Someone who deletes in these tools means the clef, not the music.
            Press::Run(Action::Clear | Action::DeleteMeasures) if self.is_signing() => {
                self.unsign();
            }
            // These keys mean something else there.
            Press::Run(
                Action::MeasuresUp
                | Action::MeasuresDown
                | Action::LockSystems
                | Action::UnlockSystems,
            ) if self.is_signing() => {}
            Press::Run(action) => self.run(ctx, action),
            Press::Extend(how) => {
                let Some(selection) = self.selecting.selection else {
                    return;
                };
                let grown = selection.extended(self.editor.document(), how);
                if grown.is_some() {
                    self.select(grown);
                    self.reveals = true;
                }
            }
        }
    }

    /// Where on the staves a point is.
    fn corner(&self, spot: Spot) -> Option<Corner> {
        ink::corner(self.editor.document(), self.shown(), spot)
    }

    pub(crate) fn touch_selection(&mut self, touch: Touch) {
        let corner = touch.spot.and_then(|spot| self.corner(spot));
        let modifiers = touch.modifiers;
        match touch.gesture {
            Gesture::Click => self.click_selection(touch, corner),
            Gesture::DoubleClick => self.widen(corner),
            Gesture::Start => {
                let region = self.selecting.region(&self.editor);
                let clip = region.zip(corner).and_then(|(region, corner)| {
                    let carries = !modifiers.shift
                        && !self.is_signing()
                        && is_in(&region, &self.editor, corner);
                    carries.then(|| Clip::copy(self.editor.document(), &region))?
                });
                if let Some(clip) = clip {
                    self.selecting.drag = Some(Drag::Carry(Arc::new(clip)));
                } else {
                    self.selecting.drag = Some(Drag::Select);
                    let stretch = self.stretch(corner, modifiers.shift);
                    self.select(stretch.map(Selection::new));
                }
            }
            Gesture::Move => {
                if let Some(Drag::Select) = self.selecting.drag {
                    let Some(stretch) = self.stretch(corner, modifiers.shift) else {
                        return;
                    };
                    let old = self.selecting.selection;
                    let mut new = old.unwrap_or(Selection::new(stretch));
                    new.focus = stretch;
                    if modifiers.shift {
                        let whole = new.whole_measures(self.editor.document());
                        new = whole.unwrap_or(new);
                    }
                    self.select(Some(new));
                }
            }
            Gesture::Menu => {}
            Gesture::End => {
                let drag = self.selecting.drag.take();
                if let (Some(Drag::Carry(clip)), Some(corner)) = (drag, corner) {
                    self.carry(&clip, corner, modifiers.alt);
                }
            }
        }
    }

    fn stretch(&self, corner: Option<Corner>, whole: bool) -> Option<Stretch> {
        let (document, corner) = (self.editor.document(), corner?);
        if whole {
            return Stretch::measure(document, corner.staff, corner.measure);
        }
        Stretch::at(document, corner)
    }

    fn click_selection(&mut self, touch: Touch, corner: Option<Corner>) {
        self.selecting.before = self.selecting.selection;
        let Some(corner) = corner else {
            let document = self.editor.document();
            let spot = touch.spot;
            let staff = spot.and_then(|spot| ink::staff_right_of(document, self.shown(), spot));
            let all = staff.and_then(|(piece, staff)| {
                let piece = document.pieces.iter().find(|own| own.id == piece)?;
                let mut all = Selection::all(piece)?;
                (all.anchor.staff, all.focus.staff) = (staff, staff);
                Some(all)
            });
            self.select(all);
            return;
        };
        let region = self.selecting.region(&self.editor);
        if touch.modifiers.command
            && !self.is_signing()
            && let Some(clip) = region.and_then(|it| Clip::copy(self.editor.document(), &it))
        {
            self.carry(&Arc::new(clip), corner, false);
            return;
        }
        let Some(measure) = self.stretch(Some(corner), true) else {
            return;
        };
        let document = self.editor.document();
        let selection = match self.selecting.selection {
            Some(old) if touch.modifiers.shift && old.region(document).is_some() => {
                let new = Selection {
                    focus: measure,
                    ..old
                };
                new.whole_measures(document).unwrap_or(new)
            }
            _ => Selection::new(measure),
        };
        self.select(Some(selection));
    }

    /// A double-click makes a partial region whole measures, and those a stack
    /// of all staves.
    fn widen(&mut self, corner: Option<Corner>) {
        let document = self.editor.document();
        let holds = |selection: &Selection| {
            let region = selection.region(document);
            region
                .zip(corner)
                .is_some_and(|(region, corner)| is_in(&region, &self.editor, corner))
        };
        let clicked = self.selecting.before.filter(holds);
        let Some(selection) = clicked.or(self.selecting.selection) else {
            return;
        };
        let is_whole = selection
            .region(document)
            .is_some_and(|region| region.is_whole_measures(document));
        let wider = if is_whole {
            selection.all_staves(document)
        } else {
            selection.whole_measures(document)
        };
        self.select(wider);
    }

    pub(crate) fn selected(&self) -> Option<Region> {
        self.selecting.region(&self.editor)
    }

    /// Selects what the right button is on, unless it is selected already, and
    /// tells whether there is music.
    pub(crate) fn select_for_menu(&mut self, touch: Touch) -> bool {
        let Some(corner) = touch.spot.and_then(|spot| self.corner(spot)) else {
            return false;
        };
        let region = self.selected();
        if !region.is_some_and(|region| is_in(&region, &self.editor, corner)) {
            let measure = self.stretch(Some(corner), true);
            self.select(measure.map(Selection::new));
        }
        self.selected().is_some()
    }

    /// Selects the measure of a double-click, unless it is in what was selected.
    pub(crate) fn select_clicked(&mut self, touch: Touch) {
        let corner = touch.spot.and_then(|spot| self.corner(spot));
        let was_in = self.selecting.before.filter(|selection| {
            let region = selection.region(self.editor.document());
            region
                .zip(corner)
                .is_some_and(|(region, corner)| is_in(&region, &self.editor, corner))
        });
        if was_in.is_some() {
            self.select(was_in);
        }
    }

    /// Copies the selected music to another place, without the clipboard.
    fn carry(&mut self, clip: &Arc<Clip>, corner: Corner, inserts: bool) {
        let Some(region) = self.selecting.region(&self.editor) else {
            return;
        };
        let at = landing(&self.editor, &region, corner);
        if let Some(at) = at.filter(|at| region.start() != Some(*at) || inserts) {
            self.put(clip, at, inserts);
        }
    }

    fn put(&mut self, clip: &Arc<Clip>, at: Corner, inserts: bool) {
        let (clip, own) = (Arc::clone(clip), clip);
        let command = if inserts {
            Command::InsertClip { clip, at }
        } else {
            Command::Paste { clip, at }
        };
        // Inserted measures are new, and come before the one that was there.
        let place = |editor: &Editor| {
            let mut pieces = editor.document().pieces.iter();
            pieces.find_map(|piece| Some((piece.id, piece.measure_index(at.measure)?)))
        };
        let before = place(&self.editor);
        if self.edit(&command) {
            let measure = before.and_then(|(piece, index)| {
                let mut pieces = self.editor.document().pieces.iter();
                Some(pieces.find(|own| own.id == piece)?.measures.get(index)?.id)
            });
            let at = Corner {
                measure: measure.unwrap_or(at.measure),
                ..at
            };
            let region = own.region_at(self.editor.document(), at);
            self.select(region.and_then(|region| Selection::of(&region)));
            self.reveals = true;
        }
    }

    /// Changes the score, and tells whether that worked.
    pub(crate) fn edit(&mut self, command: &Command) -> bool {
        self.edit_all(std::slice::from_ref(command))
    }

    /// The same with several that are undone together.
    pub(crate) fn edit_all(&mut self, commands: &[Command]) -> bool {
        match self.editor.run_all(commands) {
            Ok(done) => {
                self.refusal = None;
                self.score_changed(done.changed);
                true
            }
            Err(refusal) => {
                self.refusal = Some(refusal);
                false
            }
        }
    }

    /// Whether the Edit menu has something to work on.
    pub(crate) fn can_edit(&self, action: Action) -> bool {
        if action == Action::SelectAll {
            return self.proof.is_none();
        }
        let selected = self
            .is_selecting()
            .then(|| self.selecting.region(&self.editor));
        let Some(region) = selected.flatten() else {
            return false;
        };
        match action {
            Action::Paste | Action::Insert => self.selecting.clip.is_some(),
            Action::DeleteMeasures => region.is_full_stack(self.editor.document()),
            _ => true,
        }
    }

    /// Does what an item of the Edit menu says.
    pub(crate) fn edit_selected(&mut self, ctx: &Context, action: Action) {
        if action == Action::SelectAll {
            if self.is_marking() {
                self.choose_all_marks();
            } else if self.can_edit(action) {
                if !self.is_selecting() {
                    self.pick_tool(Tool::Selection);
                }
                let all = self.editor.document().pieces.first();
                self.select(all.and_then(Selection::all));
            }
            return;
        }
        let region = self.selecting.region(&self.editor);
        let Some(region) = region.filter(|_| self.is_selecting()) else {
            return;
        };
        let document = self.editor.document();
        match action {
            Action::Copy | Action::Cut => {
                self.selecting.clip = Clip::copy(document, &region).map(Arc::new);
                // Ctrl+V only arrives while the clipboard holds some text.
                ctx.copy_text(NAME.to_owned());
                if action == Action::Cut {
                    self.remove(region);
                }
            }
            Action::Paste | Action::Insert => {
                if let (Some(clip), Some(at)) = (self.selecting.clip.clone(), region.start()) {
                    self.put(&clip, at, action == Action::Insert);
                }
            }
            Action::DeleteMeasures => self.remove(region),
            _ => {
                self.edit(&Command::Clear(region));
            }
        }
    }

    /// Takes whole measures out if all staves are selected, and otherwise leaves
    /// rests.
    fn remove(&mut self, region: Region) {
        let document = self.editor.document();
        if !region.is_full_stack(document) {
            self.edit(&Command::Clear(region));
            return;
        }
        let measures = region.measures(document);
        // Go on at the measure that follows.
        let piece = document.pieces.iter().find_map(|piece| {
            let index = piece.measure_index(region.from.0)?;
            Some((piece.id, index))
        });
        match self.editor.run(&Command::DeleteMeasures(measures)) {
            Ok(done) => {
                self.score_changed(done.changed);
                let next = piece.and_then(|(id, index)| {
                    let document = self.editor.document();
                    let piece = document.pieces.iter().find(|own| own.id == id)?;
                    let index = index.min(piece.measures.len().checked_sub(1)?);
                    let measure = piece.measures[index].id;
                    let staff = piece.staves.first()?.id;
                    let first = Stretch::measure(document, staff, measure)?;
                    Selection::new(first).all_staves(document)
                });
                self.select(next);
            }
            // A piece keeps at least one measure, so empty them all instead.
            Err(Refusal::NotPossible) => {
                self.edit(&Command::Clear(region));
            }
            Err(refusal) => self.refusal = Some(refusal),
        }
    }
}

fn is_in(region: &Region, editor: &Editor, corner: Corner) -> bool {
    region.staves.contains(&corner.staff)
        && region
            .part_of(editor.document(), corner.measure)
            .is_some_and(|(from, to)| from <= corner.at && corner.at < to)
}

#[cfg(test)]
mod tests {
    use egui::Modifiers;

    use super::*;

    #[test]
    fn digits_transpose_on_french_keyboards_too() {
        let down = Some(Press::Run(Action::OctaveDown));
        let none = Modifiers::NONE;
        assert_eq!(meaning(Key::Num8, Some(Key::Num8), none), down);
        assert_eq!(meaning(Key::Minus, Some(Key::Num8), none), down);
        // Without Num Lock, the keypad's 8 is an arrow.
        let up = Some(Press::Run(Action::MeasuresUp));
        assert_eq!(meaning(Key::ArrowUp, Some(Key::Num8), none), up);
        // Zooming keeps its keys.
        assert_eq!(
            meaning(Key::Num1, Some(Key::Num1), Modifiers::COMMAND),
            None
        );
    }
}

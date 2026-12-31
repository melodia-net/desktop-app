//! The Smart Shape tool: slurs, hairpins, octave lines, trills, pedals and
//! other lines, drawn from one note or moment to another.

use std::cmp::Ordering;

use melodia_edit::{
    Command, Corner, Mark, MarkEdit, NewLine, end_of, entry_at, joins_notes, look_up, next_note,
};
use melodia_model::{
    Anchor, Document, LineKind, LineStyle, MarkId, PedalStyle, Placement, Position, StaffId,
};

use crate::{
    App,
    canvas::Spot,
    ink::{self, MarkDrag},
    metatool::Meaning,
    tool::{SHAPES, Shape},
};

impl Shape {
    /// What it draws.
    pub(crate) fn kind(self) -> LineKind {
        let line = |text: Option<&str>, style, hook| LineKind::Text {
            text: text.map(Into::into),
            style,
            hook,
        };
        let words = |text| line(Some(text), LineStyle::Dashed, false);
        match self {
            Self::Slur => LineKind::Slur(LineStyle::Solid),
            Self::DashedSlur => LineKind::Slur(LineStyle::Dashed),
            Self::Crescendo => LineKind::Crescendo,
            Self::Diminuendo => LineKind::Diminuendo,
            Self::Octave => LineKind::Octave(1),
            Self::TwoOctaves => LineKind::Octave(2),
            Self::Trill => LineKind::Trill,
            Self::TrillExtension => line(None, LineStyle::Wavy, false),
            Self::Glissando => LineKind::Glissando(LineStyle::Wavy),
            Self::Pedal => LineKind::Pedal(PedalStyle::Symbols),
            Self::Line => line(None, LineStyle::Solid, false),
            Self::DashedLine => line(None, LineStyle::Dashed, false),
            Self::Bracket => line(None, LineStyle::Solid, true),
            Self::DashedBracket => line(None, LineStyle::Dashed, true),
            Self::CrescendoWords => words("cresc."),
            Self::DiminuendoWords => words("dim."),
            Self::Slower => words("rit."),
            Self::Faster => words("accel."),
        }
    }

    /// The key that draws it in Finale.
    const fn key(self) -> char {
        match self {
            Self::Slur => 'S',
            Self::DashedSlur => 'V',
            Self::Crescendo => ',',
            Self::Diminuendo => '.',
            Self::Octave => '8',
            Self::TwoOctaves => '1',
            Self::Trill => 'T',
            Self::TrillExtension => 'E',
            Self::Glissando => 'G',
            Self::Pedal => 'P',
            Self::Line => 'L',
            Self::DashedLine => 'D',
            Self::Bracket => 'K',
            Self::DashedBracket => 'Y',
            Self::CrescendoWords => 'J',
            Self::DiminuendoWords => 'I',
            Self::Slower => 'R',
            Self::Faster => 'A',
        }
    }

    /// The one on a key before someone assigns it.
    pub(crate) fn on_key(key: char) -> Option<Self> {
        SHAPES.iter().find_map(|item| match item.choice {
            crate::tool::Choice::Shape(shape) if shape.key() == key => Some(shape),
            _ => None,
        })
    }
}

/// Whether such a line covers the note at its end. Hairpins and pedals stop
/// before it.
const fn covers_end(kind: &LineKind) -> bool {
    !matches!(
        kind,
        LineKind::Crescendo | LineKind::Diminuendo | LineKind::Pedal(_)
    )
}

fn at_corner(at: Corner) -> Anchor {
    Anchor::Position(Position {
        staff: at.staff,
        measure: at.measure,
        at: at.at,
    })
}

fn staff_of(document: &Document, anchor: Anchor) -> Option<StaffId> {
    match anchor {
        Anchor::Position(position) => Some(position.staff),
        Anchor::Entry(entry) => Some(look_up(document, entry)?.0.staff),
    }
}

/// What shows where an end of a line will be.
fn mark_of(anchor: Anchor) -> MarkDrag {
    match anchor {
        Anchor::Entry(entry) => MarkDrag::ToEntry(entry),
        Anchor::Position(at) => MarkDrag::ToMoment(Corner {
            staff: at.staff,
            measure: at.measure,
            at: at.at,
        }),
    }
}

impl App {
    /// The shape that a drag draws: that of the held key, or the one picked in
    /// the palette.
    pub(crate) fn shape_at_hand(&self, held: Option<Meaning>) -> LineKind {
        match held {
            Some(Meaning::Line(kind)) => kind,
            _ => self.shape.kind(),
        }
    }

    fn start_at(&self, kind: &LineKind, spot: Spot) -> Option<Anchor> {
        if joins_notes(kind) {
            return self.entry_at(spot).map(Anchor::Entry);
        }
        let (document, pages) = (self.editor.document(), self.shown());
        ink::nearest(document, pages, spot).map(at_corner)
    }

    /// Where a line on a staff ends.
    fn end_at(&self, kind: &LineKind, spot: Spot, staff: StaffId) -> Option<Anchor> {
        if joins_notes(kind) {
            return self.entry_at(spot).map(Anchor::Entry);
        }
        let (document, pages) = (self.editor.document(), self.shown());
        // The mouse may come near other staves on the way.
        let on_staff = |at: Corner| Corner { staff, ..at };
        if !covers_end(kind) {
            return ink::nearest_end(document, pages, spot).map(|at| at_corner(on_staff(at)));
        }
        let at = on_staff(ink::nearest(document, pages, spot)?);
        Some(entry_at(document, at).map_or(at_corner(at), Anchor::Entry))
    }

    /// The line from one point to another. A click alone draws a short one.
    fn line_between(&self, kind: LineKind, from: Spot, to: Spot) -> Option<NewLine> {
        let (document, pages) = (self.editor.document(), self.shown());
        let start = self.start_at(&kind, from)?;
        let staff = staff_of(document, start)?;
        let mut end = self.end_at(&kind, to, staff)?;
        if joins_notes(&kind) {
            if let Anchor::Entry(entry) = start
                && start == end
            {
                end = Anchor::Entry(next_note(document, entry)?);
            }
        } else if let Anchor::Position(at) = start
            && start == end
        {
            // To the end of what is there.
            let at = Corner {
                staff: at.staff,
                measure: at.measure,
                at: at.at,
            };
            let entry = entry_at(document, at);
            let after = entry.and_then(|entry| end_of(document, entry));
            end = match after {
                Some(after) => at_corner(Corner { at: after.at, ..at }),
                None => at_corner(ink::end_of_measure(document, at)?),
            };
        }
        let side = ink::side(document, pages, from);
        let (kind, placement) = match (kind, side) {
            (LineKind::Octave(octaves), Ordering::Greater) => {
                (LineKind::Octave(-octaves.abs()), Placement::Auto)
            }
            (kind @ (LineKind::Crescendo | LineKind::Diminuendo), Ordering::Less) => {
                (kind, Placement::Above)
            }
            (kind @ (LineKind::Trill | LineKind::Text { .. }), Ordering::Greater) => {
                (kind, Placement::Below)
            }
            (kind, _) => (kind, Placement::Auto),
        };
        Some(NewLine {
            kind,
            start,
            end,
            placement,
        })
    }

    pub(crate) fn draw_line(&mut self, kind: LineKind, from: Spot, to: Spot) {
        if let Some(line) = self.line_between(kind, from, to) {
            self.edit(&Command::Draw(vec![line]));
        }
    }

    /// What a line that is being drawn looks like.
    pub(crate) fn preview_line(&self, kind: LineKind, from: Spot, to: Spot) -> Vec<MarkDrag> {
        let mut all = vec![MarkDrag::Stroke(from, to)];
        if let Some(line) = self.line_between(kind, from, to) {
            all.extend([mark_of(line.start), mark_of(line.end)]);
        }
        all
    }

    /// Where an end of a line would go.
    fn end_of_line(&self, id: MarkId, is_end: bool, to: Spot) -> Option<Anchor> {
        let Some(Mark::Line(line)) = self.mark(id) else {
            return None;
        };
        if is_end {
            let staff = staff_of(self.editor.document(), line.start)?;
            self.end_at(&line.kind, to, staff)
        } else {
            let staff = staff_of(self.editor.document(), line.end)?;
            Some(match self.start_at(&line.kind, to)? {
                Anchor::Position(at) => Anchor::Position(Position { staff, ..at }),
                entry @ Anchor::Entry(_) => entry,
            })
        }
    }

    pub(crate) fn preview_end(&self, id: MarkId, is_end: bool, to: Spot) -> Vec<MarkDrag> {
        let end = self.end_of_line(id, is_end, to);
        end.map(mark_of).into_iter().collect()
    }

    pub(crate) fn move_end(&mut self, id: MarkId, is_end: bool, to: Spot) {
        if let Some(anchor) = self.end_of_line(id, is_end, to) {
            let edit = if is_end {
                MarkEdit::Ends(None, Some(anchor))
            } else {
                MarkEdit::Ends(Some(anchor), None)
            };
            let marks = vec![id];
            self.edit(&Command::EditMarks { marks, edit });
        }
    }

    /// Puts lines on the other side of the staff, each by itself, or where they
    /// go without help.
    pub(crate) fn flip_lines(&mut self, lines: &[(MarkId, bool)], is_auto: bool) {
        let commands = [false, true].map(|is_above| {
            let own = lines.iter().filter(|(_, above)| *above == is_above);
            let side = match is_above {
                _ if is_auto => Placement::Auto,
                true => Placement::Below,
                false => Placement::Above,
            };
            Command::EditMarks {
                marks: own.map(|(id, _)| *id).collect(),
                edit: MarkEdit::Placement(side),
            }
        });
        let is_empty = |command: &Command| matches!(command, Command::EditMarks { marks, .. } if marks.is_empty());
        let commands: Vec<_> = commands
            .into_iter()
            .filter(|command| !is_empty(command))
            .collect();
        if !commands.is_empty() {
            self.edit_all(&commands);
        }
    }
}

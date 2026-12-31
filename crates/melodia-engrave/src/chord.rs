//! Notes, chords and rests: where their parts go around the stem.

use melodia_model::{
    AccidentalDisplay, Alteration, Element, Engraving, Entry, Fraction, Handle, Length, Note,
    NoteHead, NoteValue, Offset, StemDirection, Tremolo,
};
use melodia_text::{Anchor, Font, smufl};

use crate::ink::{Ink, Rect, STAFF_HEIGHT, font_for, sp, symbol_advance, symbol_box, y_of};
use crate::{Point, beam, strokes};

/// A notehead with its place.
#[derive(Clone, Debug)]
pub(crate) struct Head<'a> {
    pub(crate) note: &'a Note,
    /// Half spaces above the middle line.
    pub(crate) position: i32,
    pub(crate) symbol: char,
    /// Distance from the chord's own place.
    pub(crate) x: Length,
    /// How far it was moved down by hand.
    pub(crate) lowered: Length,
    pub(crate) accidental: Option<Accidental>,
}

/// A dot after a note or a rest.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dot {
    /// Its place, from the beat.
    pub(crate) at: Point,
    /// The head that it belongs to, by its place in the chord.
    head: usize,
}

/// An accidental with its place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Accidental {
    pub(crate) symbol: char,
    pub(crate) in_parentheses: bool,
    /// Distance from the beat to the left edge.
    pub(crate) x: Length,
    /// How far it was moved down by hand.
    pub(crate) lowered: Length,
}

/// The stem of a chord.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChordStem {
    pub(crate) up: bool,
    /// The middle of the stem, from the chord's own place.
    pub(crate) x: Length,
    /// The end at the notehead.
    pub(crate) base: Length,
    /// The free end.
    pub(crate) tip: Length,
}

/// A note, chord or rest, ready to be placed.
#[derive(Clone, Debug)]
pub(crate) struct Chord<'a> {
    pub(crate) entry: &'a Entry,
    pub(crate) layer: usize,
    pub(crate) at: Fraction,
    pub(crate) length: Fraction,
    /// The heads, from the lowest.
    pub(crate) heads: Vec<Head<'a>>,
    pub(crate) stem: Option<ChordStem>,
    /// The side that the voice keeps to when another one sounds as well.
    pub(crate) side: Option<bool>,
    /// The middle of a rest, in half spaces above the middle line.
    pub(crate) rest: Option<i32>,
    /// How far a rest was moved down by hand.
    pub(crate) lowered: Length,
    pub(crate) dots: Vec<Dot>,
    pub(crate) beamed: bool,
    /// Distance from the beat, when another voice is in the way.
    pub(crate) x: Length,
    /// Grace notes before it. Their distances are from this chord's beat.
    pub(crate) graces: Vec<Chord<'a>>,
    /// The beams of the grace notes, as ranges of `graces`.
    pub(crate) grace_beams: Vec<std::ops::Range<usize>>,
    pub(crate) size: u16,
    /// How far ledger lines stick out, when there is less room than usual.
    pub(crate) ledger_room: Option<Length>,
    pub(crate) is_hidden: bool,
    /// The rest of a chord whose main part is on another staff.
    pub(crate) is_extra: bool,
    /// The stem is drawn once the staves have their places.
    pub(crate) stem_waits: bool,
    /// It has one slash instead of its notes.
    pub(crate) is_rhythm: bool,
    /// Its staff shows no stems, flags or beams.
    pub(crate) is_stemless: bool,
    /// The number of lines of its staff.
    pub(crate) lines: u8,
}

impl<'a> Chord<'a> {
    pub(crate) fn new(entry: &'a Entry, layer: usize, at: Fraction, length: Fraction) -> Self {
        Self {
            entry,
            layer,
            at,
            length,
            heads: Vec::new(),
            stem: None,
            side: None,
            rest: None,
            lowered: Length::ZERO,
            dots: Vec::new(),
            beamed: false,
            x: Length::ZERO,
            graces: Vec::new(),
            grace_beams: Vec::new(),
            size: entry.size,
            ledger_room: None,
            is_hidden: entry.hidden,
            is_extra: false,
            stem_waits: false,
            is_rhythm: false,
            is_stemless: false,
            lines: 5,
        }
    }

    /// Leaves one slash in the middle of the staff, to show only the rhythm.
    pub(crate) fn show_rhythm(&mut self) {
        self.is_rhythm = true;
        self.graces.clear();
        self.heads.truncate(1);
        for head in &mut self.heads {
            head.position = 0;
            head.symbol = head_symbol(self.entry.duration.value, NoteHead::Slash);
        }
    }

    pub(crate) fn lowest(&self) -> i32 {
        self.heads.first().map_or(0, |head| head.position)
    }

    pub(crate) fn highest(&self) -> i32 {
        self.heads.last().map_or(0, |head| head.position)
    }

    /// The stem direction that suits the notes: away from the note that is
    /// farthest from the middle line, and down when it is a draw.
    pub(crate) fn wants_up(&self) -> bool {
        self.highest() + self.lowest() < 0
    }

    pub(crate) fn has_ledger_lines(&self, above: bool) -> bool {
        let beyond = if above {
            self.highest()
        } else {
            -self.lowest()
        };
        beyond >= self.first_ledger()
    }

    /// The staff position of the first ledger line. A staff without lines has
    /// none.
    fn first_ledger(&self) -> i32 {
        match i32::from(self.lines) {
            0 => i32::MAX,
            lines => lines + 1,
        }
    }

    /// The width of a normal notehead of this chord.
    pub(crate) fn head_width(&self) -> Length {
        let symbol = self
            .heads
            .first()
            .map_or(smufl::NOTEHEAD_BLACK, |head| head.symbol);
        symbol_advance(symbol, self.size)
    }

    /// Sets the stem direction, and with it the places of the heads.
    pub(crate) fn turn(&mut self, up: bool, engraving: &Engraving) {
        if self.heads.is_empty() {
            return;
        }
        let up = match self.entry.stem {
            StemDirection::Up => true,
            StemDirection::Down => false,
            StemDirection::Auto | StemDirection::Hidden => up,
        };
        let thickness = engraving.stem.scale(i32::from(self.size), 100);
        let width = self.head_width();
        // In a second, one head goes to the other side of the stem.
        let aside = if up {
            width - thickness
        } else {
            thickness - width
        };
        let mut before: Option<(i32, bool)> = None;
        let count = self.heads.len();
        for index in 0..count {
            // The head at the start of the stem is always on the usual side.
            let index = if up { index } else { count - 1 - index };
            let head = &mut self.heads[index];
            let displaced = before.is_some_and(|(position, displaced)| {
                (position - head.position).abs() < 2 && !displaced
            });
            head.x = if displaced { aside } else { Length::ZERO };
            before = Some((head.position, displaced));
        }
        let value = self.entry.duration.value;
        self.stem =
            (value.has_stem() && self.entry.stem != StemDirection::Hidden && !self.is_stemless)
                .then(|| self.usual_stem(up, engraving));
        if self.stem.is_none() {
            // Remember the side for ties and accents.
            self.side = self.side.or(Some(up));
        }
    }

    pub(crate) fn is_up(&self) -> bool {
        self.stem.map_or_else(
            || self.side.unwrap_or_else(|| self.wants_up()),
            |stem| stem.up,
        )
    }

    fn usual_stem(&self, up: bool, engraving: &Engraving) -> ChordStem {
        let scale = |length: Length| length.scale(i32::from(self.size), 100);
        let thickness = scale(engraving.stem);
        let (start, end) = if up {
            (self.lowest(), self.highest())
        } else {
            (self.highest(), self.lowest())
        };
        let start_head = if up {
            self.heads.first()
        } else {
            self.heads.last()
        };
        let symbol = start_head.map_or(smufl::NOTEHEAD_BLACK, |head| head.symbol);
        let font = Font::get(font_for(symbol));
        let anchor = if up { Anchor::StemUp } else { Anchor::StemDown };
        let unit = |units| scale(STAFF_HEIGHT).scale(units, font.units_per_em());
        let (x, base) = match font.anchor(symbol, anchor) {
            Some((x, y)) => (unit(x), y_of(start) - unit(y)),
            None if up => (symbol_advance(symbol, self.size), y_of(start)),
            None => (Length::ZERO, y_of(start)),
        };
        // Stems that point away from the staff may be shorter.
        let outwards = if up { end } else { -end };
        let usual = scale(engraving.stem_length);
        let shorter = sp(100).scale(outwards.max(0), 8);
        let flags = self.entry.duration.value.flags();
        let mut length = (usual - shorter).max(scale(engraving.stem_shortest));
        if flags > 0 && !self.beamed {
            length = length.max(scale(sp(325)));
        }
        length += scale(sp(75)) * i32::from(flags.saturating_sub(2));
        if let Some(Tremolo::Repeated(strokes)) = self.entry.tremolo {
            // Room for the strokes between the head and the flag.
            let extra = i32::from(strokes.min(5).saturating_sub(1)) * 2 + i32::from(flags);
            length += scale(sp(25)) * extra;
        }
        let tip = if up {
            // Stems of notes far below reach the middle line.
            (y_of(end) - length).min(if self.size == 100 {
                sp(200)
            } else {
                sp(100_000)
            })
        } else {
            (y_of(end) + length).max(if self.size == 100 {
                sp(200)
            } else {
                sp(-100_000)
            })
        };
        ChordStem {
            up,
            x: if up {
                x - thickness / 2
            } else {
                x + thickness / 2
            },
            base,
            tip,
        }
    }

    /// What the beam of this chord needs to know.
    pub(crate) fn beam_stem(&self, x: Length) -> Option<beam::Stem> {
        let stem = self.stem?;
        let near = if stem.up {
            self.highest()
        } else {
            self.lowest()
        };
        Some(beam::Stem {
            x: x + self.x + stem.x,
            note: y_of(near),
            beams: self.entry.duration.value.flags(),
        })
    }

    /// Places the dots to the right of the heads, or of `clear` if that is
    /// farther.
    pub(crate) fn add_dots(&mut self, clear: Length, engraving: &Engraving) {
        self.dots.clear();
        let count = i32::from(self.entry.duration.dots);
        if count == 0 {
            return;
        }
        // Each with the head that it belongs to.
        let mut places: Vec<(i32, usize)> = Vec::new();
        let start = if let Some(rest) = self.rest {
            // Rests have their dot in the space above the middle.
            places.push((rest + i32::from(rest.rem_euclid(2) == 0), 0));
            self.x + self.rest_width()
        } else {
            // A dot is in a space: its own, or the one above a line. The lower
            // of two voices uses the one below.
            let below = self.side == Some(false);
            for (number, head) in self.heads.iter().enumerate().rev() {
                let is_taken = |place| places.iter().any(|own| own.0 == place);
                let on_line = head.position.rem_euclid(2) == 0;
                let mut place = head.position + if on_line && !below { 1 } else { 0 };
                if on_line && below {
                    place -= 1;
                }
                if is_taken(place) {
                    place -= 2;
                }
                if !is_taken(place) {
                    places.push((place, number));
                }
            }
            let heads = self.heads.iter().map(|head| head.x).max();
            let mut start = self.x + heads.unwrap_or_default() + self.head_width();
            // An upward flag leaves no room beside it.
            if let Some(stem) = self.stem
                && stem.up
                && !self.beamed
                && self.entry.duration.value.flags() > 0
                && self.highest() > self.lowest() - 1
            {
                let flag = flag_box(self.entry.duration.value, true, self.size);
                let flag_bottom = stem.tip + flag.bottom;
                if places.iter().any(|&(place, _)| y_of(place) < flag_bottom) {
                    start = start.max(self.x + stem.x + flag.right);
                }
            }
            start
        };
        let gap = engraving.dot_gap.scale(i32::from(self.size), 100);
        let dot = symbol_box(smufl::AUGMENTATION_DOT, self.size);
        let first = start.max(clear) + gap - dot.left;
        for (place, head) in places {
            for number in 0..count {
                let at = Point {
                    x: first + (dot.width() + sp(25)) * number,
                    y: y_of(place),
                };
                self.dots.push(Dot { at, head });
            }
        }
    }

    /// Moves its parts as it was done by hand, except the stem.
    pub(crate) fn follow(&mut self, by_hand: impl Fn(Element) -> Option<Offset>) {
        if let Some(by) = by_hand(Element::Entry(self.entry.id)) {
            self.move_by(by.x);
            // The height of a note is its pitch.
            if self.rest.is_some() {
                self.lowered += by.y;
                self.dots.iter_mut().for_each(|dot| dot.at.y += by.y);
            }
        }
        for (number, head) in self.heads.iter_mut().enumerate() {
            if let Some(by) = by_hand(Element::Note(head.note.id)) {
                head.x += by.x;
                head.lowered += by.y;
            }
            if let Some(accidental) = &mut head.accidental
                && let Some(by) = by_hand(Element::Accidental(head.note.id))
            {
                accidental.x += by.x;
                accidental.lowered += by.y;
            }
            let own = self.dots.iter_mut().filter(|dot| dot.head == number);
            if self.entry.duration.dots > 0
                && let Some(by) = by_hand(Element::Dots(head.note.id))
            {
                own.for_each(|dot| dot.at = dot.at.moved(by));
            }
        }
    }

    /// Moves the stem and its ends as it was done by hand.
    pub(crate) fn follow_stem(&mut self, by_hand: impl Fn(Element, Handle) -> Option<Offset>) {
        let element = Element::Stem(self.entry.id);
        if let Some(stem) = &mut self.stem {
            let of = |handle| by_hand(element, handle).unwrap_or_default();
            stem.x += of(Handle::Whole).x;
            stem.base += of(Handle::Start).y;
            stem.tip += of(Handle::End).y;
        }
    }

    /// Moves it with everything that is measured from the beat.
    fn move_by(&mut self, x: Length) {
        self.x += x;
        for dot in &mut self.dots {
            dot.at.x += x;
        }
        for head in &mut self.heads {
            if let Some(accidental) = &mut head.accidental {
                accidental.x += x;
            }
        }
        for grace in &mut self.graces {
            grace.move_by(x);
        }
    }

    pub(crate) fn rest_symbol(&self) -> char {
        rest_symbol(self.entry.duration.value)
    }

    /// Moves a rest under a beam away from it, by whole spaces.
    pub(crate) fn move_rest_from(&mut self, beam: &[Rect], x: Length, stems_up: bool) {
        let Some(usual) = self.rest else {
            return;
        };
        if self.entry.rest_position.is_some() {
            return;
        }
        let mut position = usual;
        let own = symbol_box(self.rest_symbol(), self.size).moved(x + self.x, Length::ZERO);
        let near = beam
            .iter()
            .filter(|area| area.left < own.right && area.right > own.left);
        let clear = sp(25);
        if stems_up {
            let Some(edge) = near.map(|area| area.bottom).max() else {
                return;
            };
            while y_of(position) + own.top < edge + clear {
                position -= 2;
            }
        } else {
            let Some(edge) = near.map(|area| area.top).min() else {
                return;
            };
            while y_of(position) + own.bottom > edge - clear {
                position += 2;
            }
        }
        self.rest = Some(position);
        for dot in &mut self.dots {
            dot.at.y += y_of(position) - y_of(usual);
        }
    }

    fn rest_width(&self) -> Length {
        symbol_box(self.rest_symbol(), self.size).right
    }

    /// The boxes that other notes must stay clear of, from the beat.
    pub(crate) fn boxes(&self, engraving: &Engraving) -> Vec<Rect> {
        let mut ink = Boxes(Vec::new());
        // Ledger lines get shorter before notes get further apart.
        let short = Engraving {
            ledger_extension: sp(5),
            ..engraving.clone()
        };
        self.draw_parts(&short, &mut ink, true);
        for grace in &self.graces {
            grace.draw_parts(&short, &mut ink, true);
        }
        let roll = strokes::roll_box(self, &ink.0);
        ink.0.extend(roll);
        ink.0
    }

    /// Draws everything except beams, at a place in the system.
    pub(crate) fn draw(&self, engraving: &Engraving, x: Length, ink: &mut Ink) -> Vec<Rect> {
        let mut pen = Drawing {
            ink,
            x,
            boxes: Vec::new(),
        };
        self.draw_parts(engraving, &mut pen, !self.stem_waits);
        if let Some(stem) = self.stem.filter(|_| self.stem_waits) {
            // It keeps its place free.
            let at = |y| Point {
                x: x + self.x + stem.x,
                y,
            };
            pen.boxes
                .push(line_box(at(stem.base), at(stem.tip), engraving.stem));
        }
        pen.boxes
    }

    /// Draws the stem with its flag and strokes, at a place in the system.
    pub(crate) fn draw_late_stem(&self, engraving: &Engraving, x: Length, ink: &mut Ink) {
        let mut pen = Drawing {
            ink,
            x,
            boxes: Vec::new(),
        };
        self.draw_stem(engraving, &mut pen);
    }

    fn draw_parts(&self, engraving: &Engraving, pen: &mut impl Pen, with_stem: bool) {
        if self.is_hidden {
            return;
        }
        let entry = Element::Entry(self.entry.id);
        let scale = |length: Length| length.scale(i32::from(self.size), 100);
        if let Some(rest) = self.rest {
            let at = Point {
                x: self.x,
                y: y_of(rest) + self.lowered,
            };
            pen.symbol(entry, self.rest_symbol(), at, self.size);
            let hangs = matches!(
                self.entry.duration.value,
                NoteValue::Whole | NoteValue::Half | NoteValue::Breve
            );
            if hangs && rest.abs() >= self.first_ledger() {
                // Outside the staff, these need a line to hold on to.
                let edge = symbol_box(self.rest_symbol(), self.size);
                pen.line(
                    entry,
                    Point {
                        x: self.x + edge.left - scale(engraving.ledger_extension),
                        y: at.y,
                    },
                    Point {
                        x: self.x + edge.right + scale(engraving.ledger_extension),
                        y: at.y,
                    },
                    engraving.ledger_line,
                );
            }
        }
        self.draw_ledger_lines(engraving, pen);
        for head in &self.heads {
            if let Some(accidental) = head.accidental {
                accidental.draw(head, self.size, pen);
            }
        }
        for head in &self.heads {
            if head.note.head == NoteHead::Hidden {
                continue;
            }
            let at = Point {
                x: self.x + head.x,
                y: y_of(head.position) + head.lowered,
            };
            pen.symbol(Element::Note(head.note.id), head.symbol, at, self.size);
        }
        for &dot in &self.dots {
            let head = self.heads.get(dot.head);
            let element = head.map_or(entry, |head| Element::Dots(head.note.id));
            pen.symbol(element, smufl::AUGMENTATION_DOT, dot.at, self.size);
        }
        if with_stem {
            self.draw_stem(engraving, pen);
        }
    }

    fn draw_stem(&self, engraving: &Engraving, pen: &mut impl Pen) {
        let scale = |length: Length| length.scale(i32::from(self.size), 100);
        if let Some(stem) = self.stem {
            let element = Element::Stem(self.entry.id);
            let x = self.x + stem.x;
            pen.line(
                element,
                Point { x, y: stem.base },
                Point { x, y: stem.tip },
                scale(engraving.stem),
            );
            let flags = self.entry.duration.value.flags();
            if flags > 0 && !self.beamed && !self.stem_waits {
                let at = Point {
                    x: x - scale(engraving.stem) / 2,
                    y: stem.tip,
                };
                let symbol = flag_symbol(self.entry.duration.value, stem.up);
                pen.symbol(element, symbol, at, self.size);
                if self.entry.grace.is_some_and(|grace| grace.slashed) && stem.up {
                    draw_slash(symbol, at, self.size, engraving, element, pen);
                }
            }
        }
        self.draw_strokes(engraving, pen);
    }

    /// Draws the strokes of a repeated note through its stem, or above a note
    /// without one.
    fn draw_strokes(&self, engraving: &Engraving, pen: &mut impl Pen) {
        let Some(Tremolo::Repeated(strokes @ 1..)) = self.entry.tremolo else {
            return;
        };
        let scale = |length: Length| length.scale(i32::from(self.size), 100);
        let symbol = smufl::nth(smufl::TREMOLO_1, u32::from(strokes.min(5) - 1));
        let own = symbol_box(symbol, self.size);
        let at = if let Some(stem) = self.stem {
            let flags = i32::from(self.entry.duration.value.flags());
            let taken = scale(engraving.beam + engraving.beam_gap) * flags;
            let half = scale(sp(50));
            let (near, end) = if stem.up {
                (y_of(self.highest()) - half, stem.tip + taken)
            } else {
                (y_of(self.lowest()) + half, stem.tip - taken)
            };
            Point {
                x: self.x + stem.x,
                y: (near + end) / 2,
            }
        } else {
            let above = y_of(self.highest()) - scale(sp(100));
            Point {
                x: self.x + self.head_width() / 2,
                y: above - own.bottom,
            }
        };
        pen.symbol(Element::Stem(self.entry.id), symbol, at, self.size);
    }

    fn draw_ledger_lines(&self, engraving: &Engraving, pen: &mut impl Pen) {
        let scale = |length: Length| length.scale(i32::from(self.size), 100);
        let usual = scale(engraving.ledger_extension);
        let extension = self.ledger_room.map_or(usual, |room| room.min(usual));
        let entry = Element::Entry(self.entry.id);
        for sign in [1, -1] {
            let farthest = self.heads.iter().map(|head| head.position * sign).max();
            for level in (self.first_ledger()..=farthest.unwrap_or(0)).step_by(2) {
                // As wide as the heads that are on it or beyond it.
                let beyond = self
                    .heads
                    .iter()
                    .filter(|head| head.position * sign >= level);
                let near = beyond.clone().map(|head| head.x).min();
                let far = beyond.map(|head| head.x).max();
                let (Some(near), Some(far)) = (near, far) else {
                    continue;
                };
                let y = y_of(level * sign);
                pen.line(
                    entry,
                    Point {
                        x: self.x + near - extension,
                        y,
                    },
                    Point {
                        x: self.x + far + self.head_width() + extension,
                        y,
                    },
                    engraving.ledger_line,
                );
            }
        }
    }
}

impl Accidental {
    fn draw(self, head: &Head<'_>, size: u16, pen: &mut impl Pen) {
        let element = Element::Accidental(head.note.id);
        let y = y_of(head.position) + self.lowered;
        let mut x = self.x;
        if self.in_parentheses {
            let symbol = smufl::ACCIDENTAL_PAREN_LEFT;
            pen.symbol(element, symbol, Point { x, y }, size);
            x += symbol_advance(symbol, size);
        }
        pen.symbol(element, self.symbol, Point { x, y }, size);
        if self.in_parentheses {
            x += symbol_advance(self.symbol, size);
            pen.symbol(element, smufl::ACCIDENTAL_PAREN_RIGHT, Point { x, y }, size);
        }
    }

    pub(crate) fn width(self, size: u16) -> Length {
        let mut width = symbol_box(self.symbol, size).right;
        if self.in_parentheses {
            width = symbol_advance(self.symbol, size)
                + symbol_advance(smufl::ACCIDENTAL_PAREN_LEFT, size)
                + symbol_advance(smufl::ACCIDENTAL_PAREN_RIGHT, size);
        }
        width
    }

    /// Boxes that follow the shape of the accidental, so that others can fit
    /// into its corners.
    fn boxes(self, x: Length, position: i32, size: u16) -> Vec<Rect> {
        let full = symbol_box(self.symbol, size).moved(x, y_of(position));
        if self.in_parentheses {
            return vec![Rect {
                left: x,
                right: x + self.width(size),
                ..full
            }];
        }
        let font = Font::get(font_for(self.symbol));
        let em = STAFF_HEIGHT.scale(i32::from(size), 100);
        let anchor = |anchor| {
            let (dx, dy) = font.anchor(self.symbol, anchor)?;
            let unit = |units| em.scale(units, font.units_per_em());
            Some((x + unit(dx), y_of(position) - unit(dy)))
        };
        // Each corner that is cut out makes the top or bottom band narrower.
        let mut middle = full;
        let mut bands = Vec::new();
        let corners = |left, right| (anchor(left), anchor(right));
        let (left, right) = corners(Anchor::CutOutNW, Anchor::CutOutNE);
        if left.is_some() || right.is_some() {
            let level = [left, right].into_iter().flatten().map(|(_, y)| y).max();
            let level = level.unwrap_or(full.top);
            bands.push(Rect {
                left: left.map_or(full.left, |(x, _)| x),
                right: right.map_or(full.right, |(x, _)| x),
                top: full.top,
                bottom: level,
            });
            middle.top = level;
        }
        let (left, right) = corners(Anchor::CutOutSW, Anchor::CutOutSE);
        if left.is_some() || right.is_some() {
            let level = [left, right].into_iter().flatten().map(|(_, y)| y).min();
            let level = level.unwrap_or(full.bottom);
            bands.push(Rect {
                left: left.map_or(full.left, |(x, _)| x),
                right: right.map_or(full.right, |(x, _)| x),
                top: level,
                bottom: full.bottom,
            });
            middle.bottom = level;
        }
        bands.push(middle);
        bands
    }
}

/// Places the accidentals of all chords on one beat, to the left of everything.
///
/// The highest comes first, then the lowest, then the next highest, and so on.
/// Each goes as far to the right as it fits.
pub(crate) fn stack_accidentals(chords: &mut [&mut Chord<'_>], engraving: &Engraving) {
    let mut taken: Vec<Rect> = Vec::new();
    for chord in chords.iter() {
        for head in &chord.heads {
            let area = symbol_box(head.symbol, chord.size);
            taken.push(area.moved(chord.x + head.x, y_of(head.position)));
        }
        if let Some(stem) = chord.stem {
            let x = chord.x + stem.x;
            taken.push(Rect::new(
                x,
                stem.base.min(stem.tip),
                x,
                stem.base.max(stem.tip),
            ));
        }
    }
    let mut waiting: Vec<(usize, usize, i32)> = Vec::new();
    for (index, chord) in chords.iter().enumerate() {
        for (number, head) in chord.heads.iter().enumerate() {
            if head.accidental.is_some() {
                waiting.push((index, number, head.position));
            }
        }
    }
    waiting.sort_by_key(|&(_, _, position)| -position);
    let mut from_top = true;
    let mut order = Vec::new();
    while !waiting.is_empty() {
        order.push(if from_top {
            waiting.remove(0)
        } else {
            waiting.remove(waiting.len() - 1)
        });
        from_top = !from_top;
    }
    for (chord, head, position) in order {
        let size = chords[chord].size;
        let Some(accidental) = &mut chords[chord].heads[head].accidental else {
            continue;
        };
        let gap = engraving.accidental_gap.scale(i32::from(size), 100);
        // Try every place where it would just touch something, from the right.
        let mut x = -accidental.width(size) - gap;
        loop {
            let own = accidental.boxes(x, position, size);
            let clash = own.iter().find_map(|own| {
                taken.iter().find_map(|other| {
                    let apart = own.bottom + sp(8) <= other.top
                        || other.bottom + sp(8) <= own.top
                        || own.right + gap <= other.left
                        || other.right <= own.left;
                    (!apart).then(|| own.right + gap - other.left)
                })
            });
            match clash {
                Some(overlap) => x -= overlap.max(Length::from_units(1)),
                None => {
                    taken.extend(own);
                    break;
                }
            }
        }
        accidental.x = x;
    }
}

/// Where parts of a chord go: into a drawing, or only into a list of boxes.
trait Pen {
    fn symbol(&mut self, element: Element, symbol: char, at: Point, size: u16);
    fn line(&mut self, element: Element, from: Point, to: Point, thickness: Length);
}

struct Boxes(Vec<Rect>);

fn line_box(from: Point, to: Point, thickness: Length) -> Rect {
    let half = thickness / 2;
    let upright = from.x == to.x;
    let (x, y) = if upright {
        (half, Length::ZERO)
    } else {
        (Length::ZERO, half)
    };
    Rect::new(
        from.x.min(to.x) - x,
        from.y.min(to.y) - y,
        from.x.max(to.x) + x,
        from.y.max(to.y) + y,
    )
}

impl Pen for Boxes {
    fn symbol(&mut self, _: Element, symbol: char, at: Point, size: u16) {
        self.0.push(symbol_box(symbol, size).moved(at.x, at.y));
    }

    fn line(&mut self, _: Element, from: Point, to: Point, thickness: Length) {
        self.0.push(line_box(from, to, thickness));
    }
}

struct Drawing<'i> {
    ink: &'i mut Ink,
    x: Length,
    boxes: Vec<Rect>,
}

impl Pen for Drawing<'_> {
    fn symbol(&mut self, element: Element, symbol: char, at: Point, size: u16) {
        let at = Point {
            x: at.x + self.x,
            y: at.y,
        };
        let area = self.ink.symbol(Some(element), symbol, at, size);
        self.boxes.push(area);
    }

    fn line(&mut self, element: Element, from: Point, to: Point, thickness: Length) {
        let moved = |point: Point| Point {
            x: point.x + self.x,
            y: point.y,
        };
        let (from, to) = (moved(from), moved(to));
        self.ink.line(Some(element), from, to, thickness);
        self.boxes.push(line_box(from, to, thickness));
    }
}

fn draw_slash(
    flag: char,
    at: Point,
    size: u16,
    engraving: &Engraving,
    element: Element,
    pen: &mut impl Pen,
) {
    let font = Font::get(font_for(flag));
    let em = STAFF_HEIGHT.scale(i32::from(size), 100);
    let point = |anchor| {
        let (x, y) = font.anchor(flag, anchor)?;
        Some(Point {
            x: at.x + em.scale(x, font.units_per_em()),
            y: at.y - em.scale(y, font.units_per_em()),
        })
    };
    if let (Some(from), Some(to)) = (point(Anchor::SlashStart), point(Anchor::SlashEnd)) {
        pen.line(element, from, to, engraving.stem);
    }
}

fn flag_symbol(value: NoteValue, up: bool) -> char {
    let index = shortness(value) * 2 + u32::from(!up);
    smufl::nth(smufl::FLAG_8TH_UP, index)
}

/// How many flags more than one. The font has at most eight in one symbol.
fn shortness(value: NoteValue) -> u32 {
    u32::from(value.flags().clamp(1, 8) - 1)
}

fn flag_box(value: NoteValue, up: bool, size: u16) -> Rect {
    symbol_box(flag_symbol(value, up), size)
}

pub(crate) fn rest_symbol(value: NoteValue) -> char {
    match value {
        NoteValue::Maxima | NoteValue::Longa => smufl::REST_LONGA,
        NoteValue::Breve => smufl::REST_DOUBLE_WHOLE,
        NoteValue::Whole => smufl::REST_WHOLE,
        NoteValue::Half => smufl::REST_HALF,
        NoteValue::Quarter => smufl::REST_QUARTER,
        short => smufl::nth(smufl::REST_8TH, shortness(short)),
    }
}

/// The staff position of a rest in a single voice. A whole rest hangs from the
/// line above the middle, or from the only one.
pub(crate) const fn rest_position(value: NoteValue, lines: u8) -> i32 {
    match value {
        NoteValue::Whole if lines != 1 => 2,
        _ => 0,
    }
}

pub(crate) fn head_symbol(value: NoteValue, head: NoteHead) -> char {
    let [whole, half, black] = match head {
        NoteHead::Normal | NoteHead::Hidden => [
            smufl::NOTEHEAD_WHOLE,
            smufl::NOTEHEAD_HALF,
            smufl::NOTEHEAD_BLACK,
        ],
        NoteHead::Cross => [
            smufl::NOTEHEAD_X_WHOLE,
            smufl::NOTEHEAD_X_HALF,
            smufl::NOTEHEAD_X_BLACK,
        ],
        NoteHead::Diamond => [
            smufl::NOTEHEAD_DIAMOND_WHOLE,
            smufl::NOTEHEAD_DIAMOND_HALF,
            smufl::NOTEHEAD_DIAMOND_BLACK,
        ],
        NoteHead::Triangle => [
            smufl::NOTEHEAD_TRIANGLE_WHOLE,
            smufl::NOTEHEAD_TRIANGLE_HALF,
            smufl::NOTEHEAD_TRIANGLE_BLACK,
        ],
        NoteHead::Slash => [
            smufl::NOTEHEAD_SLASH_WHOLE,
            smufl::NOTEHEAD_SLASH_HALF,
            smufl::NOTEHEAD_SLASH,
        ],
    };
    match value {
        NoteValue::Maxima | NoteValue::Longa | NoteValue::Breve if head == NoteHead::Normal => {
            smufl::NOTEHEAD_DOUBLE_WHOLE
        }
        NoteValue::Maxima | NoteValue::Longa | NoteValue::Breve | NoteValue::Whole => whole,
        NoteValue::Half => half,
        _ => black,
    }
}

/// The accidental that a note needs, given what is already in force.
pub(crate) fn needed_accidental(
    note: &Note,
    alteration: Alteration,
    in_force: Alteration,
    tied: bool,
) -> Option<Accidental> {
    let needed = alteration != in_force && !tied;
    let shown = match note.accidental {
        AccidentalDisplay::Auto => needed,
        AccidentalDisplay::Shown | AccidentalDisplay::Parenthesised => true,
        AccidentalDisplay::Hidden => false,
    };
    shown.then(|| Accidental {
        lowered: Length::ZERO,
        symbol: accidental_symbol(alteration),
        in_parentheses: note.accidental == AccidentalDisplay::Parenthesised,
        x: Length::ZERO,
    })
}

pub(crate) const fn accidental_symbol(alteration: Alteration) -> char {
    match alteration.in_quarter_tones() {
        i8::MIN..=-4 => smufl::ACCIDENTAL_DOUBLE_FLAT,
        -3 => smufl::ACCIDENTAL_THREE_QUARTER_FLAT,
        -2 => smufl::ACCIDENTAL_FLAT,
        -1 => smufl::ACCIDENTAL_QUARTER_FLAT,
        0 => smufl::ACCIDENTAL_NATURAL,
        1 => smufl::ACCIDENTAL_QUARTER_SHARP,
        2 => smufl::ACCIDENTAL_SHARP,
        3 => smufl::ACCIDENTAL_THREE_QUARTER_SHARP,
        4..=i8::MAX => smufl::ACCIDENTAL_DOUBLE_SHARP,
    }
}

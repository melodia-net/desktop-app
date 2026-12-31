//! Puts a line of measures on its staves.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::ops::Range;

use melodia_model::{
    Barline, Duration, Element, Fraction, GroupSymbol, Handle, Interval, Length, LineKind, MarkId,
    MeasureId, NoteValue, NumberedStaves, Offset, ShowNumbers, SpacingBy, StaffAttributes, StaffId,
    SystemSettings, SystemStart, TimeSignature, TimeSymbol,
};
use melodia_text::smufl;

use crate::Point;
use crate::bar::{Bar, Context, Sign, StaffState};
use crate::beam;
use crate::chord::{Chord, rest_position, rest_symbol};
use crate::excerpt::Cut;
use crate::ink::{Ink, Profile, Rect, Run, STAFF_HEIGHT, sp, symbol_box, text_box, y_of};
use crate::page::Size;
use crate::rests::{self, Joined};
use crate::signature::{BarlineLook, clef_box, draw_clef, draw_key, draw_time, key_width};
use crate::spacing::{
    Need, Row, Stop, StopKind, Stretch, Stretches, break_lines, space_by_time, space_for,
};
use crate::{PathStep, harmony, lyrics, words};

/// The room that a measure needs on a line.
#[derive(Clone, Copy, Default)]
pub(crate) struct Fit {
    natural: Length,
    least: Length,
    /// How much more it needs at the start of a line, for the clef and the key.
    opening: Length,
}

/// A piece whose measures are prepared but not yet on lines.
pub(crate) struct Score<'a> {
    pub(crate) context: Context<'a>,
    /// Prepared when they are first needed.
    bars: Vec<OnceCell<Bar<'a>>>,
    /// What the staves are in before each measure.
    pub(crate) states: Vec<Vec<StaffState>>,
    numbers: Vec<Option<i32>>,
    /// Lines and pages do not matter: everything goes on one endless line.
    is_endless: bool,
    /// The part of the piece that is shown, when it is not all.
    cut: Option<Cut>,
    /// What each measure has to do with long rests.
    pub(crate) joined: Vec<Joined>,
    /// How large the staves of each measure are in the system that was set last
    /// before it, in percent of their own size. Empty when that is all of it.
    system_sizes: Vec<Vec<u16>>,
}

/// A note, chord or rest with its place in the system.
pub(crate) struct Placed<'a> {
    pub(crate) measure: usize,
    /// When it starts, counted from the start of the piece.
    pub(crate) start: Fraction,
    /// Where its beat is.
    pub(crate) x: Length,
    pub(crate) chord: Chord<'a>,
    /// The beam it is under.
    pub(crate) beam: Option<usize>,
    /// How far dots and accents at it reach, below and above.
    pub(crate) reach: [Option<Length>; 2],
}

impl Placed<'_> {
    /// The middle of its noteheads.
    pub(crate) fn middle(&self) -> Length {
        let chord = &self.chord;
        if chord.rest.is_some() {
            return self.x + chord.x + symbol_box(chord.rest_symbol(), chord.size).right / 2;
        }
        self.x + chord.x + chord.head_width() / 2
    }

    /// The outermost height above or below, without accidentals and dots.
    pub(crate) fn edge(&self, above: bool) -> Length {
        let chord = &self.chord;
        if let Some(stem) = chord.stem
            && stem.up == above
        {
            return stem.tip;
        }
        self.head_edge(above)
    }

    /// The outermost height of its noteheads or its rest.
    pub(crate) fn head_edge(&self, above: bool) -> Length {
        let chord = &self.chord;
        if let Some(rest) = chord.rest {
            let own = symbol_box(chord.rest_symbol(), chord.size).moved(Length::ZERO, y_of(rest));
            return if above { own.top } else { own.bottom };
        }
        let half = if chord.is_rhythm { sp(100) } else { sp(50) };
        let half = half.scale(i32::from(chord.size), 100);
        if above {
            y_of(chord.highest()) - half
        } else {
            y_of(chord.lowest()) + half
        }
    }
}

/// A staff in a system. Heights are from its top line. Everything on it is
/// measured as if it had full size, except its own place.
pub(crate) struct StaffDrawing<'a> {
    pub(crate) id: StaffId,
    /// Its place among all staves.
    index: usize,
    size: Size,
    pub(crate) notes: Vec<Placed<'a>>,
    pub(crate) ink: Ink,
    /// What stands here for the whole system, at full size.
    pub(crate) full_ink: Ink,
    pub(crate) above: Profile,
    pub(crate) below: Profile,
    /// The height of its top line in the system.
    pub(crate) top: Length,
}

impl StaffDrawing<'_> {
    /// Its place among all staves.
    pub(crate) const fn index(&self) -> usize {
        self.index
    }

    /// Keeps others away from an area.
    pub(crate) fn block(&mut self, area: Rect) {
        self.above.add(area);
        self.below.add(area);
    }

    pub(crate) const fn size(&self) -> Size {
        self.size
    }

    /// The distance between its outer lines in the system.
    pub(crate) fn height(&self) -> Length {
        self.size().on_paper(STAFF_HEIGHT)
    }

    /// The outline of what is above or below it, as large as in the system.
    pub(crate) fn outline(&self, above: bool) -> Cow<'_, Profile> {
        let own = self.profile(above);
        match self.size() {
            Size::FULL => Cow::Borrowed(own),
            size => Cow::Owned(own.map(|length| size.on_paper(length))),
        }
    }

    pub(crate) const fn profile(&self, above: bool) -> &Profile {
        if above { &self.above } else { &self.below }
    }
}

/// A line of measures. Heights are from the top line of the first staff, and
/// distances from the left edge of the staves.
pub(crate) struct System<'a> {
    pub(crate) measures: Range<usize>,
    pub(crate) width: Length,
    /// Whether a line starts and ends here. In between, an endless line goes on.
    starts_line: bool,
    ends_line: bool,
    pub(crate) staves: Vec<StaffDrawing<'a>>,
    /// Where the beats are, by the time from the start of the piece.
    pub(crate) columns: Vec<(Fraction, Length)>,
    /// Where each measure ends, at the left of its barline.
    pub(crate) ends: Vec<Length>,
    /// Where each barline ends, at its right.
    pub(crate) closes: Vec<Length>,
    /// Where the music starts, after the clef and signatures.
    pub(crate) music_start: Length,
    /// Where repeats start that are not part of a barline.
    repeats: Vec<Length>,
    /// Where time signatures are, by their measure.
    pub(crate) times: Vec<(usize, Length)>,
    pub(crate) ink: Ink,
}

impl System<'_> {
    /// Does something with all places measured as on staves of some size.
    pub(crate) fn at_size<T>(&mut self, size: Size, action: impl FnOnce(&mut Self) -> T) -> T {
        if size == Size::FULL {
            return action(self);
        }
        let columns = self.columns.clone();
        let lists = [self.ends.clone(), self.closes.clone(), self.repeats.clone()];
        let times = self.times.clone();
        let (start, width) = (self.music_start, self.width);
        let tops: Vec<Length> = self.staves.iter().map(|staff| staff.top).collect();
        let ink = std::mem::take(&mut self.ink);

        let own = |length: &mut Length| *length = size.in_music(*length);
        self.columns.iter_mut().for_each(|(_, x)| own(x));
        for list in [&mut self.ends, &mut self.closes, &mut self.repeats] {
            list.iter_mut().for_each(own);
        }
        self.times.iter_mut().for_each(|(_, x)| own(x));
        self.staves.iter_mut().for_each(|staff| own(&mut staff.top));
        own(&mut self.music_start);
        own(&mut self.width);
        let result = action(self);

        self.columns = columns;
        [self.ends, self.closes, self.repeats] = lists;
        self.times = times;
        (self.music_start, self.width) = (start, width);
        for (staff, top) in self.staves.iter_mut().zip(tops) {
            staff.top = top;
        }
        let added = std::mem::replace(&mut self.ink, ink);
        self.ink
            .append(added.scaled(size.0), Length::ZERO, Length::ZERO);
        result
    }

    /// Does something with the size of one of its staves.
    pub(crate) fn on_staff<T>(&mut self, index: usize, action: impl FnOnce(&mut Self) -> T) -> T {
        self.at_size(self.staves[index].size(), action)
    }

    /// Draws at the staves what belongs to the whole system, such as measure
    /// numbers. It has full size even at a small staff.
    pub(crate) fn at_full_size(&mut self, action: impl FnOnce(&mut Self)) {
        let turn = |system: &mut Self, to_paper: bool| {
            for staff in system
                .staves
                .iter_mut()
                .filter(|own| own.size != Size::FULL)
            {
                let size = staff.size;
                for profile in [&mut staff.above, &mut staff.below] {
                    *profile = profile.map(|length| match to_paper {
                        true => size.on_paper(length),
                        false => size.in_music(length),
                    });
                }
                std::mem::swap(&mut staff.ink, &mut staff.full_ink);
            }
        };
        turn(self, true);
        action(self);
        turn(self, false);
    }
}

/// The size of a staff that has some percent of its own size.
fn staff_size(attributes: &StaffAttributes, percent: u16) -> Size {
    let size = u32::from(attributes.size) * u32::from(percent) / 100;
    Size(u16::try_from(size.clamp(10, 400)).unwrap_or(100))
}

impl<'a> Score<'a> {
    /// Whether a mark was moved by hand.
    pub(crate) fn moved(&self, mark: MarkId) -> Option<Offset> {
        let context = &self.context;
        context
            .document
            .adjustment(context.layout, Element::Mark(mark), Handle::Whole)
    }

    /// Whether this layout shows an expression or a text.
    pub(crate) fn shows(&self, mark: MarkId) -> bool {
        !self.context.layout.hidden_marks.contains(&mark)
    }

    pub(crate) fn new(context: Context<'a>) -> Self {
        let piece = context.piece;
        let first = context.staves.iter().map(|&id| StaffState {
            clef: piece
                .staff(id)
                .map_or(melodia_model::Clef::TREBLE, |staff| staff.clef),
            key: None,
        });
        let mut state: Vec<StaffState> = first.collect();
        let states: Vec<Vec<StaffState>> = (0..piece.measures.len())
            .map(|index| {
                let before = state.clone();
                for (state, &staff) in state.iter_mut().zip(&context.staves) {
                    state.follow(&context, index, staff);
                }
                before
            })
            .collect();
        let numbers = piece.measure_numbers();
        let mut score = Self {
            joined: vec![Joined::No; states.len()],
            bars: states.iter().map(|_| OnceCell::new()).collect(),
            context,
            states,
            numbers,
            is_endless: false,
            system_sizes: Vec::new(),
            cut: None,
        };
        score.joined = rests::find(&score);
        score.system_sizes = score.find_system_sizes();
        score
    }

    /// The size of a staff in the system that starts at a measure, in percent of
    /// its own.
    fn size_in_system(&self, measure: usize, staff: usize) -> u16 {
        let own = self.settings(measure);
        let own = own.and_then(|own| own.staves.get(&self.context.staves[staff]));
        own.and_then(|own| own.size).unwrap_or(100)
    }

    fn find_system_sizes(&self) -> Vec<Vec<u16>> {
        let staves = 0..self.context.staves.len();
        let mut all = Vec::new();
        let mut now = vec![100; staves.len()];
        for measure in 0..self.bars.len() {
            if self.settings(measure).is_some() {
                let sizes = staves.clone();
                let sizes = sizes.map(|staff| self.size_in_system(measure, staff));
                now = sizes.collect();
            }
            all.push(now.clone());
        }
        if all.iter().flatten().all(|&size| size == 100) {
            all.clear();
        }
        all
    }

    /// A measure, ready to be spaced.
    pub(crate) fn bar(&self, index: usize) -> &Bar<'a> {
        self.bars[index].get_or_init(|| Bar::prepare(&self.context, index, &self.states[index]))
    }

    pub(crate) fn measure_id(&self, index: usize) -> Option<MeasureId> {
        self.context
            .piece
            .measures
            .get(index)
            .map(|measure| measure.id)
    }

    /// From sounding to written notes in a measure of a staff.
    pub(crate) fn transposition(&self, measure: usize, staff: usize) -> Interval {
        self.bar(measure).staves[staff].transposition
    }

    /// When a stretch of measures starts and ends.
    pub(crate) fn time_range(&self, measures: &Range<usize>) -> (Fraction, Fraction) {
        let starts = &self.context.starts;
        (starts[measures.start], starts[measures.end])
    }

    /// Leaves out everything that was set for single systems.
    pub(crate) fn endless(mut self) -> Self {
        self.is_endless = true;
        self.system_sizes.clear();
        self
    }

    /// Shows only a part of the piece. The ends of slurs from before it would be
    /// scraps in front of the first note.
    pub(crate) fn cut(mut self, cut: Cut) -> Self {
        let start = self.context.starts[cut.measures.start];
        let lines = &mut self.context.lines;
        lines.retain(|placed| {
            placed.start >= start || !matches!(placed.line.kind, LineKind::Slur(_))
        });
        self.cut = Some(cut);
        self
    }

    /// Whether a system starts an excerpt.
    pub(crate) fn starts_excerpt(&self, system: &System<'_>) -> bool {
        let cut = self.cut.as_ref();
        cut.is_some_and(|cut| cut.measures.start == system.measures.start)
    }

    /// The first measure that is shown.
    fn first(&self) -> usize {
        self.cut.as_ref().map_or(0, |cut| cut.measures.start)
    }

    /// The end of the measures that are shown.
    fn end(&self) -> usize {
        let count = self.bars.len();
        self.cut.as_ref().map_or(count, |cut| cut.measures.end)
    }

    /// The time signature that is shown at the start of a measure.
    fn time(&self, measure: usize) -> Option<&'a TimeSignature> {
        match &self.cut {
            Some(cut) if cut.measures.start == measure => {
                let before = &self.context.piece.measures[..=measure];
                let times = before.iter().rev();
                times.filter(|_| cut.time).find_map(|own| own.time.as_ref())
            }
            _ => self.bar(measure).time,
        }
    }

    /// Whether everything is on one endless line. An excerpt has lines too.
    const fn is_one_line(&self) -> bool {
        self.is_endless && self.cut.is_none()
    }

    /// A part of an endless line, as wide as the music likes to be. It starts at
    /// the left of the barline before it.
    pub(crate) fn part(&self, measures: Range<usize>) -> System<'a> {
        self.system(measures, Length::ZERO)
    }

    /// What was set by hand for the system that starts at a measure.
    pub(crate) fn settings(&self, measure: usize) -> Option<&SystemSettings> {
        if self.is_endless {
            return None;
        }
        let chosen = self.context.layout.pieces.get(&self.context.piece.id)?;
        chosen.systems.get(&self.measure_id(measure)?)
    }

    /// The staves that are shown in the system that starts at a measure, as
    /// places in the list of all staves. One is always left.
    fn shown(&self, measure: usize) -> Vec<usize> {
        let settings = self.settings(measure);
        let is_shown = |&index: &usize| {
            let staff = settings.and_then(|own| own.staves.get(&self.context.staves[index]));
            staff.and_then(|staff| staff.visible) != Some(false)
        };
        let shown: Vec<usize> = (0..self.context.staves.len()).filter(is_shown).collect();
        if shown.is_empty() { vec![0] } else { shown }
    }

    /// The width of a measure that was set by hand or by Finale. It leaves out
    /// the clef, key and time at its start. A long rest has its own width.
    fn set_width(&self, measure: usize) -> Option<Length> {
        if self.joined[measure] != Joined::No {
            return None;
        }
        let chosen = self.context.layout.pieces.get(&self.context.piece.id)?;
        let width = chosen.measure_widths.get(&self.measure_id(measure)?)?;
        Some((*width).max(sp(1)))
    }

    /// The measures of a system as they are stretched one by one, if a width was
    /// set for any of them.
    fn set_widths(&self, measures: &Range<usize>, stops: &[Stop]) -> Option<Stretches> {
        if !measures.clone().any(|own| self.set_width(own).is_some()) {
            return None;
        }
        let spacing = &self.context.document.styles.spacing;
        let mut all = Vec::new();
        let mut first = 0;
        for (index, stop) in stops.iter().enumerate() {
            if stop.kind != StopKind::Barline || stop.measure < measures.start {
                continue;
            }
            let own = &stops[first..=index];
            let signs = room_of_signs(own);
            let row = Row::new(own.to_vec(), spacing);
            let measure = own.last().map_or(measures.start, |stop| stop.measure);
            let width = self.set_width(measure);
            all.push(Stretch {
                width: width.unwrap_or_else(|| (row.natural_width() - signs).max(sp(1))),
                signs,
                least: row.least_width(),
                stops: first..index + 1,
                row,
            });
            first = index;
        }
        Some(Stretches {
            all,
            rest: Row::new(stops[first..].to_vec(), spacing),
        })
    }

    /// The room that a measure needs.
    pub(crate) fn fit(&self, index: usize) -> Fit {
        if self.joined[index] == Joined::Within {
            return Fit::default();
        }
        let mut stops = Vec::new();
        if let Some(before) = index.checked_sub(1) {
            let look = self.barline(before, false);
            stops.push(self.barline_stop(before, look, None));
        }
        self.add_measure(&mut stops, index, false, false);
        let row = Row::new(stops, &self.context.document.styles.spacing);
        let opening = |starts_line| {
            let mut stops = Vec::new();
            self.add_opening(&mut stops, index, starts_line);
            let room = stops.iter().map(|stop| stop.fixed + stop.spring);
            room.sum::<Length>()
        };
        let least = row.least_width();
        let natural = match self.set_width(index) {
            Some(width) => (width + opening(false)).max(least),
            None => row.natural_width(),
        };
        Fit {
            natural,
            least,
            opening: opening(true) - opening(false),
        }
    }

    /// Divides the measures over lines. `width` is how wide the staves may be
    /// in the first system and in the others.
    pub(crate) fn lines(
        &self,
        fits: &[Fit],
        (first, others): (Length, Length),
    ) -> Vec<Range<usize>> {
        let mut locked = false;
        let from = self.first();
        let needs = (from..).zip(fits).map(|(index, fit)| {
            let is_within = self.joined[index] == Joined::Within;
            let own = self.settings(index).filter(|_| !is_within);
            let breaks = index > from && own.is_some_and(|own| own.start != SystemStart::Auto);
            if breaks {
                locked = false;
            }
            // The sign for two measures stands between them.
            let is_split = index > from && {
                let staves = &self.bar(index - 1).staves;
                let signs = staves.iter().flat_map(|staff| &staff.signs);
                signs.into_iter().any(|sign| *sign == Sign::RepeatTwo)
            };
            let keep = locked || is_within || (is_split && !breaks);
            locked = locked || own.is_some_and(|own| own.locked);
            Need {
                natural: fit.natural,
                least: fit.least,
                breaks,
                keep,
            }
        });
        let needs: Vec<Need> = needs.collect();
        let rows = break_lines(&needs, |start| {
            let width = if start == 0 { first } else { others };
            width - fits[start].opening
        });
        rows.into_iter()
            .map(|row| from + row.start..from + row.end)
            .collect()
    }

    /// The last measure that is shown together with this one.
    fn last_of(&self, measure: usize) -> usize {
        match self.joined[measure] {
            Joined::First(count) => measure + count - 1,
            Joined::No | Joined::Within => measure,
        }
    }

    fn barline(&self, measure: usize, ends_line: bool) -> BarlineLook {
        let own = &self.context.piece.measures[measure];
        let next = self.context.piece.measures.get(measure + 1);
        let joins = !ends_line && next.is_some_and(|next| next.repeat_start) && {
            let bar = self.bar(measure + 1);
            self.time(measure + 1).is_none() && !bar.new_key
        };
        let cut = self.cut.as_ref();
        let is_open = cut.is_some_and(|cut| !cut.barline && cut.measures.end == measure + 1);
        BarlineLook {
            style: if is_open {
                Barline::Hidden
            } else {
                own.barline
            },
            repeat_end: own.repeat_end.is_some(),
            repeat_start: joins,
        }
    }

    fn barline_stop(&self, measure: usize, look: BarlineLook, next: Option<usize>) -> Stop {
        let width = look.width(self.context.engraving());
        let tall = Rect::new(Length::ZERO, sp(-5_000), width, sp(5_000));
        let boxes = (0..self.context.staves.len())
            .map(|staff| {
                let mut boxes = Vec::new();
                if self.context.song.contains_key(&self.context.staves[staff]) {
                    boxes.push(lyrics::barline_box(width));
                }
                // A clef that changes after the barline is shown before it.
                if let Some(next) = next
                    && let Some(clef) = self.new_clef(next, staff)
                {
                    let size = self.context.engraving().small_clef_size;
                    let own = clef_box(clef, size);
                    let size = self.staff_size(staff, measure);
                    let tall = tall.map(|length| size.in_music(length));
                    boxes.push(own.moved(small_clef_place(&[tall], own), Length::ZERO));
                }
                let mut boxes = self.sized(boxes, staff, measure);
                boxes.insert(0, tall);
                (staff, boxes)
            })
            .collect();
        Stop {
            measure,
            kind: StopKind::Barline,
            spring: Length::ZERO,
            fixed: width,
            boxes,
        }
    }

    fn staff_size(&self, staff: usize, measure: usize) -> Size {
        let own = &self.context.attributes(staff, measure);
        let in_system = self.system_sizes.get(measure);
        staff_size(own, in_system.map_or(100, |sizes| sizes[staff]))
    }

    /// Boxes on a staff as large as they are in the system.
    fn sized(&self, boxes: Vec<Rect>, staff: usize, measure: usize) -> Vec<Rect> {
        match self.staff_size(staff, measure) {
            Size::FULL => boxes,
            size => {
                let own = |area: Rect| area.map(|length| size.on_paper(length));
                boxes.into_iter().map(own).collect()
            }
        }
    }

    /// A clef that changes at the very start of a measure, or right at the end of
    /// the one before.
    fn new_clef(&self, measure: usize, staff: usize) -> Option<melodia_model::Clef> {
        let before = measure.checked_sub(1)?;
        let own = &(measure < self.end()).then(|| self.bar(measure))?.staves[staff];
        let length = self.context.measure_length(before);
        let late = self.bar(before).staves[staff].clefs.iter();
        let late = late.filter(|change| change.at >= length);
        let early = own
            .clefs
            .iter()
            .filter(|change| change.at == Fraction::ZERO);
        let last = late.chain(early).last()?;
        (!last.hidden).then_some(last.clef)
    }

    /// Adds the clef, key and time signature and the repeat at the start of a
    /// measure, as far as they are shown.
    fn add_opening(&self, stops: &mut Vec<Stop>, measure: usize, starts_line: bool) {
        let bar = self.bar(measure);
        let engraving = self.context.engraving();
        let mut add = |kind, mut boxes: Vec<(usize, Vec<Rect>)>| {
            if kind != StopKind::RepeatStart {
                for (staff, boxes) in &mut boxes {
                    *boxes = self.sized(std::mem::take(boxes), *staff, measure);
                }
            }
            let right = boxes
                .iter()
                .flat_map(|(_, boxes)| boxes)
                .map(|own| own.right);
            if let Some(right) = right.max() {
                stops.push(Stop {
                    measure,
                    kind,
                    spring: Length::ZERO,
                    fixed: right,
                    boxes,
                });
            }
        };
        let staves = || bar.staves.iter().enumerate();
        if starts_line {
            let boxes = staves()
                .filter(|&(staff, _)| self.context.attributes(staff, measure).clefs)
                .map(|(staff, own)| {
                    (
                        staff,
                        vec![clef_box(own.clef, 100).moved(CLEF_INDENT, Length::ZERO)],
                    )
                })
                .collect();
            add(StopKind::Clef, boxes);
        }
        if starts_line || bar.new_key {
            let boxes = staves()
                .filter(|&(staff, _)| self.context.attributes(staff, measure).key_signatures)
                .filter_map(|(staff, own)| {
                    let old = own.old_key.filter(|_| !starts_line);
                    let width = key_width(own.key, old, own.clef);
                    let area = Rect::new(Length::ZERO, sp(-150), width, sp(450));
                    (width > Length::ZERO).then(|| (staff, vec![area]))
                })
                .collect();
            add(StopKind::Key, boxes);
        }
        if let Some(time) = self.time(measure)
            && time.symbol != TimeSymbol::Hidden
        {
            let width = draw_time(&mut Ink::default(), None, time, Length::ZERO);
            let area = Rect::new(Length::ZERO, Length::ZERO, width, STAFF_HEIGHT);
            let boxes = staves()
                .filter(|&(staff, _)| self.context.attributes(staff, measure).time_signatures)
                .map(|(staff, _)| (staff, vec![area]))
                .collect();
            add(StopKind::Time, boxes);
        }
        let own_repeat = starts_line || self.time(measure).is_some() || bar.new_key;
        if self.context.piece.measures[measure].repeat_start && own_repeat && measure > 0 {
            let width = START_REPEAT.width(engraving);
            let area = Rect::new(Length::ZERO, sp(-5_000), width, sp(5_000));
            add(
                StopKind::RepeatStart,
                staves().map(|(staff, _)| (staff, vec![area])).collect(),
            );
        }
    }

    /// Adds everything from the start of a measure up to its barline, and what
    /// the end of a line announces.
    fn add_measure(
        &self,
        stops: &mut Vec<Stop>,
        measure: usize,
        starts_line: bool,
        ends_line: bool,
    ) {
        let first = stops.len();
        self.add_opening(stops, measure, starts_line);
        if let Joined::First(_) = self.joined[measure] {
            stops.push(Stop {
                measure,
                kind: StopKind::Beat(Fraction::ZERO),
                spring: rests::WIDTH / 2,
                fixed: rests::WIDTH / 2,
                boxes: Vec::new(),
            });
        } else {
            self.add_beats(stops, measure);
        }
        let last = self.last_of(measure);
        let look = self.barline(last, ends_line);
        let next = (last + 1 < self.end()).then_some(last + 1);
        stops.push(self.barline_stop(last, look, next));
        if ends_line && let Some(next) = next {
            let announced = stops.len();
            self.add_opening(stops, next, false);
            stops.retain(|stop| {
                stop.measure != next || matches!(stop.kind, StopKind::Key | StopKind::Time)
            });
            if stops.len() > announced {
                // White between the last signature and the end of the staff.
                if let Some(last) = stops.last_mut() {
                    last.fixed += sp(60);
                }
            }
        }
        let spacing = &self.context.document.styles.spacing;
        for index in first.saturating_sub(1)..stops.len() {
            let next = stops.get(index + 1).map(|next| next.kind);
            let kind = stops[index].kind;
            let gap = match (kind, next) {
                (_, None) => Length::ZERO,
                (StopKind::Beat(_), Some(StopKind::Barline)) => spacing.before_barline,
                (StopKind::Beat(_), _) => Length::ZERO,
                (StopKind::Barline, Some(StopKind::Beat(_))) => spacing.after_barline,
                (StopKind::RepeatStart, _) => sp(100),
                (_, Some(StopKind::Beat(_))) => white_before_music(kind),
                _ => sp(90),
            };
            // Signatures have more air where a line has room.
            if matches!(kind, StopKind::Clef | StopKind::Key | StopKind::Time) {
                stops[index].spring += match next {
                    Some(StopKind::Beat(_)) => sp(50),
                    Some(_) => sp(20),
                    None => Length::ZERO,
                };
            }
            stops[index].fixed += gap;
        }
    }

    fn add_beats(&self, stops: &mut Vec<Stop>, measure: usize) {
        let bar = self.bar(measure);
        let context = &self.context;
        let end = context.measure_length(measure);
        let own_measure = &context.piece.measures[measure];
        let slashes = || {
            let signs = bar.staves.iter().flat_map(|staff| &staff.signs);
            signs.filter_map(|sign| match *sign {
                Sign::Slash(at, length) => Some((at, length)),
                _ => None,
            })
        };
        let mut beats: Vec<Fraction> = bar
            .staves
            .iter()
            .flat_map(|staff| {
                let chords = staff.chords.iter().map(|chord| chord.at);
                chords.chain(staff.clefs.iter().map(|change| change.at))
            })
            .chain(own_measure.chords.iter().map(|symbol| symbol.at))
            .chain(slashes().map(|(at, _)| at))
            .filter(|&at| at < end)
            .collect();
        beats.push(Fraction::ZERO);
        beats.sort();
        beats.dedup();
        for (index, &at) in beats.iter().enumerate() {
            let next = beats.get(index + 1).copied().unwrap_or(end);
            let sounding = bar
                .staves
                .iter()
                .flat_map(|staff| &staff.chords)
                .map(|chord| (chord.at, chord.length))
                .chain(slashes())
                .filter(|&(from, length)| from <= at && from + length > at)
                .map(|(_, length)| length);
            let shortest = sounding.min().unwrap_or(end - at).max(next - at);
            // A stretch that ends early, because another note comes, gets only
            // its share of the space.
            let spacing = &context.document.styles.spacing;
            let share = (next - at) / shortest;
            let thousandths = i32::try_from((share * 1000).floor()).unwrap_or(1000);
            let boxes = (0..bar.staves.len())
                .map(|staff| {
                    let boxes = self.beat_boxes(measure, staff, at);
                    (staff, self.sized(boxes, staff, measure))
                })
                .filter(|(_, boxes)| !boxes.is_empty())
                .collect();
            stops.push(Stop {
                measure,
                kind: StopKind::Beat(at),
                spring: space_for(shortest, spacing).scale(thousandths, 1000),
                fixed: Length::ZERO,
                boxes,
            });
        }
        let own = context.layout.pieces.get(&context.piece.id);
        let own = own.and_then(|own| own.spacing.get(&own_measure.id));
        if let Some(own) = own {
            let first = stops.len() - beats.len();
            let ends = match own.by {
                SpacingBy::Notes => Vec::new(),
                SpacingBy::Time => vec![end],
                SpacingBy::Beats => {
                    let time = context.time_at(context.staves[0], measure);
                    let ends = time.beats().into_iter().scan(Fraction::ZERO, |at, beat| {
                        *at += beat;
                        Some(*at)
                    });
                    ends.chain([end]).collect()
                }
            };
            space_by_time(&mut stops[first..], &ends, end);
            for stop in &mut stops[first..] {
                stop.spring = stop.spring.scale(i32::from(own.percent), 100);
            }
        }
    }

    fn beat_boxes(&self, measure: usize, staff: usize, at: Fraction) -> Vec<Rect> {
        let own = &self.bar(measure).staves[staff];
        let engraving = self.context.engraving();
        let chords = own.chords.iter().filter(|chord| chord.at == at);
        let mut boxes: Vec<Rect> = chords.flat_map(|chord| chord.boxes(engraving)).collect();
        let is_slash = |sign: &Sign| matches!(sign, Sign::Slash(from, _) if *from == at);
        if own.signs.iter().any(is_slash) {
            boxes.push(symbol_box(smufl::NOTEHEAD_SLASH, 100));
        }
        let looks = lyrics::Looks::new(&self.context, measure);
        let sung = own.chords.iter().filter(|chord| chord.at == at);
        let sung: Vec<Rect> = sung.flat_map(|chord| lyrics::boxes(chord, looks)).collect();
        for change in &own.clefs {
            if change.at == at && at > Fraction::ZERO && !change.hidden {
                let area = clef_box(change.clef, engraving.small_clef_size);
                boxes.push(area.moved(small_clef_place(&boxes, area), Length::ZERO));
            }
        }
        boxes.extend(sung);
        let id = self.context.staves[staff];
        let look = &self.context.document.styles.texts.chord_symbol;
        let symbols = self.context.piece.measures[measure].chords.iter();
        boxes.extend(
            symbols
                .filter(|symbol| symbol.staff == id && symbol.at == at)
                .map(|symbol| harmony::boxes(symbol, own.transposition, look)),
        );
        boxes
    }

    /// The space that names need to the left of the staves. Without names, the
    /// staves start at the margin and braces stand outside it.
    pub(crate) fn indent(&self, is_first: bool) -> Length {
        let [groups, instruments] = self.names(&self.context.staves, None, is_first);
        if groups.is_empty() && instruments.is_empty() {
            return Length::ZERO;
        }
        let columns = [widest(&groups), widest(&instruments)];
        let columns = columns.into_iter().filter(|&width| width > Length::ZERO);
        self.symbols() + columns.map(|width| width + sp(100)).sum::<Length>()
    }

    /// The space for braces and brackets between the names and the staves.
    fn symbols(&self) -> Length {
        let joined = self.context.piece.groups.iter().any(|group| {
            let staves = self.members(&self.context.staves, group.first, group.last);
            group.symbol != GroupSymbol::None && staves.is_some()
        });
        if joined { sp(160) } else { Length::ZERO }
    }

    /// The first and last of the shown staves between two staves.
    fn members(&self, staves: &[StaffId], first: StaffId, last: StaffId) -> Option<(usize, usize)> {
        let all: Vec<StaffId> = self
            .context
            .piece
            .staves
            .iter()
            .map(|staff| staff.id)
            .collect();
        let place = |id| all.iter().position(|&other| other == id);
        let (first, last) = (place(first)?, place(last)?);
        let shown = |id: &StaffId| place(*id).is_some_and(|at| (first..=last).contains(&at));
        let top = staves.iter().position(shown)?;
        let bottom = staves.iter().rposition(shown)?;
        Some((top, bottom))
    }

    /// The names of the groups and of the instruments, for a system that starts
    /// with a measure or else for all. A single instrument needs
    /// none: the title says what it is.
    fn names(&self, staves: &[StaffId], system: Option<usize>, is_first: bool) -> [Vec<Name>; 2] {
        if self.cut.as_ref().is_some_and(|cut| !cut.names) {
            return [Vec::new(), Vec::new()];
        }
        let look = &self.context.document.styles.texts.instrument_name;
        let choose = |long, short| if is_first { long } else { short };
        let name = |element, staves, text| {
            let lines = words::lines(text, look, |_| String::new());
            let is_empty = lines.iter().all(Vec::is_empty);
            (!is_empty).then_some(Name {
                element,
                staves,
                lines,
            })
        };
        let piece = self.context.piece;
        let shown = |id| system.is_none_or(|at| piece.groups_at(at).any(|own| own.id == id));
        let groups = piece
            .groups
            .iter()
            .filter(|own| shown(own.id))
            .filter_map(|group| {
                let staves = self.members(staves, group.first, group.last)?;
                let text = choose(&group.name, &group.short_name);
                name(Element::Group(group.id), staves, text)
            });
        let shown = piece.instruments.iter().filter_map(|instrument| {
            let (first, last) = (instrument.staves.first()?, instrument.staves.last()?);
            Some((instrument, self.members(staves, *first, *last)?))
        });
        let shown: Vec<_> = shown.collect();
        let is_alone = shown.len() < 2;
        let instruments = shown.into_iter().filter(|_| !is_alone);
        let instruments = instruments.filter_map(|(instrument, staves)| {
            let text = choose(&instrument.name, &instrument.short_name);
            name(Element::InstrumentName(instrument.id), staves, text)
        });
        [groups.collect(), instruments.collect()]
    }

    /// Puts measures on their staves, with everything that belongs to single
    /// notes but nothing that stretches further.
    pub(crate) fn system(&self, measures: Range<usize>, width: Length) -> System<'a> {
        let context = &self.context;
        let mut stops = Vec::new();
        let starts_line = !self.is_one_line() || measures.start == 0;
        let ends_line = !self.is_one_line() || measures.end == self.bars.len();
        if !starts_line {
            let before = measures.start - 1;
            stops.push(self.barline_stop(before, self.barline(before, false), None));
        }
        for measure in measures.clone() {
            if self.joined[measure] == Joined::Within {
                continue;
            }
            let starts = starts_line && measure == measures.start;
            let ends = ends_line && self.last_of(measure) + 1 == measures.end;
            self.add_measure(&mut stops, measure, starts, ends);
        }
        stops.push(Stop {
            measure: measures.end.saturating_sub(1),
            kind: StopKind::End,
            spring: Length::ZERO,
            fixed: Length::ZERO,
            boxes: Vec::new(),
        });
        let shown = self.shown(measures.start);
        for stop in &mut stops {
            stop.boxes.retain(|(staff, _)| shown.contains(staff));
        }
        let spacing = &context.document.styles.spacing;
        let set = self.set_widths(&measures, &stops);
        let row = Row::new(stops, spacing);
        let natural = match &set {
            Some(set) => set.natural_width(),
            None => row.natural_width(),
        };
        let is_last = measures.end == self.end();
        // An excerpt of one line is as wide as it likes to be.
        let is_alone = self
            .cut
            .as_ref()
            .is_some_and(|cut| cut.measures == measures);
        let least = if is_alone {
            100
        } else {
            spacing.fill_last_line
        };
        let fills = natural >= width.scale(i32::from(least), 100);
        let is_natural = self.is_one_line() || (is_last && !fills);
        let width = if is_natural { natural } else { width };
        let places = match &set {
            Some(set) => set.places(width),
            None => row.places(width),
        };

        let staves = shown
            .into_iter()
            .map(|index| {
                let attributes = context.attributes(index, measures.start);
                let in_system = self.size_in_system(measures.start, index);
                StaffDrawing {
                    id: context.staves[index],
                    index,
                    size: staff_size(&attributes, in_system),
                    notes: Vec::new(),
                    ink: Ink::default(),
                    full_ink: Ink::default(),
                    above: Profile::new(true),
                    below: Profile::new(false),
                    top: Length::ZERO,
                }
            })
            .collect();
        let mut system = System {
            measures,
            width,
            starts_line,
            ends_line,
            staves,
            columns: Vec::new(),
            ends: Vec::new(),
            closes: Vec::new(),
            music_start: Length::ZERO,
            repeats: Vec::new(),
            times: Vec::new(),
            ink: Ink::default(),
        };
        let mut music_start = None;
        for (stop, &x) in row.stops.iter().zip(&places) {
            if stop.measure < system.measures.start {
                // The barline before belongs to what is before.
                continue;
            }
            match stop.kind {
                StopKind::Beat(at) => {
                    music_start.get_or_insert(x);
                    system.columns.push((context.starts[stop.measure] + at, x));
                }
                StopKind::Barline => {
                    let last = system.ends_line && stop.measure + 1 == system.measures.end;
                    let look = self.barline(stop.measure, last);
                    // The measures of a long rest all end here.
                    let count = stop.measure + 1 - system.measures.start;
                    if let Some(&(_, start)) = system.columns.last() {
                        // The time goes on evenly in them.
                        let first = system.ends.len() + 1;
                        let parts = i32::try_from(count - first + 1).unwrap_or(1);
                        for (part, place) in (1..).zip(first..count) {
                            let time = context.starts[system.measures.start + place];
                            let at = start + (x - start).scale(part, parts);
                            system.columns.push((time, at));
                        }
                    }
                    system.ends.resize(count, x);
                    let close = x + look.width(context.engraving());
                    system.closes.resize(count, close);
                }
                _ => {}
            }
            self.draw_stop(&mut system, stop, x);
        }
        system.music_start = music_start.unwrap_or_default();
        for index in 0..system.staves.len() {
            system.on_staff(index, |system| {
                self.draw_lines(system, index);
                self.draw_notes(system, index);
            });
        }
        system
    }

    /// Draws the lines of a staff. Their number can change on the way.
    fn draw_lines(&self, system: &mut System<'a>, index: usize) {
        let context = &self.context;
        let own = system.staves[index].index;
        let mut parts: Vec<(Length, u8)> = Vec::new();
        let mut start = Length::ZERO;
        for (place, measure) in system.measures.clone().enumerate() {
            for at in context.changes_within(own, measure) {
                let x = if at == Fraction::ZERO {
                    start
                } else {
                    let time = context.starts[measure] + at;
                    let column = system.columns.partition_point(|&(other, _)| other < time);
                    let end = system.ends[place];
                    // It leaves some white before the note.
                    let x = system.columns.get(column).map_or(end, |&(_, x)| x - sp(60));
                    x.min(end)
                };
                let count = context.attributes_at(own, measure, at).lines;
                if parts.last().is_none_or(|&(_, before)| before != count) {
                    parts.push((x, count));
                }
            }
            start = system.closes[place];
        }
        let ends = parts.iter().skip(1).map(|&(x, _)| x);
        let ends: Vec<Length> = ends.chain([system.width]).collect();
        let thickness = context.engraving().staff_line;
        let ink = &mut system.staves[index].ink;
        for ((from, count), to) in parts.into_iter().zip(ends) {
            for line in staff_lines(count) {
                let y = y_of(line);
                ink.line(None, Point { x: from, y }, Point { x: to, y }, thickness);
            }
        }
    }

    /// Draws the clef, key or time signature at a stop.
    fn draw_stop(&self, system: &mut System<'a>, stop: &Stop, x: Length) {
        let engraving = self.context.engraving();
        let small = engraving.small_clef_size;
        let bar = self.bar(stop.measure);
        let starts_line = system.starts_line && stop.measure == system.measures.start;
        for (index, boxes) in &stop.boxes {
            let Some(staff) = system.staves.iter_mut().find(|staff| staff.index == *index) else {
                continue;
            };
            let size = staff.size();
            let x = size.in_music(x);
            let boxes: Vec<Rect> = boxes
                .iter()
                .map(|area| area.map(|length| size.in_music(length)))
                .collect();
            let own = &bar.staves[*index];
            let measure = self.context.piece.measures[stop.measure].id;
            let element = Element::Signature(own.id, measure);
            match stop.kind {
                StopKind::Clef => {
                    let area = draw_clef(&mut staff.ink, element, own.clef, x + CLEF_INDENT, 100);
                    staff.block(area);
                }
                StopKind::Key => {
                    let old = own.old_key.filter(|_| !starts_line);
                    let keys = (own.key, old);
                    if let Some(area) = draw_key(&mut staff.ink, element, keys, own.clef, x) {
                        staff.block(area);
                    }
                }
                StopKind::Time => {
                    if let Some(time) = self.time(stop.measure) {
                        draw_time(&mut staff.ink, Some(element), time, x);
                    }
                }
                StopKind::Beat(at) => {
                    let mut others = boxes.clone();
                    for change in own.clefs.iter().rev() {
                        if change.at != at || at == Fraction::ZERO || change.hidden {
                            continue;
                        }
                        let area = clef_box(change.clef, small);
                        // Its own box was added after the others.
                        others.pop();
                        let place = small_clef_place(&others, area);
                        let area =
                            draw_clef(&mut staff.ink, element, change.clef, x + place, small);
                        staff.block(area);
                    }
                }
                StopKind::Barline => {
                    if let Some(clef) = self.new_clef(stop.measure + 1, *index) {
                        let area = clef_box(clef, small);
                        let place = small_clef_place(&boxes[..1], area);
                        let next = self.context.piece.measures[stop.measure + 1].id;
                        let element = Element::Signature(own.id, next);
                        let area = draw_clef(&mut staff.ink, element, clef, x + place, small);
                        staff.block(area);
                    }
                }
                StopKind::RepeatStart | StopKind::End => {}
            }
        }
        match stop.kind {
            StopKind::RepeatStart => system.repeats.push(x),
            StopKind::Time => system.times.push((stop.measure, x)),
            _ => {}
        }
    }

    /// The rest of an empty measure: a whole rest whatever its length, but the
    /// real one in a pickup or another cut measure.
    fn measure_rest(&self, staff: StaffId, measure: usize, lines: u8) -> (char, i32) {
        let length = self.context.measure_length(measure);
        let value = Duration::from_length(length)
            .filter(|_| length < self.context.time_at(staff, measure).length())
            .map_or(NoteValue::Whole, |duration| duration.value);
        (rest_symbol(value), rest_position(value, lines))
    }

    /// Draws what stands in the place of notes.
    fn draw_sign(&self, system: &mut System<'a>, index: usize, measure: usize, sign: Sign) {
        let start = self.context.starts[measure];
        let end = system.ends[measure - system.measures.start];
        let column = |time| {
            let column = system.columns.partition_point(|&(at, _)| at < time);
            system.columns.get(column).map_or(Length::ZERO, |&(_, x)| x)
        };
        let centred = |symbol, middle: Length| {
            let area = symbol_box(symbol, 100);
            middle - area.width() / 2 - area.left
        };
        let (symbol, x) = match sign {
            Sign::Slash(at, _) => (smufl::NOTEHEAD_SLASH, column(start + at)),
            Sign::RepeatOne => {
                // From the white after the barline to the next barline.
                let left = column(start) - sp(80);
                let middle = (left + end) / 2;
                (smufl::REPEAT_1_BAR, centred(smufl::REPEAT_1_BAR, middle))
            }
            Sign::RepeatTwo => (smufl::REPEAT_2_BARS, centred(smufl::REPEAT_2_BARS, end)),
            Sign::Nothing => return,
        };
        let staff = &mut system.staves[index];
        let area = staff.ink.symbol(None, symbol, Point { x, y: y_of(0) }, 100);
        staff.block(area);
    }

    fn draw_notes(&self, system: &mut System<'a>, index: usize) {
        let context = &self.context;
        let engraving = context.engraving();
        let mut beams = 0;
        for measure in system.measures.clone() {
            let own = &self.bar(measure).staves[system.staves[index].index];
            let attributes = context.attributes(system.staves[index].index, measure);
            let place = measure - system.measures.start;
            let staff = &mut system.staves[index];
            if self.joined[measure] == Joined::Within {
                continue;
            }
            if let Joined::First(count) = self.joined[measure] {
                if attributes.rests {
                    let start = context.starts[measure];
                    let first = system.columns.iter().find(|(at, _)| *at == start);
                    let left = first.map_or(Length::ZERO, |(_, x)| *x);
                    let ends = (left + sp(20), system.ends[place] - sp(100));
                    for area in rests::draw(&mut staff.ink, count, ends) {
                        staff.block(area);
                    }
                }
                continue;
            }
            for &sign in &own.signs {
                self.draw_sign(system, index, measure, sign);
            }
            let staff = &mut system.staves[index];
            if own.whole_rest {
                if attributes.rests {
                    let start = context.starts[measure];
                    let first = system.columns.iter().find(|(at, _)| *at == start);
                    // From the white after the barline to the next barline.
                    let left = first.map_or(Length::ZERO, |(_, x)| *x) - sp(80);
                    let (symbol, position) = self.measure_rest(own.id, measure, attributes.lines);
                    let area = symbol_box(symbol, 100);
                    let x = left + (system.ends[place] - left - area.width()) / 2 - area.left;
                    let at = Point {
                        x,
                        y: y_of(position),
                    };
                    staff.ink.symbol(None, symbol, at, 100);
                }
                continue;
            }
            let start = context.starts[measure];
            let first = staff.notes.len();
            for chord in &own.chords {
                let at = start + chord.at;
                let column = system.columns.partition_point(|&(time, _)| time < at);
                let x = system.columns.get(column).map_or(Length::ZERO, |&(_, x)| x);
                staff.notes.push(Placed {
                    measure,
                    start: at,
                    x,
                    chord: chord.clone(),
                    beam: None,
                    reach: [None; 2],
                });
            }
            for note in &mut staff.notes[first..] {
                let whole = |element| context.by_hand(element, Handle::Whole);
                note.chord.follow(whole);
                for grace in &mut note.chord.graces {
                    grace.follow(whole);
                }
            }
            fit_ledger_lines(&mut staff.notes[first..]);
            for group in &own.beams {
                let mut under: Vec<(Length, &mut Chord<'a>)> = Vec::new();
                for (number, note) in staff.notes[first..].iter_mut().enumerate() {
                    if group.contains(&number) {
                        note.beam = Some(beams);
                        under.push((note.x, &mut note.chord));
                    }
                }
                beams += 1;
                let within = under.first().zip(under.last()).map(|(first, last)| {
                    let (layer, up) = (first.1.layer, first.1.is_up());
                    (layer, up, first.1.at, last.1.at)
                });
                let areas = draw_beams(&mut under, context, &mut staff.ink);
                if let Some((layer, up, from, to)) = within {
                    for note in &mut staff.notes[first..] {
                        let chord = &mut note.chord;
                        if chord.layer == layer && chord.at > from && chord.at < to {
                            chord.move_rest_from(&areas, note.x, up);
                        }
                    }
                }
                for area in areas {
                    staff.above.add(area);
                    staff.below.add(area);
                }
            }
            for index in first..staff.notes.len() {
                let note = &mut staff.notes[index];
                let mut areas = Vec::new();
                let x = note.x;
                for group in note.chord.grace_beams.clone() {
                    let graces = &mut note.chord.graces[group];
                    let mut under: Vec<_> = graces.iter_mut().map(|grace| (x, grace)).collect();
                    areas.extend(draw_beams(&mut under, context, &mut staff.ink));
                }
                let by_hand = |element, handle| context.by_hand(element, handle);
                note.chord.follow_stem(by_hand);
                for grace in &mut note.chord.graces {
                    grace.follow_stem(by_hand);
                    areas.extend(grace.draw(engraving, x, &mut staff.ink));
                }
                areas.extend(note.chord.draw(engraving, x, &mut staff.ink));
                for area in areas {
                    staff.block(area);
                }
            }
        }
    }

    /// Draws barlines, braces, names and the measure number, once the staves
    /// have their heights.
    pub(crate) fn draw_frame(&self, system: &mut System<'a>) {
        let piece = self.context.piece;
        let engraving = self.context.engraving();
        let staves: Vec<StaffId> = system.staves.iter().map(|staff| staff.id).collect();
        let tops: Vec<Length> = system.staves.iter().map(|staff| staff.top).collect();
        let feet = system.staves.iter().map(|staff| staff.top + staff.height());
        let feet: Vec<Length> = feet.collect();
        let sizes = system.staves.iter().map(StaffDrawing::size);
        let sized: Vec<(Length, Size)> = tops.iter().copied().zip(sizes).collect();
        let (Some(&top), Some(&bottom)) = (tops.first(), feet.last()) else {
            return;
        };
        // Where barlines go on to the next staff.
        let mut goes_on = vec![false; tops.len()];
        let shown = || piece.groups_at(system.measures.start);
        for group in shown().filter(|group| group.joined_barlines) {
            if let Some((first, last)) = self.members(&staves, group.first, group.last) {
                goes_on[first..last].fill(true);
            }
        }
        let mut spans: Vec<(usize, usize)> = Vec::new();
        let mut first = 0;
        for (staff, goes_on) in goes_on.into_iter().enumerate() {
            if !goes_on {
                spans.push((first, staff));
                first = staff + 1;
            }
        }
        // Those with barlines, for each measure.
        let shown_in = |measure: usize| {
            let shows = |&(first, last): &(usize, usize)| {
                let mut staves = system.staves[first..=last].iter();
                staves.any(|staff| self.context.attributes(staff.index, measure).barlines)
            };
            spans.iter().copied().filter(shows).collect()
        };
        let shown_in: Vec<Vec<(usize, usize)>> = system.measures.clone().map(shown_in).collect();
        let ink = &mut system.ink;
        let ends = system.measures.clone().zip(&system.ends).zip(&shown_in);
        for ((measure, &x), spans) in ends {
            if self.joined.get(measure + 1) == Some(&Joined::Within) {
                continue;
            }
            let is_last = system.ends_line && measure + 1 == system.measures.end;
            let look = self.barline(measure, is_last);
            for &(first, last) in spans {
                let heights = (tops[first], feet[last]);
                look.draw(ink, x, heights, &sized[first..=last], engraving);
            }
        }
        for &x in &system.repeats {
            let place = system.ends.partition_point(|&end| end < x);
            for &(first, last) in shown_in.get(place).into_iter().flatten() {
                let heights = (tops[first], feet[last]);
                START_REPEAT.draw(ink, x, heights, &sized[first..=last], engraving);
            }
        }
        if !system.starts_line {
            return;
        }
        let thin = engraving.thin_barline;
        if tops.len() > 1 {
            ink.upright(None, thin / 2, (top, bottom), thin);
        }
        for group in shown() {
            let Some((first, last)) = self.members(&staves, group.first, group.last) else {
                continue;
            };
            let heights = (tops[first], feet[last]);
            draw_group(
                ink,
                Element::Group(group.id),
                group.symbol,
                heights,
                engraving,
            );
        }
        let is_first = system.measures.start == self.first();
        let [groups, instruments] = self.names(&staves, Some(system.measures.start), is_first);
        // The columns are as wide as if all staves were shown.
        let all = self.names(&self.context.staves, None, is_first);
        let mut right = -self.symbols();
        for (names, all) in [(instruments, &all[1]), (groups, &all[0])] {
            let width = widest(all);
            if width == Length::ZERO {
                continue;
            }
            right -= sp(40);
            for name in names {
                let (first, last) = name.staves;
                let middle = (tops[first] + feet[last]) / 2;
                let heights = name.lines.iter().map(|line| words::line_height(line));
                let mut y = middle - heights.sum::<Length>() / 2;
                for line in &name.lines {
                    let height = words::line_height(line);
                    let x = right - text_box(line).width();
                    // Letters fill about the middle half of a line.
                    let at = Point {
                        x,
                        y: y + height.scale(7, 10),
                    };
                    ink.text(Some(name.element), line, at);
                    y += height;
                }
            }
            right -= width + sp(60);
        }
        system.at_full_size(|system| self.draw_numbers(system));
    }

    fn draw_numbers(&self, system: &mut System<'a>) {
        let piece = self.context.piece;
        let look = &self.context.document.styles.texts.measure_number;
        for (place, measure) in system.measures.clone().enumerate() {
            let (Some(number), Some(id)) = (self.numbers[measure], self.measure_id(measure)) else {
                continue;
            };
            let region = piece.numbering.iter().rfind(|region| {
                piece
                    .measure_index(region.start)
                    .is_some_and(|start| start <= measure)
            });
            let is_shown = match region.map_or(ShowNumbers::default(), |region| region.show) {
                ShowNumbers::Never => false,
                ShowNumbers::Systems => place == 0,
                ShowNumbers::Every(count) => number % i32::from(count.max(1)) == 0,
            };
            // Whoever asks for the numbers of an excerpt wants to find it in the
            // score. Elsewhere nobody needs to be told where the music starts.
            let is_shown = match &self.cut {
                Some(cut) => cut.numbers && place == 0,
                None => is_shown && measure > 0,
            };
            if !is_shown {
                continue;
            }
            let before = place
                .checked_sub(1)
                .and_then(|place| system.ends.get(place));
            let left = before.copied().unwrap_or(Length::ZERO);
            // Measures within a rest for many of them have no room of their own.
            if system.ends.get(place).is_none_or(|&end| end <= left) {
                continue;
            }
            let prefix = region.map_or("", |region| region.prefix.as_str());
            let run = [words::plain(&format!("{prefix}{number}"), look)];
            let staves = region.map_or(NumberedStaves::default(), |region| region.staves);
            let by_hand = region.and_then(|region| region.place);
            let last = system.staves.len().saturating_sub(1);
            for (index, staff) in system.staves.iter_mut().enumerate() {
                use NumberedStaves::{Bottom, Top, TopAndBottom};
                let is_top = index == 0;
                let is_here = (is_top
                    && (self.cut.is_some() || matches!(staves, Top | TopAndBottom)))
                    || (index == last && matches!(staves, Bottom | TopAndBottom))
                    || self
                        .context
                        .attributes(staff.index, measure)
                        .measure_numbers;
                if !is_here {
                    continue;
                }
                let at = by_hand.map_or_else(
                    || {
                        let area = text_box(&run).moved(left, Length::ZERO);
                        let edge = staff.above.edge(area.left, area.right).unwrap_or_default();
                        Point {
                            x: left,
                            y: edge.min(Length::ZERO) - sp(70),
                        }
                    },
                    |by| Point {
                        x: left + by.x,
                        y: by.y,
                    },
                );
                let area = staff.ink.text(Some(Element::MeasureNumber(id)), &run, at);
                staff.above.add(area);
            }
        }
    }
}

/// The name of a group or an instrument, with its first and last staff.
struct Name {
    element: Element,
    staves: (usize, usize),
    lines: Vec<Vec<Run>>,
}

fn widest(names: &[Name]) -> Length {
    let lines = names.iter().flat_map(|name| &name.lines);
    let widths = lines.map(|line| text_box(line).width());
    widths.max().unwrap_or_default()
}

const CLEF_INDENT: Length = sp(100);

const START_REPEAT: BarlineLook = BarlineLook {
    style: Barline::Normal,
    repeat_end: false,
    repeat_start: true,
};

/// The least white between a sign and the first note.
fn white_before_music(sign: StopKind) -> Length {
    match sign {
        StopKind::Clef | StopKind::Time => sp(170),
        StopKind::Key => sp(150),
        StopKind::RepeatStart => sp(100),
        _ => Length::ZERO,
    }
}

/// The room that a clef, key and time add to the width of a measure. The white
/// between the last of them and the first note belongs to the measure, as in
/// Finale.
fn room_of_signs(stops: &[Stop]) -> Length {
    let is_sign = |stop: &&Stop| !matches!(stop.kind, StopKind::Barline | StopKind::Beat(_));
    let signs = || stops.iter().filter(is_sign);
    let white = signs().next_back().map_or(Length::ZERO, |last| {
        last.spring + white_before_music(last.kind)
    });
    signs().map(|stop| stop.fixed + stop.spring).sum::<Length>() - white
}

/// Shortens the ledger lines of neighbours that would touch.
fn fit_ledger_lines(notes: &mut [Placed<'_>]) {
    for index in 1..notes.len() {
        let (before, own) = (&notes[index - 1], &notes[index]);
        let touches = [true, false]
            .into_iter()
            .any(|above| before.chord.has_ledger_lines(above) && own.chord.has_ledger_lines(above));
        if before.x >= own.x || !touches {
            continue;
        }
        let end = before.x + before.chord.x + before.chord.head_width();
        let room = ((own.x + own.chord.x - end - sp(16)) / 2).max(sp(8));
        for note in &mut notes[index - 1..=index] {
            let known = note.chord.ledger_room.unwrap_or(room);
            note.chord.ledger_room = Some(known.min(room));
        }
    }
}

/// Where a small clef goes so that it ends just before other things.
fn small_clef_place(others: &[Rect], clef: Rect) -> Length {
    let near = others
        .iter()
        .filter(|other| other.top < clef.bottom && other.bottom > clef.top);
    let left = near.map(|other| other.left).min().unwrap_or_default();
    left.min(Length::ZERO) - sp(45) - clef.right
}

/// The staff positions of the lines of a staff.
fn staff_lines(count: u8) -> Vec<i32> {
    let count = i32::from(count);
    (0..count).map(|line| line * 2 - (count - 1)).collect()
}

fn draw_group(
    ink: &mut Ink,
    element: Element,
    symbol: GroupSymbol,
    (top, bottom): (Length, Length),
    engraving: &melodia_model::Engraving,
) {
    let element = Some(element);
    match symbol {
        GroupSymbol::None => {}
        GroupSymbol::Brace => {
            let own = symbol_box(smufl::BRACE, 100);
            let height = own.bottom - own.top;
            let grow = |length: Length| length.scale((bottom - top).units(), height.units().max(1));
            let at = Point {
                x: -sp(35) - grow(own.right),
                y: bottom - grow(own.bottom),
            };
            ink.symbol_at_size(element, smufl::BRACE, at, grow(STAFF_HEIGHT));
        }
        GroupSymbol::Bracket => {
            let x = -sp(45) - engraving.bracket / 2;
            let past = sp(25);
            ink.upright(element, x, (top - past, bottom + past), engraving.bracket);
            let left = x - engraving.bracket / 2;
            let tip = |y| Point { x: left, y };
            ink.symbol(element, smufl::BRACKET_TOP, tip(top - past), 100);
            ink.symbol(element, smufl::BRACKET_BOTTOM, tip(bottom + past), 100);
        }
        GroupSymbol::Square => {
            let (left, thin) = (-sp(135), engraving.thin_barline);
            ink.upright(element, left, (top - thin / 2, bottom + thin / 2), thin);
            for y in [top, bottom] {
                let from = Point { x: left, y };
                let to = Point { x: Length::ZERO, y };
                ink.line(element, from, to, thin);
            }
        }
    }
}

/// Gives the stems under a beam their lengths and draws all beams of the group.
/// Returns the boxes of the beams.
fn draw_beams(
    chords: &mut [(Length, &mut Chord<'_>)],
    context: &Context<'_>,
    ink: &mut Ink,
) -> Vec<Rect> {
    let engraving = context.engraving();
    let stems: Vec<beam::Stem> = chords
        .iter()
        .filter_map(|(x, chord)| chord.beam_stem(*x))
        .collect();
    let Some((_, first)) = chords.first() else {
        return Vec::new();
    };
    if stems.len() != chords.len() {
        return Vec::new();
    }
    let (up, size) = (first.is_up(), first.size);
    let mut slope = beam::place(&stems, up, size, engraving);
    let element = Element::Beam(first.entry.id);
    slope.follow(|handle| context.by_hand(element, handle));
    for (stem, (_, chord)) in stems.iter().zip(chords.iter_mut()) {
        if let Some(own) = &mut chord.stem {
            own.tip = slope.at(stem.x);
        }
    }
    let entries: Vec<&Chord<'_>> = chords.iter().map(|(_, chord)| &**chord).collect();
    draw_bars(&stems, &entries, (slope, up), engraving, ink)
}

/// Draws the beams of some stems below or above a slope. Returns their boxes.
pub(crate) fn draw_bars(
    stems: &[beam::Stem],
    chords: &[&Chord<'_>],
    (slope, up): (beam::Slope, bool),
    engraving: &melodia_model::Engraving,
    ink: &mut Ink,
) -> Vec<Rect> {
    let Some(first) = chords.first() else {
        return Vec::new();
    };
    let element = Element::Beam(first.entry.id);
    let size = first.size;
    let scale = |length: Length| length.scale(i32::from(size), 100);
    let inwards = if up { 1 } else { -1 };
    let thickness = scale(engraving.beam) * inwards;
    let step = scale(engraving.beam + engraving.beam_gap) * inwards;
    let half = scale(engraving.stem) / 2;
    let mut areas = Vec::new();
    let mut bar = |level: i32, from: Length, to: Length| {
        let (left, right) = (slope.at(from) + step * level, slope.at(to) + step * level);
        let point = |x, y| Point { x, y };
        ink.fill(
            Some(element),
            vec![
                PathStep::Move(point(from, left)),
                PathStep::Line(point(to, right)),
                PathStep::Line(point(to, right + thickness)),
                PathStep::Line(point(from, left + thickness)),
            ],
        );
        // In parts, so that a slope does not take all the room.
        let parts = 6;
        for part in 0..parts {
            let at = |part| from + (to - from).scale(part, parts);
            let ends = [at(part), at(part + 1)];
            let heights = ends.map(|x| slope.at(x) + step * level);
            let (top, bottom) = (heights[0].min(heights[1]), heights[0].max(heights[1]));
            areas.push(Rect::new(
                ends[0],
                top.min(top + thickness),
                ends[1],
                bottom.max(bottom + thickness),
            ));
        }
    };
    let most = stems.iter().map(|stem| stem.beams).max().unwrap_or(1);
    for level in 0..most {
        let reaches = |index: usize| stems[index].beams > level;
        // Whether the beam goes on from the stem before.
        let joined = |index: usize| {
            let together = match chords[index].entry.beam {
                melodia_model::Beam::Partial(beams) => level < beams,
                // Only the outer beam goes on over a rest.
                _ => level == 0 || follows(chords, index),
            };
            index > 0 && together && reaches(index - 1) && reaches(index)
        };
        let mut start = 0;
        for index in 0..stems.len() {
            if !joined(index) {
                start = index;
            }
            let goes_on = index + 1 < stems.len() && joined(index + 1);
            if !reaches(index) || goes_on {
                continue;
            }
            let (left, right) = (stems[start].x - half, stems[index].x + half);
            if start < index {
                bar(i32::from(level), left, right);
                continue;
            }
            // A single short note has a stub towards the note it belongs to.
            let stub = scale(sp(110));
            let to_left = index > 0 && (index + 1 == stems.len() || belongs_left(chords, index));
            if to_left {
                let room = (stems[index].x - stems[index - 1].x) / 2;
                bar(i32::from(level), right - stub.min(room), right);
            } else {
                let room = (stems[index + 1].x - stems[index].x) / 2;
                bar(i32::from(level), left, left + stub.min(room));
            }
        }
    }
    areas
}

/// Whether nothing is between a note and the one before it under a beam.
fn follows(chords: &[&Chord<'_>], index: usize) -> bool {
    let (chord, Some(before)) = (chords[index], chords[..index].last()) else {
        return true;
    };
    // Grace notes have no times.
    chord.at <= before.at + before.length
}

/// Whether a short note inside a beam completes the note before it, like the
/// sixteenth after a dotted eighth.
fn belongs_left(chords: &[&Chord<'_>], index: usize) -> bool {
    let chord = chords[index];
    if chord.length <= Fraction::ZERO {
        return true;
    }
    let pair = chord.length * Fraction::from(2);
    let into = chord.at / pair;
    into != Fraction::from(into.floor())
}

//! Lyrics: syllables under their notes, hyphens and extender lines.

use std::collections::{BTreeMap, HashMap, HashSet};

use melodia_model::{
    Element, EntryId, Fraction, Length, LyricConnection, LyricLine, LyricPlace, LyricSide,
    LyricStyle, Piece, StaffId, Syllable, TextLook, timed,
};

use crate::bar::Context;
use crate::chord::Chord;
use crate::ink::{Rect, Run, STAFF_HEIGHT, sp, text_box};
use crate::system::{Score, System};
use crate::{Point, words};

/// A syllable, and what its hyphens or line lead to.
pub(crate) struct Sung {
    entry: EntryId,
    line: LyricLine,
    start: Fraction,
    connection: LyricConnection,
    /// When the next syllable of the same voice starts.
    next: Option<Fraction>,
    /// When the last note starts on which it is held.
    held: Fraction,
}

impl Sung {
    /// The time that it has something to do with, up to the next syllable.
    pub(crate) fn span(&self) -> (Fraction, Fraction) {
        (self.start, self.next.unwrap_or(self.start).max(self.held))
    }
}

/// The syllables of every staff.
pub(crate) type Song = HashMap<StaffId, Vec<Sung>>;

/// The first word of every line of lyrics in every layer, with its measure.
pub(crate) type FirstWords = HashSet<(usize, EntryId, LyricLine)>;

/// How the syllables of a measure look.
#[derive(Clone, Copy)]
pub(crate) struct Looks<'a> {
    text: &'a TextLook,
    style: &'a LyricStyle,
    first: &'a FirstWords,
    measure: usize,
}

impl<'a> Looks<'a> {
    pub(crate) fn new(context: &'a Context<'_>, measure: usize) -> Self {
        let styles = &context.document.styles;
        Self {
            text: &styles.texts.lyrics,
            style: &styles.lyrics,
            first: &context.first_words,
            measure,
        }
    }

    fn has_number(&self, entry: EntryId, syllable: &Syllable) -> bool {
        let is_first = || self.first.contains(&(self.measure, entry, syllable.line));
        syllable.numbered || (self.style.numbers(syllable.line) && is_first())
    }
}

/// Follows every line of lyrics through a piece.
pub(crate) fn follow(piece: &Piece, starts: &[Fraction]) -> (Song, FirstWords) {
    let mut song = Song::new();
    let mut first_words = FirstWords::new();
    let mut begun: HashSet<(StaffId, usize, LyricLine)> = HashSet::new();
    // The last syllable of each line in each layer, and whether it still sounds.
    let mut open: BTreeMap<(StaffId, usize, LyricLine), (Sung, bool)> = BTreeMap::new();
    // Most layers have no words at all.
    let mut sung: HashSet<(StaffId, usize)> = HashSet::new();
    for (&staff, music) in piece.measures.iter().flat_map(|measure| &measure.music) {
        for (number, layer) in music.layers.iter().enumerate() {
            let mut entries = layer.passages().flat_map(|(_, entries)| entries);
            if entries.any(|entry| !entry.lyrics.is_empty()) {
                sung.insert((staff, number));
            }
        }
    }
    for ((index, measure), &start) in piece.measures.iter().enumerate().zip(starts) {
        for (&staff, music) in &measure.music {
            let layers = music.layers.iter().enumerate();
            for (number, layer) in layers.filter(|(number, _)| sung.contains(&(staff, *number))) {
                let entries = layer
                    .passages()
                    .flat_map(|(at, passage)| timed(at, passage).into_iter());
                for own in entries.filter(|own| own.entry.grace.is_none()) {
                    let from = start + own.at;
                    for syllable in &own.entry.lyrics {
                        let new = Sung {
                            entry: own.entry.id,
                            line: syllable.line,
                            start: from,
                            connection: syllable.connection,
                            next: None,
                            held: from,
                        };
                        let place = (staff, number, syllable.line);
                        if !syllable.text.runs.is_empty() && begun.insert(place) {
                            first_words.insert((index, own.entry.id, syllable.line));
                        }
                        if let Some((mut before, _)) = open.insert(place, (new, true)) {
                            before.next = Some(from);
                            song.entry(staff).or_default().push(before);
                        }
                    }
                    let same = open
                        .iter_mut()
                        .filter(|((on, layer, _), _)| (*on, *layer) == (staff, number));
                    for (_, (sung, sounds)) in same {
                        *sounds = *sounds && !own.entry.notes.is_empty();
                        if *sounds {
                            sung.held = from;
                        }
                    }
                }
            }
        }
    }
    for ((staff, _, _), (last, _)) in open {
        song.entry(staff).or_default().push(last);
    }
    (song, first_words)
}

/// Where spacing keeps lyrics apart, far below everything else.
const BAND: Length = sp(10_000);

/// How far the text of one note may reach past a barline.
const OVER_BARLINE: Length = sp(60);

/// What keeps lyrics from running through a barline of some width.
pub(crate) fn barline_box(width: Length) -> Rect {
    // The sides may cross. The distance to others comes out right.
    Rect {
        left: OVER_BARLINE,
        top: BAND,
        right: width - OVER_BARLINE,
        bottom: BAND * 10,
    }
}

/// The room that the lyrics of a chord need beside each other, from its beat.
pub(crate) fn boxes(chord: &Chord<'_>, looks: Looks<'_>) -> Vec<Rect> {
    let lyrics = chord.entry.lyrics.iter().filter(|_| !chord.is_extra);
    lyrics
        .filter(|syllable| !syllable.text.runs.is_empty())
        .map(|syllable| {
            let Placed { left, right, .. } = syllable_at(chord, syllable, looks);
            let after = match syllable.connection {
                LyricConnection::Hyphen => sp(55),
                LyricConnection::End | LyricConnection::Extender => sp(35),
            };
            let top = BAND + sp(200) * row_number(syllable.line);
            Rect::new(left, top, right + after, top + sp(100))
        })
        .collect()
}

/// Verses come first, then choruses, then sections.
fn row_number(line: LyricLine) -> i32 {
    match line {
        LyricLine::Verse(number) => i32::from(number.min(99)),
        LyricLine::Chorus(number) => 100 + i32::from(number.min(99)),
        LyricLine::Section(number) => 200 + i32::from(number.min(99)),
    }
}

/// A syllable with its edges, from the beat.
struct Placed {
    /// The number of the line, at the left edge.
    number: Option<Run>,
    left: Length,
    runs: Vec<Run>,
    /// Where the text starts.
    text: Length,
    right: Length,
}

fn syllable_at(chord: &Chord<'_>, syllable: &Syllable, looks: Looks<'_>) -> Placed {
    let look = looks.text;
    let runs = words::line(&syllable.text, look);
    let width = text_box(&runs).right;
    let is_held = syllable.connection == LyricConnection::Extender;
    let style = looks.style;
    let usual = if is_held {
        style.held_place
    } else {
        style.place
    };
    let LyricPlace { note, text } = syllable.place.unwrap_or(usual);
    let part = |side, width: Length| match side {
        LyricSide::Left => Length::ZERO,
        LyricSide::Centre => width / 2,
        LyricSide::Right => width,
    };
    let start = chord.x + part(note, chord.head_width()) - part(text, width);
    // The number hangs at the left, so that the words of all verses stay in line.
    let number = looks.has_number(chord.entry.id, syllable).then(|| {
        let (LyricLine::Verse(number) | LyricLine::Chorus(number) | LyricLine::Section(number)) =
            syllable.line;
        words::plain(&format!("{number}."), look)
    });
    let left = number.as_ref().map_or(start, |number| {
        let width = text_box(std::slice::from_ref(number)).right;
        start - width - look.size.scale(1, 4)
    });
    Placed {
        number,
        left,
        runs,
        text: start,
        right: start + width,
    }
}

struct Drawn {
    entry: EntryId,
    line: LyricLine,
    start: Fraction,
    left: Length,
    right: Length,
    /// The text and the number, each with its left edge.
    parts: Vec<(Length, Vec<Run>)>,
}

/// Draws the lyrics of a staff below everything that is there already.
pub(crate) fn draw(score: &Score<'_>, system: &mut System<'_>, index: usize) {
    let id = system.staves[index].id;
    let Some(song) = score.context.song.get(&id) else {
        return;
    };
    let look = &score.context.document.styles.texts.lyrics;
    let mut drawn: Vec<Drawn> = Vec::new();
    // Words stay under their own staff, also where another one shows the notes.
    let notes = system.staves.iter().flat_map(|staff| &staff.notes);
    let own = |entry: EntryId| score.context.entries.get(&entry).map(|own| own.0) == Some(id);
    for note in notes.filter(|note| !note.chord.is_extra && own(note.chord.entry.id)) {
        for syllable in &note.chord.entry.lyrics {
            let looks = Looks::new(&score.context, note.measure);
            let own = syllable_at(&note.chord, syllable, looks);
            let number = own.number.map(|run| (note.x + own.left, vec![run]));
            // The text comes first. The Lyrics tool looks for it.
            let parts = std::iter::once((note.x + own.text, own.runs)).chain(number);
            drawn.push(Drawn {
                entry: note.chord.entry.id,
                line: syllable.line,
                start: note.start,
                left: note.x + own.left,
                right: note.x + own.right,
                parts: parts.collect(),
            });
        }
    }
    let (from, to) = score.time_range(&system.measures);
    let connected = |sung: &&Sung| {
        let end = sung.next.unwrap_or(sung.held).max(sung.held);
        sung.connection != LyricConnection::End && sung.start < to && end >= from
    };
    let connected: Vec<&Sung> = song.iter().filter(connected).collect();

    let mut rows: Vec<LyricLine> = drawn.iter().map(|own| own.line).collect();
    rows.extend(connected.iter().map(|sung| sung.line));
    rows.sort_by_key(|&line| row_number(line));
    rows.dedup();
    let row = |line| rows.iter().position(|&own| own == line).unwrap_or(0);
    let step = look.size.scale(115, 100);
    let rise = look.size.scale(70, 100);
    let staff = &system.staves[index];
    // All syllables of a line stand at one height.
    let first = drawn
        .iter()
        .filter_map(|own| {
            let edge = staff.below.edge(own.left, own.right)?;
            let above = step * i32::try_from(row(own.line)).unwrap_or(0);
            Some(edge + sp(50) + rise - above)
        })
        .fold(STAFF_HEIGHT + sp(130) + rise, Length::max);
    let first = first + lowered(score, system.measures.start, id);
    let height = |line| first + step * i32::try_from(row(line)).unwrap_or(0);

    let mut areas = Vec::new();
    for own in &drawn {
        let element = Some(Element::Lyric(own.entry, own.line));
        for (x, runs) in &own.parts {
            let at = Point {
                x: *x,
                y: height(own.line),
            };
            areas.push(system.staves[index].ink.text(element, runs, at));
        }
    }
    for sung in connected {
        let syllable = |start| {
            let mut found = drawn.iter();
            found.find(|own| own.line == sung.line && own.start == start)
        };
        let element = Some(Element::Lyric(sung.entry, sung.line));
        let y = height(sung.line);
        let before = syllable(sung.start).map(|own| own.right);
        let left = before.unwrap_or(system.music_start - sp(40));
        if sung.connection == LyricConnection::Hyphen {
            let next = sung.next.and_then(syllable).map(|own| own.left);
            let later = sung.next.is_some_and(|next| next >= to);
            let Some(right) = next.or(later.then_some(system.width)) else {
                continue;
            };
            areas.extend(hyphens(system, index, element, look, (left, right, y)));
        } else if sung.held > sung.start && sung.held >= from {
            let left = left + sp(25);
            let right = if sung.held < to {
                system.right_of(id, sung.held)
            } else {
                system.width - sp(20)
            };
            if right > left + sp(50) {
                let thickness = score.context.engraving().staff_line;
                let (from, to) = (Point { x: left, y }, Point { x: right, y });
                system.staves[index].ink.line(element, from, to, thickness);
            }
        }
    }
    for area in areas {
        // Words need more white below them than notes do.
        let area = Rect::new(area.left, area.top, area.right, area.bottom + sp(50));
        system.staves[index].block(area);
    }
}

/// How far someone lowered the lyrics of a staff in a system.
fn lowered(score: &Score<'_>, first: usize, id: StaffId) -> Length {
    let context = &score.context;
    let own = context.piece.staff(id).map(|staff| staff.lower_lyrics);
    let here = score.settings(first).and_then(|own| own.staves.get(&id));
    context.document.styles.lyrics.lower
        + own.unwrap_or_default()
        + here.map_or(Length::ZERO, |own| own.lower_lyrics)
}

/// Draws the hyphens between two syllables, evenly spread.
fn hyphens(
    system: &mut System<'_>,
    index: usize,
    element: Option<Element>,
    look: &TextLook,
    (left, right, y): (Length, Length, Length),
) -> Vec<Rect> {
    let hyphen = [words::plain("-", look)];
    let width = text_box(&hyphen).right;
    let room = right - left;
    if room < width {
        return Vec::new();
    }
    let count = (room.units() / (look.size * 5).units()).max(1);
    (0..count)
        .map(|number| {
            let middle = left + room.scale(2 * number + 1, 2 * count);
            let x = middle - width / 2;
            let ink = &mut system.staves[index].ink;
            ink.text(element, &hyphen, Point { x, y })
        })
        .collect()
}

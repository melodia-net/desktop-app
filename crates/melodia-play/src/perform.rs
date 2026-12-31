//! Plays a piece as it is written.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use melodia_model::{
    ArpeggioDirection, ArticulationKind, Entry, ExpressionKind, Fraction, LineKind, MarkId, Piece,
    Scope, StaffId, TimedEntry, timed,
};

use crate::chords;
use crate::dynamics::{Loudness, loudness};
use crate::index::Index;
use crate::performance::{Note, Part, Performance, Sound, Volume};
use crate::route::route;
use crate::swing::{Late, Swing, late, stroke};
use crate::tempo::{Hold, tempo};
use crate::timeline::{Step, Timeline, time_of};

/// The gap after a note that is not slurred: a part of its length, and a time
/// that it is never longer than.
const GAP: (u32, Duration) = (16, Duration::from_millis(50));
/// The longest grace note.
const GRACE: Duration = Duration::from_millis(90);
/// Time between the notes of a rolled chord.
const ROLL: Duration = Duration::from_millis(35);
/// How often the volume changes in a hairpin.
const VOLUME_STEP: Duration = Duration::from_millis(25);
/// How the loudness of a sound follows velocity, against how it follows volume.
const VELOCITY_TO_VOLUME: f32 = 5.0 / 6.0;
/// How long and how hard the notes of [`try_notes`] are struck.
const TRIED: Duration = Duration::from_millis(500);
const TRIED_LEVEL: u8 = 80;
const PIZZICATO: Sound = Sound::instrument(45);

/// A piece, ready to be heard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rendition {
    /// What is played.
    pub performance: Performance,
    /// Which place of the piece is played when.
    pub timeline: Timeline,
    /// The staff that each part plays. A metronome comes after them.
    pub staves: Vec<StaffId>,
}

/// Plays a piece as it is written, with its repeats, tempo, dynamics and
/// articulations. `is_heard` chooses the staves that take part.
#[must_use]
pub fn perform(piece: &Piece, is_heard: impl Fn(StaffId) -> bool) -> Rendition {
    perform_with(piece, is_heard, None)
}

/// Plays a piece like [`perform`], but with another swing than the score asks
/// for if one is given.
#[must_use]
pub fn perform_with(
    piece: &Piece,
    is_heard: impl Fn(StaffId) -> bool,
    swing: Option<Swing>,
) -> Rendition {
    let index = Index::new(piece);
    let mut start = Fraction::ZERO;
    let steps = route(piece).into_iter().map(|measure| {
        let length = index.starts[measure + 1] - index.starts[measure];
        let step = Step {
            measure,
            start,
            length,
        };
        start += length;
        step
    });
    let steps: Vec<Step> = steps.collect();
    let tempo = tempo(piece, &steps, &holds(piece, &steps));
    let player = Player {
        loudness: loudness(piece, &index),
        slurs: slurs(piece, &index),
        pedals: pedals(piece, &index),
        late: late(piece, &steps, swing),
        timeline: Timeline::new(steps, &tempo),
        index,
        piece,
        parts: Vec::new(),
        staves: Vec::new(),
        numbers: HashMap::new(),
        notes: Vec::new(),
        volumes: Vec::new(),
    };
    player.play(is_heard)
}

/// The fermatas in the order in which they are played.
fn holds(piece: &Piece, steps: &[Step]) -> Vec<Hold> {
    let mut holds = Vec::new();
    for step in steps {
        for music in piece.measures[step.measure].music.values() {
            for (at, entries) in music.layers.iter().flat_map(|layer| layer.passages()) {
                for timed in timed(at, entries) {
                    let marks = timed.entry.articulations.iter();
                    let length = marks.filter_map(|mark| match mark.kind {
                        ArticulationKind::Fermata(length) => Some(length),
                        _ => None,
                    });
                    holds.extend(length.map(|length| Hold {
                        start: step.start + timed.at,
                        end: step.start + timed.at + timed.length,
                        length,
                    }));
                }
            }
        }
    }
    holds.retain(|hold| hold.start < hold.end);
    holds
}

/// The stretches under a slur, in written time. The last note is not in them.
fn slurs(piece: &Piece, index: &Index) -> HashMap<(StaffId, usize), Vec<(Fraction, Fraction)>> {
    let mut slurs: HashMap<_, Vec<_>> = HashMap::new();
    for line in &piece.lines {
        if let (LineKind::Slur(_), melodia_model::Anchor::Entry(first), Some((staff, start, _))) =
            (&line.kind, line.start, index.line(line))
            && let melodia_model::Anchor::Entry(last) = line.end
            && let (Some(first), Some(last)) = (index.entry(first), index.entry(last))
        {
            let own = slurs.entry((staff, first.layer)).or_default();
            own.push((start, last.start));
        }
    }
    slurs
}

/// The stretches with the pedal down, in written time. A pedal is for all
/// staves of an instrument.
fn pedals(piece: &Piece, index: &Index) -> BTreeMap<StaffId, Vec<(Fraction, Fraction)>> {
    let mut pedals: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for line in &piece.lines {
        if let (LineKind::Pedal(_), Some((staff, start, end))) = (&line.kind, index.line(line)) {
            let instrument = piece.instrument_of(staff);
            for staff in instrument.map_or(&[staff][..], |instrument| &instrument.staves) {
                pedals.entry(*staff).or_default().push((start, end));
            }
        }
    }
    pedals
}

struct Player<'a> {
    piece: &'a Piece,
    index: Index,
    loudness: BTreeMap<StaffId, Loudness>,
    slurs: HashMap<(StaffId, usize), Vec<(Fraction, Fraction)>>,
    pedals: BTreeMap<StaffId, Vec<(Fraction, Fraction)>>,
    late: Late,
    timeline: Timeline,
    parts: Vec<Part>,
    /// The staff of each part.
    staves: Vec<StaffId>,
    /// The number of the part for each sound of each staff.
    numbers: HashMap<(StaffId, Sound), usize>,
    notes: Vec<Note>,
    volumes: Vec<Volume>,
}

/// A note in played musical time.
#[derive(Clone, Copy)]
struct Tone {
    staff: StaffId,
    key: u8,
    start: Fraction,
    /// Where the last of its tied notes starts.
    last: Fraction,
    end: Fraction,
    /// When it really starts, which can be a little beside the beat.
    from: Duration,
    /// How loud the music is here, and what this note has above it.
    level: u8,
    accent: u8,
    sound: Sound,
    touch: Touch,
    is_tied: bool,
}

/// How long a note is held.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Touch {
    /// Until just before the next one.
    Usual,
    /// All of its length.
    Full,
    /// This part of its length, in percent.
    Short(u32),
    /// Exactly this long.
    For(Duration),
}

/// A stretch with a hairpin and all held notes that it touches. They are struck
/// at one level, and the volume does the rest.
struct Swell {
    start: Fraction,
    end: Fraction,
    level: u8,
}

impl Player<'_> {
    fn play(mut self, is_heard: impl Fn(StaffId) -> bool) -> Rendition {
        let staves: Vec<StaffId> = self.piece.staves.iter().map(|staff| staff.id).collect();
        for staff in staves.into_iter().filter(|staff| is_heard(*staff)) {
            let tones = self.tones(staff);
            self.play_tones(staff, &tones);
            if !self.piece.silent_chords {
                self.play_chords(staff);
            }
        }
        Rendition {
            staves: self.staves,
            performance: Performance::new(self.parts, self.notes, self.volumes)
                .lasting(self.timeline.end()),
            timeline: self.timeline,
        }
    }

    /// Plays the chord symbols of a staff on a piano, each until the next one.
    fn play_chords(&mut self, staff: StaffId) {
        let mut chords = Vec::new();
        for step in &self.timeline.steps {
            let measure = &self.piece.measures[step.measure];
            let own = measure.chords.iter();
            let own = own.filter(|chord| chord.staff == staff && chord.at < step.length);
            let mut own: Vec<_> = own.collect();
            own.sort_by_key(|chord| chord.at);
            let written = self.index.starts[step.measure];
            chords.extend(own.into_iter().map(|chord| {
                let level = self.loudness[&staff].at(written + chord.at);
                (step.start + chord.at, chords::keys(chord), level)
            }));
        }
        let last = self.timeline.steps.last();
        let end = last.map_or(Fraction::ZERO, |step| step.start + step.length);
        for (index, (start, keys, level)) in chords.iter().enumerate() {
            let until = chords.get(index + 1).map_or(end, |(next, ..)| *next);
            if keys.is_empty() || until <= *start {
                continue;
            }
            let (start, end) = (self.time(staff, *start), self.time(staff, until));
            let part = self.part(staff, Sound::PIANO);
            self.notes.extend(keys.iter().map(|&key| Note {
                part,
                start,
                end,
                key,
                // The melody stays in front.
                velocity: (level / 4 * 3).max(1),
            }));
        }
    }

    /// When a staff plays something, with its swing.
    fn time(&self, staff: StaffId, played: Fraction) -> Duration {
        let time = self.timeline.time(played);
        let Some(late) = self.late.get(&(staff, played)) else {
            return time;
        };
        // A fermata only starts with the note.
        let before = time.saturating_sub(Duration::from_nanos(1));
        time + time_of(*late - played, self.timeline.pace(before))
    }

    /// Everything that a staff plays, with ties joined.
    fn tones(&self, staff: StaffId) -> Vec<Tone> {
        let sound = sound_of(self.piece, staff);
        let is_string = sound.bank == 0 && matches!(sound.program, 40..=43 | 48 | 49);
        let plucked = if is_string {
            self.plucked(staff)
        } else {
            Vec::new()
        };
        let mut result: Vec<Tone> = Vec::new();
        // Notes that are tied to one that has yet to come, by their index.
        let mut tied: HashMap<u8, usize> = HashMap::new();
        for step in &self.timeline.steps {
            let measure = &self.piece.measures[step.measure];
            let Some(music) = measure.music.get(&staff) else {
                continue;
            };
            let mut tones = Vec::new();
            for (layer, content) in music.layers.iter().enumerate() {
                for (at, entries) in content.passages() {
                    let sound = |written: Fraction| {
                        let changes = plucked.partition_point(|(at, _)| *at <= written);
                        match plucked[..changes].last() {
                            Some((_, true)) => PIZZICATO,
                            _ => sound,
                        }
                    };
                    self.read((staff, layer), step, sound, &timed(at, entries), &mut tones);
                }
            }
            tones.sort_by_key(|tone| tone.start);
            for tone in tones {
                // Another voice can play the same key while it is held.
                let before = tied.get(&tone.key).copied().filter(|index| {
                    result[*index].end == tone.start && !matches!(tone.touch, Touch::For(_))
                });
                if before.is_some() {
                    tied.remove(&tone.key);
                }
                // A tied note goes on in the way it was struck.
                let index = before.unwrap_or(result.len());
                if let Some(before) = before.and_then(|index| result.get_mut(index)) {
                    (before.last, before.end, before.touch) = (tone.last, tone.end, tone.touch);
                } else {
                    result.push(tone);
                }
                if tone.is_tied {
                    tied.insert(tone.key, index);
                }
            }
        }
        result
    }

    /// Where the strings of a staff start and stop plucking, in written time.
    fn plucked(&self, staff: StaffId) -> Vec<(Fraction, bool)> {
        let mut changes = Vec::new();
        for (measure, start) in self.piece.measures.iter().zip(&self.index.starts) {
            for expression in &measure.expressions {
                if let ExpressionKind::Technique(text) = &expression.kind
                    && [Scope::Piece, Scope::Staff(staff)].contains(&expression.scope)
                {
                    let words = text.to_plain().to_lowercase();
                    let is_plucked = words.contains("pizz");
                    if is_plucked || words.contains("arco") {
                        changes.push((*start + expression.at, is_plucked));
                    }
                }
            }
        }
        changes.sort_by_key(|(at, _)| *at);
        changes
    }

    /// Turns the entries of one voice into tones.
    fn read(
        &self,
        voice: (StaffId, usize),
        step: &Step,
        sound: impl Fn(Fraction) -> Sound,
        entries: &[TimedEntry<'_>],
        tones: &mut Vec<Tone>,
    ) {
        let loudness = &self.loudness[&voice.0];
        let slurs = self.slurs.get(&voice).map_or(&[][..], Vec::as_slice);
        let mut graces: Vec<&Entry> = Vec::new();
        let mut last: Option<Tone> = None;
        for timed in entries {
            if timed.entry.silent {
                continue;
            }
            if timed.entry.grace.is_some() {
                graces.push(timed.entry);
                continue;
            }
            // Music beyond the end of the measure has no time to be played in.
            if timed.at >= step.length {
                break;
            }
            let written = self.index.starts[step.measure] + timed.at;
            let start = step.start + timed.at;
            let is_slurred = slurs
                .iter()
                .any(|(start, end)| (*start..*end).contains(&written));
            let usual = if is_slurred {
                Touch::Full
            } else {
                Touch::Usual
            };
            let (touch, accent) = touch(timed.entry, usual);
            let mut tone = Tone {
                staff: voice.0,
                key: 0,
                start,
                last: start,
                end: (start + timed.length).min(step.start + step.length),
                from: self.time(voice.0, start),
                level: loudness.at(written),
                accent: accent + loudness.accent(written),
                sound: sound(written),
                touch,
                is_tied: false,
            };
            tone.from += self.play_graces(&graces, &tone, tones);
            graces.clear();
            self.play_entry(step.measure, timed.entry, &tone, tones);
            last = Some(tone);
        }
        // Grace notes at the end, as after a trill.
        if let Some(last) = last {
            let beat = Tone {
                start: last.end,
                last: last.end,
                from: self.time(voice.0, last.end),
                ..last
            };
            self.play_graces(&graces, &beat, tones);
        }
    }

    /// Plays grace notes before the beat, or on it where there is no room.
    /// Returns how long the note after them has to wait.
    fn play_graces(&self, graces: &[&Entry], beat: &Tone, tones: &mut Vec<Tone>) -> Duration {
        let unit = beat.start + Fraction::new(1, 32);
        let quick = (self.timeline.time(unit) - self.timeline.time(beat.start)).min(GRACE);
        let all = quick * u32::try_from(graces.len()).unwrap_or(0);
        let wait = if beat.from < all { all } else { Duration::ZERO };
        for (number, grace) in (0_u32..).zip(graces) {
            for key in grace.notes.iter().filter_map(|note| key(note, beat.sound)) {
                tones.push(Tone {
                    key,
                    end: beat.start,
                    from: beat.from + wait - all + quick * number,
                    accent: 0,
                    touch: Touch::For(quick),
                    ..*beat
                });
            }
        }
        wait
    }

    fn play_entry(&self, measure: usize, entry: &Entry, tone: &Tone, tones: &mut Vec<Tone>) {
        let rolled = entry.articulations.iter().find_map(|mark| match mark.kind {
            ArticulationKind::Arpeggio(direction) => Some(direction),
            _ => None,
        });
        let size = |entry: &Entry| u32::try_from(entry.notes.len()).unwrap_or(1);
        let own = size(entry);
        // A roll that goes on over several staves counts all of their notes.
        let part = |chords: &Vec<(MarkId, &Entry)>| {
            let place = chords.iter().position(|(_, chord)| chord.id == entry.id)?;
            let below: u32 = chords[place + 1..].iter().map(|chord| size(chord.1)).sum();
            let all: u32 = chords.iter().map(|chord| size(chord.1)).sum();
            Some((below, all))
        };
        let joined = rolled.map(|_| self.piece.joined_rolls(measure));
        let (below, count) = (joined.iter().flatten().find_map(part)).unwrap_or((0, own.max(1)));
        let length = self.time(tone.staff, tone.end).saturating_sub(tone.from);
        // A short chord is rolled faster.
        let roll = ROLL.min(length / 2 / count);
        for (number, note) in (0_u32..).zip(&entry.notes) {
            let Some(key) = key(note, tone.sound) else {
                continue;
            };
            let place = match rolled {
                None => 0,
                Some(ArpeggioDirection::Down) => count - 1 - below - number,
                Some(ArpeggioDirection::Up | ArpeggioDirection::Unmarked) => below + number,
            };
            let note = Tone {
                key,
                from: tone.from + roll * place,
                is_tied: note.tie.is_some_and(|tie| !tie.let_ring),
                ..*tone
            };
            match stroke(entry) {
                Some(stroke) => {
                    let mut start = tone.start;
                    while start < tone.end {
                        let end = (start + stroke).min(tone.end);
                        tones.push(Tone {
                            start,
                            last: start,
                            end,
                            from: self.time(tone.staff, start).max(note.from),
                            touch: Touch::Full,
                            accent: if start == tone.start { note.accent } else { 0 },
                            is_tied: false,
                            ..note
                        });
                        start = end;
                    }
                }
                None => tones.push(note),
            }
        }
    }

    /// Gives tones their real length and loudness.
    fn play_tones(&mut self, staff: StaffId, tones: &[Tone]) {
        let swells = self.swells(staff, tones);
        let pedals: Vec<(Duration, Duration)> = self
            .played(self.pedals.get(&staff).map_or(&[][..], Vec::as_slice))
            .into_iter()
            .map(|(start, end)| (self.time(staff, start), self.time(staff, end)))
            .collect();
        for tone in tones {
            let length = self.time(staff, tone.end).saturating_sub(tone.from);
            let length = match tone.touch {
                Touch::Usual => length - (length / GAP.0).min(GAP.1),
                Touch::Full => length,
                Touch::Short(percent) => {
                    // Only the last of its tied notes is short.
                    let last = self.time(staff, tone.last).saturating_sub(tone.from);
                    last + length.saturating_sub(last) * percent / 100
                }
                Touch::For(length) => length,
            };
            let mut end = tone.from + length;
            let pedal = pedals.iter().find(|(down, up)| *down < end && end < *up);
            if let Some((_, up)) = pedal {
                end = *up;
            }
            let swell = swells.iter().find(|swell| swell.holds(tone));
            let level = swell.map_or(tone.level, |swell| swell.level);
            let part = self.part(staff, tone.sound);
            self.notes.push(Note {
                part,
                start: tone.from,
                end,
                key: tone.key,
                velocity: level.saturating_add(tone.accent).clamp(1, 127),
            });
        }
        for (number, swell) in swells.iter().enumerate() {
            // The last note keeps its volume while it dies away, so the volume
            // goes back only when something new is played.
            let notes = tones.iter().filter(|tone| tone.start >= swell.end);
            let notes = notes.map(|tone| tone.from.min(self.time(staff, tone.start)));
            let next = swells.get(number + 1);
            let next = next.map(|swell| self.time(staff, swell.start));
            let back = notes.chain(next).min();
            // Grace notes come before it.
            let own = tones.iter().filter(|tone| swell.holds(tone));
            let from = own.map(|tone| tone.from).min();
            self.shape(staff, swell, from, back);
        }
    }

    fn part(&mut self, staff: StaffId, sound: Sound) -> usize {
        let (parts, staves) = (&mut self.parts, &mut self.staves);
        *self.numbers.entry((staff, sound)).or_insert_with(|| {
            parts.push(Part { sound });
            staves.push(staff);
            parts.len() - 1
        })
    }

    /// Finds written stretches in the performance, once for each time that they
    /// are played.
    fn played(&self, written: &[(Fraction, Fraction)]) -> Vec<(Fraction, Fraction)> {
        let mut result = Vec::new();
        for (start, end) in written {
            let mut open: Option<(Fraction, Fraction)> = None;
            let mut before = None;
            for step in &self.timeline.steps {
                // When a repeated passage starts again, so does the stretch.
                let goes_on = before
                    .replace(step.measure)
                    .is_some_and(|it| it < step.measure);
                let from = self.index.starts[step.measure];
                let start = (*start - from).max(Fraction::ZERO);
                let end = (*end - from).min(step.length);
                if start >= end {
                    continue;
                }
                let (start, end) = (step.start + start, step.start + end);
                match &mut open {
                    Some((_, last)) if goes_on && *last == start => *last = end,
                    _ => result.extend(open.replace((start, end))),
                }
            }
            result.extend(open);
        }
        result
    }

    fn swells(&self, staff: StaffId, tones: &[Tone]) -> Vec<Swell> {
        let loudness = &self.loudness[&staff];
        let held: Vec<&Tone> = tones.iter().filter(|tone| is_held(tone.sound)).collect();
        if held.is_empty() {
            return Vec::new();
        }
        let mut stretches = Vec::new();
        for hairpin in &loudness.hairpins {
            let peak = hairpin.from.max(hairpin.to);
            let played = self.played(&[(hairpin.start, hairpin.end)]);
            stretches.extend(played.into_iter().map(|(start, end)| (start, end, peak)));
        }
        for (start, end, _) in &mut stretches {
            // Tones are nearly in order, so going through them both ways finds
            // those that hang together.
            for tone in held.iter().rev() {
                if tone.start < *start && *start < tone.end {
                    *start = tone.start;
                }
            }
            for tone in &held {
                if tone.start < *end && *end < tone.end {
                    *end = tone.end;
                }
            }
        }
        stretches.sort_unstable();
        let mut swells: Vec<Swell> = Vec::new();
        for (start, end, level) in stretches {
            match swells.last_mut() {
                Some(last) if start < last.end => {
                    last.end = last.end.max(end);
                    last.level = last.level.max(level);
                }
                _ => swells.push(Swell { start, end, level }),
            }
        }
        for swell in &mut swells {
            // Marks between the hairpins can be louder still.
            let loudest = self.levels(staff, swell).map(|(_, level)| level).max();
            swell.level = swell.level.max(loudest.unwrap_or(1));
        }
        swells
    }

    /// The loudness during a swell, in small steps.
    fn levels(&self, staff: StaffId, swell: &Swell) -> impl Iterator<Item = (Duration, u8)> {
        let loudness = &self.loudness[&staff];
        let (start, end) = (self.time(staff, swell.start), self.time(staff, swell.end));
        std::iter::successors(Some(start), |time| Some(*time + VOLUME_STEP))
            .take_while(move |time| *time < end)
            .filter_map(|time| {
                let place = self.timeline.place(time)?;
                Some((
                    time,
                    loudness.at(self.index.starts[place.measure] + place.at),
                ))
            })
    }

    /// Follows a hairpin with the volume, which is ready at `from` and goes back
    /// to full at `back`.
    fn shape(
        &mut self,
        staff: StaffId,
        swell: &Swell,
        from: Option<Duration>,
        back: Option<Duration>,
    ) {
        let mut levels: Vec<_> = self.levels(staff, swell).collect();
        if let (Some((start, _)), Some(from)) = (levels.first_mut(), from) {
            *start = from.min(*start);
        }
        levels.extend(back.map(|back| (back, swell.level)));
        let parts = self.numbers.iter();
        let parts: Vec<usize> = parts
            .filter(|((own, sound), _)| *own == staff && is_held(*sound))
            .map(|(_, part)| *part)
            .collect();
        for part in parts {
            let mut last = None;
            for (time, level) in &levels {
                let share = f32::from(*level) / f32::from(swell.level);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "it is from 0 to 127"
                )]
                let level = (127.0 * share.min(1.0).powf(VELOCITY_TO_VOLUME)).round() as u8;
                if last.replace(level) != Some(level) {
                    self.volumes.push(Volume {
                        part,
                        time: *time,
                        level,
                    });
                }
            }
        }
    }
}

impl Swell {
    fn holds(&self, tone: &Tone) -> bool {
        is_held(tone.sound) && self.start <= tone.start && tone.start < self.end
    }
}

/// The sound of the instrument that plays a staff.
#[must_use]
pub fn sound_of(piece: &Piece, staff: StaffId) -> Sound {
    let instrument = piece.instrument_of(staff);
    match instrument.map(|instrument| instrument.sound) {
        Some(melodia_model::Sound::Program(program)) => Sound::instrument(program.min(127)),
        Some(melodia_model::Sound::Percussion) => Sound::drums(0),
        Some(melodia_model::Sound::Unset) | None => Sound::PIANO,
    }
}

/// Plays notes together for a moment, with the instrument of a staff. It lets
/// someone hear what they write.
#[must_use]
pub fn try_notes(piece: &Piece, staff: StaffId, notes: &[melodia_model::Note]) -> Performance {
    let sound = sound_of(piece, staff);
    let keys = notes.iter().filter_map(|note| key(note, sound));
    let notes = keys.map(|key| Note {
        part: 0,
        start: Duration::ZERO,
        end: TRIED,
        key,
        velocity: TRIED_LEVEL,
    });
    Performance::new(vec![Part { sound }], notes.collect(), Vec::new())
}

/// Whether a sound goes on while its key is held. The others die away by
/// themselves, so a hairpin only changes how hard each note is struck.
fn is_held(sound: Sound) -> bool {
    sound.bank == 0 && matches!(sound.program, 16..=23 | 40..=44 | 48..=103 | 109..=111)
}

/// The MIDI key of a note. Quarter tones go to the key below.
fn key(note: &melodia_model::Note, sound: Sound) -> Option<u8> {
    if sound == Sound::drums(0) {
        return Some(note.drum.unwrap_or_else(|| usual_drum(note)).min(127));
    }
    let key = note.pitch.midi_quarter_tones().div_euclid(2);
    u8::try_from(key).ok().filter(|key| *key < 128)
}

/// The drum that is usually written at a place on the staff. The pitch is the
/// one that the place has with a treble clef.
fn usual_drum(note: &melodia_model::Note) -> u8 {
    let is_cross = note.head == melodia_model::NoteHead::Cross;
    match (note.pitch.midi_quarter_tones().div_euclid(2), is_cross) {
        // Pedal hi-hat and bass drum.
        (..=63, _) => 44,
        (64..=66, _) => 36,
        // Toms from low to high, around the snare drum.
        (67..=70, false) => 41,
        (74..=75, false) => 47,
        (76..=77, false) => 50,
        // Side stick, ride, closed hi-hat and crash.
        (67..=73, true) => 37,
        (74..=77, true) => 51,
        (78..=80, _) => 42,
        (81.., _) => 49,
        // The snare drum.
        _ => 38,
    }
}

/// How articulations change the length and loudness of a note.
fn touch(entry: &Entry, usual: Touch) -> (Touch, u8) {
    let (mut touch, mut accent) = (usual, 0);
    for mark in &entry.articulations {
        match mark.kind {
            ArticulationKind::Staccato => touch = Touch::Short(50),
            ArticulationKind::Staccatissimo => touch = Touch::Short(30),
            ArticulationKind::Portato => touch = Touch::Short(75),
            ArticulationKind::Tenuto => touch = Touch::Full,
            ArticulationKind::BreathMark | ArticulationKind::Caesura => touch = Touch::Short(80),
            ArticulationKind::Accent => accent = accent.max(16),
            ArticulationKind::Marcato => {
                accent = accent.max(24);
                if touch == Touch::Usual {
                    touch = Touch::Short(85);
                }
            }
            _ => {}
        }
    }
    (touch, accent)
}

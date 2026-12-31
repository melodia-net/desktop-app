//! Clefs, keys and time signatures.

use std::collections::BTreeMap;

use melodia_model::{
    Alteration, Anchor, Barline, ChordNote, Clef, ClefChange, Ending, Fraction, Interval,
    KeyChange, KeySignature, MarkId, Measure, MeasureId, Mode, Navigation, NavigationKind, Note,
    NoteId, Piece, StaffId, TimeSignature,
};

use crate::change::Change;
use crate::clip::{Clip, Timeline, empty, signature_at};
use crate::command::Refusal;
use crate::enter::Written;
use crate::find::{self, Slot};
use crate::region::Span;
use crate::{measures, modify};

/// How far a new clef, key or time signature holds. What was there before
/// comes back after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    /// To the end of a measure.
    Measure(MeasureId),
    /// To a moment in a measure. Only clefs can change there, so keys and time
    /// signatures hold to the end of that measure.
    Moment(MeasureId, Fraction),
    /// To the next change of the same kind.
    Next,
    /// To the end of the piece.
    End,
}

/// What happens to the notes when their key changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyNotes {
    /// They move with the key, upwards or downwards.
    Transpose {
        /// Upwards.
        up: bool,
    },
    /// They sound the same and are spelled the same.
    Keep,
    /// They sound the same, and are spelled as is usual in the new key.
    Respell,
    /// They stay on their lines and spaces, and follow the new key.
    KeepLines,
}

/// The measures from one on, up to the end or to the first later one that
/// has something.
fn reach(
    piece: &Piece,
    first: usize,
    extent: Extent,
    has: impl Fn(&Measure) -> bool,
) -> Result<usize, Refusal> {
    let count = piece.measures.len();
    let end = match extent {
        Extent::End => count,
        Extent::Next => (first + 1..count)
            .find(|index| has(&piece.measures[*index]))
            .unwrap_or(count),
        Extent::Measure(id) => piece.measure_index(id).ok_or(Refusal::Gone)? + 1,
        Extent::Moment(id, at) => {
            let index = piece.measure_index(id).ok_or(Refusal::Gone)?;
            index + usize::from(at > Fraction::ZERO)
        }
    };
    (first < end).then_some(end).ok_or(Refusal::NotPossible)
}

pub(crate) fn set_clef(
    change: &mut Change<'_>,
    staves: &[StaffId],
    (measure, at): (MeasureId, Fraction),
    extent: Extent,
    clef: Clef,
) -> Result<Written, Refusal> {
    let (piece, first) = find::moment(change.document(), measure, at)?;
    let from = (first, at);
    for &staff in staves {
        let content = &change.document().pieces[piece];
        let own = content.staff(staff).ok_or(Refusal::Gone)?.clef;
        // All changes on the staff, with their places.
        let changes = |piece: &Piece| -> Vec<(usize, ClefChange)> {
            let measures = piece.measures.iter().enumerate();
            let changes = measures.filter_map(|(index, measure)| {
                let music = measure.music.get(&staff)?;
                Some(music.clefs.iter().map(move |change| (index, *change)))
            });
            changes.flatten().collect()
        };
        let old = changes(content);
        let next = old
            .iter()
            .map(|(index, change)| (*index, change.at))
            .find(|place| *place > from);
        let end = match extent {
            Extent::Next => next,
            Extent::End => None,
            Extent::Measure(id) => Some((
                content.measure_index(id).ok_or(Refusal::Gone)? + 1,
                Fraction::ZERO,
            )),
            Extent::Moment(id, at) => {
                let index = content.measure_index(id).ok_or(Refusal::Gone)?;
                if at >= content.measure_length(index) {
                    Some((index + 1, Fraction::ZERO))
                } else {
                    Some((index, at))
                }
            }
        };
        let end = end.filter(|(index, _)| *index < content.measures.len());
        if end.is_some_and(|end| end <= from) {
            return Err(Refusal::NotPossible);
        }
        let after = end.map(|(index, at)| content.clef_at(staff, index, at));
        // The clef just before.
        let before = old
            .iter()
            .rev()
            .find(|(index, change)| (*index, change.at) < from);
        let before = before.map_or(own, |(_, change)| change.clef);

        for (index, old) in &old {
            let place = (*index, old.at);
            if place >= from && end.is_none_or(|end| place < end) {
                let clefs = &mut change.measure(piece, *index).0.staff_mut(staff).clefs;
                clefs.retain(|change| change.at != old.at);
            }
        }
        if from == (0, Fraction::ZERO) {
            // A piece starts with the clef of the staff itself.
            if own != clef {
                let staves = change.staves(piece);
                if let Some(staff) = staves.iter_mut().find(|own| own.id == staff) {
                    staff.clef = clef;
                }
            }
        } else if before != clef {
            put_clef(change, piece, staff, from, clef);
        }
        if let (Some((index, at)), Some(after)) = (end, after) {
            let is_there = old.iter().any(|(own, old)| (*own, old.at) == (index, at));
            if after == clef && is_there {
                let clefs = &mut change.measure(piece, index).0.staff_mut(staff).clefs;
                clefs.retain(|change| change.at != at);
            } else if after != clef && !is_there {
                put_clef(change, piece, staff, (index, at), after);
            }
        }
    }
    Ok((None, None))
}

fn put_clef(
    change: &mut Change<'_>,
    piece: usize,
    staff: StaffId,
    (index, at): (usize, Fraction),
    clef: Clef,
) {
    let clefs = &mut change.measure(piece, index).0.staff_mut(staff).clefs;
    let place = clefs.partition_point(|change| change.at < at);
    let hidden = false;
    clefs.insert(place, ClefChange { at, clef, hidden });
}

/// Writes something that holds from a measure on, and what was there before
/// after its end.
fn set<T: Clone + PartialEq>(
    change: &mut Change<'_>,
    piece: usize,
    (first, end): (usize, usize),
    new: &T,
    at: impl Fn(&Piece, usize) -> T,
    has: impl Fn(&Measure) -> bool,
    put: impl Fn(&mut Measure, Option<T>),
) {
    let content = &change.document().pieces[piece];
    let before = first.checked_sub(1).map(|index| at(content, index));
    let after = (end < content.measures.len()).then(|| at(content, end));
    let is_there = content.measures.get(end).is_some_and(&has);
    for index in first..end {
        if has(&change.document().pieces[piece].measures[index]) {
            put(change.measure(piece, index).0, None);
        }
    }
    if before.is_none_or(|before| before != *new) {
        put(change.measure(piece, first).0, Some(new.clone()));
    }
    match after {
        Some(after) if after == *new && is_there => put(change.measure(piece, end).0, None),
        Some(after) if after != *new && !is_there => {
            put(change.measure(piece, end).0, Some(after));
        }
        _ => {}
    }
}

/// The key of the whole score at a measure.
fn common_key(piece: &Piece, index: usize) -> KeySignature {
    let before = piece.measures[..=index].iter().rev();
    let latest = before.filter_map(|measure| measure.key).next();
    latest.unwrap_or_default().key
}

pub(crate) fn set_key(
    change: &mut Change<'_>,
    measure: MeasureId,
    extent: Extent,
    key: KeySignature,
    notes: KeyNotes,
) -> Result<Written, Refusal> {
    if !(-7..=7).contains(&key.fifths) {
        return Err(Refusal::OutOfRange);
    }
    let (piece, first) = find::measure(change.document(), measure)?;
    let has = |measure: &Measure| measure.key.is_some();
    let end = reach(&change.document().pieces[piece], first, extent, has)?;
    let mut ties = ties_over(change, piece, end);
    if let Some(before) = first.checked_sub(1) {
        ties.extend(ties_over(change, piece, before + 1));
    }
    for index in first..end {
        let old = common_key(&change.document().pieces[piece], index);
        if old != key && notes != KeyNotes::Keep {
            move_music(change, piece, index, (old, key), notes)?;
        }
    }
    let put = |measure: &mut Measure, key: Option<KeySignature>| {
        measure.key = key.map(|key| KeyChange { key, hidden: false });
    };
    set(change, piece, (first, end), &key, common_key, has, put);
    for (note, next) in ties {
        let pitch = |id| change.find_note(id).map(|(_, _, note)| note.pitch);
        if pitch(note)? != pitch(next)? {
            let (_, owner, _) = change.find_note(note)?;
            modify::entry(change, owner, |entry| {
                for own in entry.notes.iter_mut().filter(|own| own.id == note) {
                    own.tie = None;
                }
            })?;
        }
    }
    Ok((None, None))
}

/// The notes before a measure that are tied to notes in it.
fn ties_over(change: &Change<'_>, piece: usize, index: usize) -> Vec<(NoteId, NoteId)> {
    let document = change.document();
    let content = &document.pieces[piece];
    if index == 0 || index >= content.measures.len() {
        return Vec::new();
    }
    let mut ties = Vec::new();
    for (&staff, music) in &content.measures[index - 1].music {
        for (layer, own) in music.layers.iter().enumerate() {
            let Some(last) = own.first.last() else {
                continue;
            };
            let slot = Slot {
                piece,
                measure: index - 1,
                staff,
                layer,
                passage: None,
            };
            let Some((_, next)) = find::next_entry(document, slot, own.first.len() - 1) else {
                continue;
            };
            let tied = last
                .notes
                .iter()
                .filter(|note| note.tie.is_some_and(|tie| !tie.let_ring));
            ties.extend(tied.filter_map(|note| {
                let same = next.notes.iter().find(|next| next.pitch == note.pitch)?;
                Some((note.id, same.id))
            }));
        }
    }
    ties
}

/// The place of the tonic in the circle of fifths.
fn tonic(key: KeySignature) -> i32 {
    i32::from(key.fifths)
        + match key.mode {
            Mode::Major => 0,
            Mode::Minor => 3,
        }
}

/// The way from the tonic of a key to that of another, less than an octave.
fn way(old: KeySignature, new: KeySignature, up: bool) -> Interval {
    let fifths = tonic(new) - tonic(old);
    if fifths == 0 {
        return Interval::UNISON;
    }
    // A fifth is 4 steps and 7 semitones. Whole octaves come off again.
    let octaves = (fifths * 7).div_euclid(12);
    let mut way = Interval {
        steps: fifths * 4 - octaves * 7,
        semitones: fifths * 7 - octaves * 12,
    };
    if !up && way.semitones > 0 {
        way.steps -= 7;
        way.semitones -= 12;
    }
    way
}

fn move_music(
    change: &mut Change<'_>,
    piece: usize,
    index: usize,
    (old, new): (KeySignature, KeySignature),
    how: KeyNotes,
) -> Result<(), Refusal> {
    let content = &change.document().pieces[piece];
    // A staff with a key of its own does not follow, and a drum has no key.
    let follows = |staff: &StaffId| {
        let measures = content.measures[..=index].iter();
        let mut own = measures.filter_map(|measure| measure.music.get(staff)?.key);
        own.next().is_none()
            && content.clef_at(*staff, index, Fraction::ZERO).sign
                != melodia_model::ClefSign::Percussion
    };
    let staves: Vec<_> = content.staves.iter().map(|staff| staff.id).collect();
    let staves: Vec<_> = staves.into_iter().filter(|staff| follows(staff)).collect();
    let measure = &content.measures[index];
    let has_notes = |staff: &StaffId| {
        let layers = measure.music.get(staff).map(|music| &music.layers);
        let mut layers = layers.into_iter().flatten();
        layers.any(|layer| !layer.is_empty())
    };
    if !staves.iter().any(has_notes) && measure.chords.is_empty() {
        return Ok(());
    }
    let interval = match how {
        KeyNotes::Transpose { up } => way(old, new, up),
        _ => Interval::UNISON,
    };
    if interval == Interval::UNISON && matches!(how, KeyNotes::Transpose { .. }) {
        return Ok(());
    }
    let pitch = |note: &Note| {
        let pitch = note.pitch;
        Ok(match how {
            KeyNotes::Keep => pitch,
            KeyNotes::Transpose { .. } => pitch.transposed(interval),
            KeyNotes::Respell => {
                let sound = pitch.midi_quarter_tones();
                match u8::try_from(sound / 2) {
                    Ok(sound_key) if sound % 2 == 0 => new.spell(sound_key),
                    // No key has quarter tones.
                    _ => pitch,
                }
            }
            KeyNotes::KeepLines => {
                let by =
                    |key: KeySignature| i32::from(key.alteration(pitch.step).in_quarter_tones());
                let alteration = i32::from(pitch.alteration.in_quarter_tones()) + by(new) - by(old);
                let alteration = i8::try_from(alteration).map_err(|_| Refusal::OutOfRange)?;
                melodia_model::Pitch {
                    alteration: Alteration::quarter_tones(alteration),
                    ..pitch
                }
            }
        })
    };
    let (measure, _) = change.measure(piece, index);
    for staff in &staves {
        let Some(music) = measure.music.get_mut(staff) else {
            continue;
        };
        for layer in &mut music.layers {
            let second = layer.second.iter_mut().flat_map(|own| &mut own.entries);
            for entry in layer.first.iter_mut().chain(second) {
                for note in entry.notes.iter_mut().filter(|note| note.drum.is_none()) {
                    note.pitch = pitch(note)?;
                    modify::check(note.pitch)?;
                }
                modify::sort(entry);
            }
        }
    }
    for chord in &mut measure.chords {
        if staves.contains(&chord.staff) {
            for name in [&mut chord.root, &mut chord.bass].into_iter().flatten() {
                *name = move_name(*name, (old, new), interval, how);
            }
        }
    }
    Ok(())
}

/// Moves the name of a chord like a note.
fn move_name(
    name: ChordNote,
    (old, new): (KeySignature, KeySignature),
    interval: Interval,
    how: KeyNotes,
) -> ChordNote {
    let pitch = melodia_model::Pitch::new(name.step, name.alteration, 4);
    let pitch = match how {
        KeyNotes::Keep => pitch,
        KeyNotes::Transpose { .. } => pitch.transposed(interval),
        KeyNotes::Respell => match u8::try_from(pitch.midi_quarter_tones() / 2) {
            Ok(sound) => new.spell(sound),
            Err(_) => pitch,
        },
        KeyNotes::KeepLines => {
            let by = |key: KeySignature| key.alteration(name.step).in_quarter_tones();
            let alteration = name.alteration.in_quarter_tones() + by(new) - by(old);
            melodia_model::Pitch {
                alteration: Alteration::quarter_tones(alteration),
                ..pitch
            }
        }
    };
    ChordNote {
        step: pitch.step,
        alteration: pitch.alteration,
    }
}

pub(crate) fn set_time(
    change: &mut Change<'_>,
    measure: MeasureId,
    extent: Extent,
    time: &TimeSignature,
    rebar: bool,
) -> Result<Written, Refusal> {
    let length = time.length();
    if length <= Fraction::ZERO {
        return Err(Refusal::NotPossible);
    }
    let (piece, first) = find::measure(change.document(), measure)?;
    let has = |measure: &Measure| measure.time.is_some();
    let end = reach(&change.document().pieces[piece], first, extent, has)?;
    let write = |change: &mut Change<'_>| {
        let put = |measure: &mut Measure, time| measure.time = time;
        set(change, piece, (first, end), time, signature_at, has, put);
    };
    if !rebar {
        write(change);
        return Ok((None, None));
    }
    // A pickup stays one.
    let pickup = change.document().pieces[piece].measures[first].length;
    let is_pickup = first == 0 && pickup.is_some_and(|pickup| pickup < length);
    let from = first + usize::from(is_pickup);
    let content = &change.document().pieces[piece];
    // Music that is too long for its measure pushes the rest on.
    let old_times = Timeline::with_all_music(content);
    let fits = old_times.lengths[from..end]
        .iter()
        .all(|own| *own == length);
    if fits {
        write(change);
        // It does not need a length of its own any more.
        for index in from..end {
            if change.document().pieces[piece].measures[index]
                .length
                .is_some()
            {
                change.measure(piece, index).0.length = None;
            }
        }
        return Ok((None, None));
    }
    let content = &change.document().pieces[piece];
    let staves: Vec<_> = content.staves.iter().map(|staff| staff.id).collect();
    let span = Span {
        piece,
        staves,
        from: (from, Fraction::ZERO),
        to: (end - 1, old_times.lengths[end - 1]),
    };
    let mut clip = Clip::of(change.document(), &span, &old_times);
    clip.trim();
    let moments = Moments::find(content, &old_times, (from, end));
    let signs = Signs::take(change, piece, (from, end));
    empty(change, &span, true)?;
    write(change);
    for index in from..end {
        if change.document().pieces[piece].measures[index]
            .length
            .is_some()
        {
            change.measure(piece, index).0.length = None;
        }
    }

    // As many measures as the music needs, and never fewer than there were.
    let needed = clip.length() / length;
    let needed =
        needed.numerator().div_euclid(needed.denominator()) + i64::from(needed.denominator() != 1);
    let needed = usize::try_from(needed).map_err(|_| Refusal::TooLong)?;
    let missing = needed.saturating_sub(end - from);
    let mut new_end = end;
    if missing > 0 {
        let measures = &change.document().pieces[piece].measures;
        match measures.get(end).map(|next| next.id) {
            Some(next) => measures::insert(change, next, missing)?,
            None => {
                let last = measures[end - 1].id;
                measures::add(change, last, missing)?
            }
        };
        new_end += missing;
    }
    let times = Timeline::new(&change.document().pieces[piece]);
    let start = times.starts[from];
    if clip.length() > Fraction::ZERO {
        let staff = span.staves[0];
        clip.write(change, (piece, staff), start, true)?;
    }
    signs.put(change, piece, (&old_times, &times), (from, new_end));
    moments.put(change, piece, &times);
    Ok((None, None))
}

/// What measures have besides music. It stays with the music when barlines
/// move.
struct Signs(Vec<Sign>);

struct Sign {
    /// The index that the measure had.
    index: usize,
    barline: Barline,
    repeat_start: bool,
    repeat_end: Option<u8>,
    ending: Option<Ending>,
    navigation: Vec<Navigation>,
    key: Option<KeyChange>,
    clefs: BTreeMap<StaffId, Vec<ClefChange>>,
}

impl Signs {
    fn take(change: &mut Change<'_>, piece: usize, (from, end): (usize, usize)) -> Self {
        let mut signs = Vec::new();
        for index in from..end {
            let measure = &change.document().pieces[piece].measures[index];
            let has_clefs = measure.music.values().any(|music| !music.clefs.is_empty());
            let is_plain = measure.barline == Barline::Normal
                && !measure.repeat_start
                && measure.repeat_end.is_none()
                && measure.ending.is_none()
                && measure.navigation.is_empty()
                && measure.key.is_none()
                && !has_clefs;
            if is_plain {
                continue;
            }
            let (measure, _) = change.measure(piece, index);
            let staves = measure.music.iter_mut();
            let clefs = staves.map(|(staff, music)| (*staff, std::mem::take(&mut music.clefs)));
            signs.push(Sign {
                index,
                clefs: clefs.filter(|(_, clefs)| !clefs.is_empty()).collect(),
                barline: std::mem::take(&mut measure.barline),
                repeat_start: std::mem::take(&mut measure.repeat_start),
                repeat_end: measure.repeat_end.take(),
                ending: measure.ending.take(),
                navigation: std::mem::take(&mut measure.navigation),
                key: measure.key.take(),
            });
        }
        Self(signs)
    }

    fn put(
        self,
        change: &mut Change<'_>,
        piece: usize,
        (old, new): (&Timeline, &Timeline),
        (from, end): (usize, usize),
    ) {
        let last_old = old.starts.len() - (new.starts.len() - end) - 1;
        for sign in self.0 {
            let start = old.starts[sign.index];
            // The last barline stays the last one, whatever is before it.
            let last = if sign.index == last_old {
                end - 1
            } else {
                new.find_end(start + old.lengths[sign.index]).0
            };
            let (first, _) = new.find(start);
            let (first, last) = (first.clamp(from, end - 1), last.clamp(from, end - 1));
            for (staff, clefs) in sign.clefs {
                for clef in clefs {
                    let (index, at) = new.find(start + clef.at);
                    let clefs = &mut change.measure(piece, index).0.staff_mut(staff).clefs;
                    clefs.push(ClefChange { at, ..clef });
                }
            }
            if sign.key.is_some() {
                change.measure(piece, first).0.key = sign.key;
            }
            let (measure, _) = change.measure(piece, first);
            measure.repeat_start |= sign.repeat_start;
            let is_start = |sign: &Navigation| {
                matches!(sign.kind, NavigationKind::Segno | NavigationKind::Coda)
            };
            let (starts, ends): (Vec<_>, Vec<_>) = sign.navigation.into_iter().partition(is_start);
            measure.navigation.extend(starts);
            if let Some(mut ending) = sign.ending {
                let after = sign.index + usize::from(ending.measures);
                let after = match old.starts.get(after) {
                    // It goes on after what was barred again.
                    _ if after > last_old + 1 => after + end - 1 - last_old,
                    Some(end) if after <= last_old => new.find_end(*end).0 + 1,
                    _ => end,
                };
                let count = after.saturating_sub(first).max(1);
                ending.measures = u16::try_from(count).unwrap_or(u16::MAX);
                measure.ending = Some(ending);
            }
            let (measure, _) = change.measure(piece, last);
            if sign.barline != Barline::Normal {
                measure.barline = sign.barline;
            }
            measure.navigation.extend(ends);
            measure.repeat_end = sign.repeat_end.or(measure.repeat_end);
        }
    }
}

/// The ends of lines that reach out of the music that is barred again, and of
/// staff styles. They stay at the same moment.
struct Moments {
    /// The line, whether it is its start, and the time.
    lines: Vec<(MarkId, bool, Fraction)>,
    /// The staff, the number of the style, whether it is its start, and the
    /// time.
    styles: Vec<(StaffId, usize, bool, Fraction)>,
}

impl Moments {
    fn find(piece: &Piece, times: &Timeline, (from, end): (usize, usize)) -> Self {
        let time = |measure: MeasureId, at: Fraction| {
            let index = piece.measure_index(measure)?;
            (from..end)
                .contains(&index)
                .then(|| times.starts[index] + at)
        };
        let moment = |anchor: &Anchor| match anchor {
            Anchor::Position(position) => time(position.measure, position.at),
            Anchor::Entry(_) => None,
        };
        let mut lines = Vec::new();
        for line in &piece.lines {
            match (moment(&line.start), moment(&line.end)) {
                // The music took it along.
                (Some(_), Some(_)) => {}
                (Some(at), None) => lines.push((line.id, true, at)),
                (None, Some(at)) => lines.push((line.id, false, at)),
                (None, None) => {}
            }
        }
        let mut styles = Vec::new();
        for staff in &piece.staves {
            for (number, style) in staff.styles.iter().enumerate() {
                let ends = [(true, style.start), (false, style.end)];
                styles.extend(ends.into_iter().filter_map(|(is_start, (measure, at))| {
                    Some((staff.id, number, is_start, time(measure, at)?))
                }));
            }
        }
        Self { lines, styles }
    }

    fn put(self, change: &mut Change<'_>, piece: usize, times: &Timeline) {
        let measures = change.document().pieces[piece].measures.iter();
        let ids: Vec<_> = measures.map(|measure| measure.id).collect();
        let place = |at, is_start| {
            let (index, at) = if is_start {
                times.find(at)
            } else {
                times.find_end(at)
            };
            (ids[index], at)
        };
        if !self.lines.is_empty() {
            for line in change.lines(piece) {
                for (_, is_start, at) in self.lines.iter().filter(|(id, ..)| *id == line.id) {
                    let end = if *is_start {
                        &mut line.start
                    } else {
                        &mut line.end
                    };
                    if let Anchor::Position(position) = end {
                        (position.measure, position.at) = place(*at, *is_start);
                    }
                }
            }
        }
        if !self.styles.is_empty() {
            for staff in change.staves(piece) {
                for (_, number, is_start, at) in
                    self.styles.iter().filter(|(id, ..)| *id == staff.id)
                {
                    let style = &mut staff.styles[*number];
                    let end = if *is_start {
                        &mut style.start
                    } else {
                        &mut style.end
                    };
                    *end = place(*at, *is_start);
                }
            }
        }
    }
}

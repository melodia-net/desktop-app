//! Writes what is heard into a MIDI file.

use std::collections::{BTreeMap, BTreeSet};

use melodia_model::{Fraction, InstrumentId, Mix, Mode, Piece, TimeSignature};
use melodia_play::{Event, Rendition, Sound};

use crate::file::{File, Message, Track};

/// Ticks in a quarter note. Eighths, triplets and their halves are whole.
const RESOLUTION: u32 = 960;
/// The channel that General MIDI keeps for drums.
pub(crate) const DRUMS: u8 = 9;

/// Writes a piece as a MIDI file, with a track for each staff, from what
/// [`melodia_play::perform_with`] made of it. Repeats are written out. The
/// volume and side of each instrument come along, but nothing is muted.
#[must_use]
pub fn write_midi(piece: &Piece, rendition: &Rendition) -> Vec<u8> {
    let mut tracks = vec![conductor(piece, rendition)];
    let places = places(piece, rendition);
    let performance = &rendition.performance;
    let parts = performance.parts().iter().zip(&rendition.staves);
    for (part, (player, staff)) in parts.enumerate() {
        let (port, channel) = places[part];
        let mut track = Track::new();
        let instrument = piece.instrument_of(*staff);
        let name = instrument.map(|one| one.name.to_plain());
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            track.push((0, Message::Name(name)));
        }
        if port > 0 {
            track.push((0, Message::Port(port)));
        }
        let program = player.sound.program;
        track.push((0, Message::Program { channel, program }));
        let mix = instrument.map_or_else(Mix::default, |one| one.mix);
        for (number, value) in controllers(mix) {
            let message = Message::Controller {
                channel,
                number,
                value,
            };
            track.push((0, message));
        }
        for event in performance.events().iter().filter(|one| one.part == part) {
            let message = match event.event {
                Event::NoteOn { key, velocity } => Message::Key {
                    channel,
                    key,
                    velocity,
                },
                Event::NoteOff { key } => Message::Key {
                    channel,
                    key,
                    velocity: 0,
                },
                Event::Volume { level } => Message::Controller {
                    channel,
                    number: 11,
                    value: level,
                },
            };
            let time = ticks(rendition.timeline.played(event.time));
            track.push((time, message));
        }
        tracks.push(track);
    }
    File {
        resolution: RESOLUTION,
        is_timed: false,
        is_damaged: false,
        tracks,
    }
    .write()
}

/// Volume, side and reverb as MIDI controllers.
fn controllers(mix: Mix) -> [(u8, u8); 3] {
    let level = |value: u8| u8::try_from(u16::from(value.min(100)) * 127 / 100).unwrap_or(127);
    let side = (i16::from(mix.pan.clamp(-100, 100)) * 64 / 100 + 64).min(127);
    [
        (7, level(mix.volume)),
        (10, u8::try_from(side).unwrap_or(64)),
        // Reverb is much weaker on this scale than here.
        (91, level(mix.reverb)),
    ]
}

/// The port and channel of each part. The staves of an instrument share one, as
/// long as they have the same volume all the time and never hold the same key,
/// because a channel lets go of it for both.
fn places(piece: &Piece, rendition: &Rendition) -> Vec<(u8, u8)> {
    let players = rendition.performance.parts();
    let instrument = |part: usize| piece.instrument_of(rendition.staves[part]);
    let mut alone: BTreeSet<usize> = BTreeSet::new();
    let mut held: BTreeMap<(Option<InstrumentId>, Sound, u8), usize> = BTreeMap::new();
    for event in rendition.performance.events() {
        let part = event.part;
        let place = |key| (instrument(part).map(|one| one.id), players[part].sound, key);
        match event.event {
            Event::NoteOn { key, .. } => {
                let holder = *held.entry(place(key)).or_insert(part);
                if holder != part {
                    alone.insert(part);
                }
            }
            Event::NoteOff { key } => {
                if held.get(&place(key)) == Some(&part) {
                    held.remove(&place(key));
                }
            }
            Event::Volume { .. } => {
                alone.insert(part);
            }
        }
    }
    let mut shared: BTreeMap<(Option<InstrumentId>, Sound), (u8, u8)> = BTreeMap::new();
    // Drums have the same channel everywhere, so others need another port.
    let mut drums: Vec<Option<Mix>> = Vec::new();
    let mut free = (0..=u8::MAX).flat_map(|port| {
        let channels = (0..16).filter(|channel| *channel != DRUMS);
        channels.map(move |channel| (port, channel))
    });
    let is_swelling = |part: usize| {
        let mut events = rendition.performance.events().iter();
        events.any(|event| event.part == part && matches!(event.event, Event::Volume { .. }))
    };
    let place = |(index, part): (usize, &melodia_play::Part)| {
        if part.sound.bank == Sound::drums(0).bank {
            let mix = instrument(index).map_or_else(Mix::default, |one| one.mix);
            let mix = (!is_swelling(index)).then_some(mix);
            let found = drums.iter().position(|one| mix.is_some() && *one == mix);
            let port = found.unwrap_or_else(|| {
                drums.push(mix);
                drums.len() - 1
            });
            return (u8::try_from(port).unwrap_or(u8::MAX), DRUMS);
        }
        let mut next = || free.next().unwrap_or((u8::MAX, 0));
        if alone.contains(&index) {
            return next();
        }
        let instrument = instrument(index).map(|one| one.id);
        *shared.entry((instrument, part.sound)).or_insert_with(next)
    };
    players.iter().enumerate().map(place).collect()
}

/// The first track: the title, the tempo, the keys and the times.
fn conductor(piece: &Piece, rendition: &Rendition) -> Track {
    let mut track = Track::new();
    if !piece.info.title.is_empty() {
        track.push((0, Message::Name(piece.info.title.clone())));
    }
    for (start, pace) in rendition.timeline.tempo() {
        // Nanoseconds in a whole note, as microseconds in a quarter note.
        let tempo = u32::try_from(pace / 4000).unwrap_or(u32::MAX);
        track.push((ticks(start), Message::Tempo(tempo.min(0x00ff_ffff))));
    }
    let Some(staff) = piece.staves.first().map(|staff| staff.id) else {
        return track;
    };
    let (mut last_time, mut last_key) = (None, None);
    for (measure, start, length) in rendition.timeline.measures() {
        let start = ticks(start);
        let time = time(&piece.time_at(staff, measure), length);
        if time.is_some() && last_time != time {
            track.extend(time.map(|(count, unit)| (start, Message::Time(count, unit))));
            last_time = time;
        }
        let key = piece.key_at(staff, measure);
        let fifths = key.fifths.clamp(-7, 7);
        let key = (fifths, key.mode == Mode::Minor);
        if last_key.replace(key) != Some(key) {
            track.push((start, Message::Signature(key.0, key.1)));
        }
    }
    track.sort_by_key(|(time, _)| *time);
    track
}

/// The time signature of a measure as MIDI has it, with a power of 2 for the
/// lower number. A pickup gets one that is as short as itself, so that the
/// barlines after it are right.
fn time(time: &TimeSignature, length: Fraction) -> Option<(u8, u8)> {
    let unit = time.parts.iter().map(|part| part.unit).min()?;
    let mut unit = unit.length();
    if unit.numerator() != 1 {
        unit = Fraction::WHOLE;
    }
    while unit.denominator() < 4096 && (length / unit).denominator() != 1 {
        unit = unit / Fraction::from(2);
    }
    let count = length / unit;
    let count = u8::try_from(count.numerator()).ok()?;
    let power = unit.denominator().trailing_zeros();
    Some((count, u8::try_from(power).ok()?))
}

fn ticks(time: Fraction) -> u64 {
    let ticks = time * i64::from(RESOLUTION * 4) + Fraction::new(1, 2);
    u64::try_from(ticks.numerator().div_euclid(ticks.denominator())).unwrap_or(0)
}

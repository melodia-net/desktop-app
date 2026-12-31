//! Works out beams, which MusicXML writes on every note.

use melodia_model::{Beam, Fraction, TimeSignature, TimedEntry};

/// What each beam of a note does, from the first beam to the shortest value's.
pub(super) type Beams = Vec<&'static str>;

/// The beams of every entry of a voice.
pub(super) fn beams(entries: &[TimedEntry<'_>], time: &TimeSignature) -> Vec<Beams> {
    let ends = beat_ends(time);
    let beat = |at: Fraction| ends.partition_point(|&end| end <= at);
    // How many beams join each entry to the note before it, and to which note.
    let mut before: Vec<(u8, usize)> = vec![(0, 0); entries.len()];
    for is_grace in [false, true] {
        let mut last: Option<usize> = None;
        // Whether everything since the last note keeps the beam going.
        let mut goes_on = true;
        let mut previous_at = Fraction::ZERO;
        for (index, timed) in entries.iter().enumerate() {
            let entry = timed.entry;
            if entry.grace.is_some() != is_grace {
                // A grace note stands between two notes without ending a beam,
                // but a note ends the beam of the grace notes before it.
                if is_grace {
                    last = None;
                }
                continue;
            }
            let flags = entry.duration.value.flags();
            let joined = flags > 0
                && match entry.beam {
                    Beam::Break => false,
                    Beam::Join | Beam::Partial(_) => true,
                    Beam::Auto => {
                        !entry.is_rest() && (is_grace || beat(previous_at) == beat(timed.at))
                    }
                };
            previous_at = timed.at;
            goes_on &= joined;
            if entry.is_rest() {
                continue;
            }
            if let Some(last) = last.filter(|_| goes_on) {
                let most = match entry.beam {
                    Beam::Partial(most) => most.max(1),
                    _ => u8::MAX,
                };
                let shared = entries[last].entry.duration.value.flags().min(flags);
                before[index] = (shared.min(most), last);
            }
            last = Some(index);
            goes_on = true;
        }
    }
    let mut after = vec![0; entries.len()];
    for &(count, previous) in &before {
        if count > 0 {
            after[previous] = count;
        }
    }
    entries
        .iter()
        .enumerate()
        .map(|(index, timed)| {
            let (before, after) = (before[index].0, after[index]);
            if before == 0 && after == 0 {
                return Vec::new();
            }
            (1..=timed.entry.duration.value.flags())
                .map(|level| match (level <= before, level <= after) {
                    (true, true) => "continue",
                    (true, false) => "end",
                    (false, true) => "begin",
                    (false, false) if after > 0 && before == 0 => "forward hook",
                    (false, false) => "backward hook",
                })
                .collect()
        })
        .collect()
}

/// When each beat ends. Notes are beamed within a beat.
fn beat_ends(time: &TimeSignature) -> Vec<Fraction> {
    let mut at = Fraction::ZERO;
    let beats = time.beats().into_iter();
    beats
        .map(|beat| {
            at += beat;
            at
        })
        .collect()
}

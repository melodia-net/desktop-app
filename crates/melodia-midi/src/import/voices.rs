//! Divides the notes of a staff into two voices.

use super::source::Note;

/// Notes that start and end together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Chord {
    pub(super) start: i64,
    pub(super) end: i64,
    /// From the lowest.
    pub(super) keys: Vec<u8>,
}

impl Chord {
    fn overlaps(&self, other: &Self) -> bool {
        self.start < other.end && other.start < self.end
    }

    /// Twice the average key.
    fn height(&self) -> u32 {
        let sum: u32 = self.keys.iter().map(|key| u32::from(*key) * 2).sum();
        sum / u32::try_from(self.keys.len().max(1)).unwrap_or(1)
    }
}

/// The upper voice and the lower one. There is only an upper one while nothing
/// overlaps. In each of them, one chord ends before the next starts.
pub(super) fn voices(mut notes: Vec<Note>) -> [Vec<Chord>; 2] {
    notes.sort_by_key(|note| (note.start, note.end, note.key));
    let chords: Vec<Chord> = notes
        .chunk_by(|a, b| (a.start, a.end) == (b.start, b.end))
        .map(|notes| Chord {
            start: notes[0].start,
            end: notes[0].end,
            keys: notes.iter().map(|note| note.key).collect(),
        })
        .collect();
    let mut voices = [Vec::new(), Vec::new()];
    let mut from = 0;
    while from < chords.len() {
        // Everything that hangs together by overlaps.
        let mut to = from + 1;
        let mut end = chords[from].end;
        while let Some(chord) = chords.get(to).filter(|chord| chord.start < end) {
            end = end.max(chord.end);
            to += 1;
        }
        divide(&chords[from..to], &mut voices);
        from = to;
    }
    voices
}

fn divide(chords: &[Chord], voices: &mut [Vec<Chord>; 2]) {
    let longest = chords.iter().map(|chord| chord.end - chord.start).max();
    let longest = longest.unwrap_or(0);
    for chord in chords {
        let from = chords.partition_point(|other| other.start < chord.start - longest);
        let to = chords.partition_point(|other| other.start < chord.end);
        let (mut above, mut below) = (0, 0);
        let others = chords[from..to].iter().filter(|other| *other != chord);
        for other in others.filter(|other| other.overlaps(chord)) {
            if other.height() > chord.height() {
                above += 1;
            } else {
                below += 1;
            }
        }
        let wanted = usize::from(above > below);
        let is_free = |voice: usize| {
            let last: Option<&Chord> = voices[voice].last();
            last.is_none_or(|last| last.end <= chord.start)
        };
        let voice = if !is_free(wanted) && is_free(1 - wanted) {
            1 - wanted
        } else {
            wanted
        };
        put(&mut voices[voice], chord.clone());
    }
}

/// Adds a chord. The one before it ends in time for that.
fn put(voice: &mut Vec<Chord>, chord: Chord) {
    if let Some(last) = voice.last_mut()
        && last.end > chord.start
    {
        if last.start == chord.start {
            last.keys.extend(chord.keys);
            last.keys.sort_unstable();
            last.keys.dedup();
            // They are sorted by their end, so this one is not shorter.
            return;
        }
        last.end = chord.start;
    }
    voice.push(chord);
}

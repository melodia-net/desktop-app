//! Writes the voices of one measure as notes and rests.

use melodia_model::{
    Alteration, Duration, Entry, Fraction, Ids, KeySignature, Layer, Note, NoteHead, NoteValue,
    Passage, Pitch, Step, Tie, Tuplet, rests,
};

use super::bars::{Bar, Bars};
use super::voices::Chord;

/// A stretch of a measure with the same notes, or none.
struct Stretch<'a> {
    from: Fraction,
    to: Fraction,
    keys: &'a [u8],
    /// Whether the notes sound on in the next measure.
    goes_on: bool,
}

/// A triplet that takes a quarter note or a half note.
#[derive(Clone, Copy)]
struct Triplet {
    start: Fraction,
    end: Fraction,
    unit: NoteValue,
}

struct Writer<'a> {
    ids: &'a mut Ids,
    beats: Vec<Fraction>,
    key: KeySignature,
    is_drums: bool,
}

/// The music of a measure, with the lower voice where there is one.
pub(super) fn layer(
    ids: &mut Ids,
    bar: &Bar,
    bars: &Bars,
    voices: &[Vec<Chord>; 2],
    key: KeySignature,
    is_drums: bool,
) -> Layer {
    let length = bars.to_fraction(bar.length);
    let mut writer = Writer {
        ids,
        beats: bar.time.beats(),
        key,
        is_drums,
    };
    let [upper, lower] = voices.each_ref().map(|voice| within(voice, bar, bars));
    let (upper, lower) = if upper.is_empty() {
        (lower, upper)
    } else {
        (upper, lower)
    };
    if upper.is_empty() {
        return Layer::default();
    }
    let triplets = triplets(&upper, length, &writer.beats);
    let first = writer.write(&upper, (Fraction::ZERO, length), &triplets);
    let mut second = Vec::new();
    if let ([start, ..], [.., end]) = (lower.as_slice(), lower.as_slice()) {
        let triplets = self::triplets(&lower, length, &writer.beats);
        // A triplet has to be complete.
        let whole = |at: Fraction| triplets.iter().find(|one| one.start < at && at < one.end);
        let from = whole(start.from).map_or(start.from, |one| one.start);
        let to = whole(end.to).map_or(end.to, |one| one.end);
        second.push(Passage {
            at: from,
            entries: writer.write(&lower, (from, to), &triplets),
        });
    }
    Layer { first, second }
}

/// The chords of a voice in a measure.
fn within<'a>(voice: &'a [Chord], bar: &Bar, bars: &Bars) -> Vec<Stretch<'a>> {
    let end = bar.start + bar.length;
    let first = voice.partition_point(|chord| chord.end <= bar.start);
    let chords = voice[first..].iter();
    let chords = chords.take_while(|chord| chord.start < end);
    let stretch = |chord: &'a Chord| Stretch {
        from: bars.to_fraction((chord.start - bar.start).max(0)),
        to: bars.to_fraction(chord.end.min(end) - bar.start),
        keys: &chord.keys,
        goes_on: chord.end > end,
    };
    chords.map(stretch).collect()
}

/// Where the triplets of a voice are. Notes start or end in them at a third.
fn triplets(voice: &[Stretch<'_>], length: Fraction, beats: &[Fraction]) -> Vec<Triplet> {
    let edges = voice.iter().flat_map(|stretch| [stretch.from, stretch.to]);
    let edges: Vec<Fraction> = edges.collect();
    let is_even = beats.len().is_multiple_of(2) && beats.iter().all(|beat| beat.numerator() == 1);
    let mut triplets = Vec::new();
    let mut start = Fraction::ZERO;
    let half = Fraction::new(1, 2);
    while start < length {
        let inside = |end: Fraction| edges.iter().filter(move |at| start < **at && **at < end);
        let is_third = |at: &Fraction| at.denominator() % 3 == 0;
        // Three quarter notes in the time of two.
        let third = Fraction::new(1, 6);
        let places = [start + third, start + third + third];
        let is_wide = is_even
            && (start / half).denominator() == 1
            && start + half <= length
            && inside(start + half).count() > 0
            && inside(start + half).all(|at| places.contains(at));
        let is_narrow = inside(start + Fraction::QUARTER).any(is_third);
        let (size, unit) = if is_wide {
            (half, NoteValue::Quarter)
        } else {
            (Fraction::QUARTER, NoteValue::Eighth)
        };
        let end = start + size;
        if is_wide || is_narrow {
            triplets.push(Triplet { start, end, unit });
        }
        start = end;
    }
    triplets
}

impl Writer<'_> {
    /// Writes a stretch of time, with rests where there is nothing.
    fn write(
        &mut self,
        voice: &[Stretch<'_>],
        (from, to): (Fraction, Fraction),
        triplets: &[Triplet],
    ) -> Vec<Entry> {
        let mut entries = Vec::new();
        let mut at = from;
        for stretch in voice {
            let rest = |from, to| Stretch {
                from,
                to,
                keys: &[],
                goes_on: false,
            };
            self.add(&mut entries, &rest(at, stretch.from), triplets);
            self.add(&mut entries, stretch, triplets);
            at = stretch.to;
        }
        let rest = Stretch {
            from: at,
            to,
            keys: &[],
            goes_on: false,
        };
        self.add(&mut entries, &rest, triplets);
        entries
    }

    fn add(&mut self, entries: &mut Vec<Entry>, stretch: &Stretch<'_>, triplets: &[Triplet]) {
        let mut at = stretch.from;
        let first = entries.len();
        while at < stretch.to {
            let triplet = triplets.iter().find(|one| at < one.end);
            let inside = triplet.filter(|one| one.start <= at);
            let edge = triplet.map(|one| if one.start <= at { one.end } else { one.start });
            let end = edge.map_or(stretch.to, |edge| edge.min(stretch.to));
            let is_rest = stretch.keys.is_empty();
            for (index, duration) in self
                .durations(at, end, inside, is_rest)
                .into_iter()
                .enumerate()
            {
                let mut entry = Entry::rest(self.ids.next(), duration);
                entry.notes = stretch.keys.iter().map(|key| self.note(*key)).collect();
                if let Some(triplet) = inside
                    && index == 0
                    && triplet.start == at
                {
                    entry.tuplets.push(Tuplet::new(3, 2, triplet.unit));
                }
                entries.push(entry);
            }
            at = end;
        }
        let last = entries.len();
        for (index, entry) in entries.iter_mut().enumerate().skip(first) {
            if self.is_drums {
                // A drum does not sound on.
                if index > first {
                    entry.notes.clear();
                }
            } else if index + 1 < last || stretch.goes_on {
                for note in &mut entry.notes {
                    note.tie = Some(Tie::default());
                }
            }
        }
    }

    fn durations(
        &self,
        from: Fraction,
        to: Fraction,
        triplet: Option<&Triplet>,
        is_rest: bool,
    ) -> Vec<Duration> {
        let durations = if let Some(triplet) = triplet {
            let written = |at: Fraction| (at - triplet.start) * Fraction::new(3, 2);
            let (from, to) = (written(from), written(to));
            let one = Duration::from_length(to - from).filter(|one| one.dots <= 1);
            one.map(|one| vec![one])
                .or_else(|| rests::fill(from, to, rests::no_beats()))
        } else if is_rest {
            rests::fill(from, to, &self.beats)
        } else {
            rests::fill_note(from, to, &self.beats)
        };
        durations.unwrap_or_default()
    }

    fn note(&mut self, key: u8) -> Note {
        let id = self.ids.next();
        if !self.is_drums {
            return Note::new(id, self.key.spell(key));
        }
        let (step, octave, head) = drum_place(key);
        let mut note = Note::new(id, Pitch::new(step, Alteration::NATURAL, octave));
        note.head = head;
        note.drum = Some(key);
        note
    }
}

/// Where a drum is usually written, as if there were a treble clef.
fn drum_place(key: u8) -> (Step, i8, NoteHead) {
    use NoteHead::{Cross, Normal};
    match key {
        35 | 36 => (Step::F, 4, Normal),
        37 => (Step::C, 5, Cross),
        41 => (Step::G, 4, Normal),
        43 => (Step::A, 4, Normal),
        44 => (Step::D, 4, Cross),
        45 | 47 => (Step::D, 5, Normal),
        48 | 50 => (Step::E, 5, Normal),
        42 | 46 => (Step::G, 5, Cross),
        49 | 52 | 55 | 57 => (Step::A, 5, Cross),
        51 | 53 | 59 => (Step::F, 5, Cross),
        _ => (Step::C, 5, Normal),
    }
}

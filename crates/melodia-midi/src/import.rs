//! Turns a MIDI file into a score. The file only knows when each key goes down
//! and up, so bars, note values, voices and spelling have to be worked out.

mod bars;
mod notate;
mod quantise;
mod source;
mod voices;

use melodia_model::{
    Clef, Document, GroupSymbol, KeySignature, Mode, NoteValue, Piece, Sound, StaffGroup, StaffId,
    Text,
};

use self::bars::Bars;
use self::source::{Part, Source};
use crate::file::{File, Message, MidiError};

/// Middle C. The right hand usually plays from here.
const MIDDLE: u8 = 60;

/// How to write the notes of a MIDI file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiOptions {
    /// The shortest note. What was played less exactly moves to the nearest
    /// place for it.
    pub smallest: NoteValue,
    /// Whether there can be triplets.
    pub triplets: bool,
    /// Whether a keyboard part in one track is divided over two staves.
    pub two_hands: bool,
}

impl Default for MidiOptions {
    fn default() -> Self {
        Self {
            smallest: NoteValue::N16th,
            triplets: true,
            two_hands: true,
        }
    }
}

/// A score from a MIDI file.
#[derive(Clone, Debug, PartialEq)]
pub struct MidiImport {
    /// The score.
    pub document: Document,
    /// Whether some of the file could not be read, so that music may be missing.
    pub is_damaged: bool,
}

/// Reads a MIDI file as a score.
///
/// # Errors
/// Says why it cannot be read.
pub fn read_midi(contents: &[u8], options: MidiOptions) -> Result<MidiImport, MidiError> {
    let file = File::read(contents)?;
    let source = Source::new(&file);
    let end = source.parts.iter().flat_map(|part| &part.notes);
    let end = end.map(|note| note.end).max().ok_or(MidiError::Empty)?;
    let bars = Bars::new(&source, end).ok_or(MidiError::Damaged)?;

    let mut document = Document::empty();
    let mut piece = Piece::new(document.ids.next());
    piece.info.title.clone_from(&source.title);
    piece.add_measures(&mut document.ids, bars.all.len());
    bars.write(&mut document.ids, &mut piece, &source);
    let mut keys = keys(&source);
    for (bar, measure) in bars.all.iter().zip(&mut piece.measures) {
        while let Some((time, key)) = keys.first()
            && *time < bar.start + bar.length / 2
        {
            measure.key = Some(melodia_model::KeyChange {
                key: *key,
                hidden: false,
            });
            keys.remove(0);
        }
    }

    for hands in hands(source.parts, options) {
        add_instrument(&mut document, &mut piece, &bars, hands, options);
    }
    if let Some(last) = piece.measures.last_mut() {
        last.barline = melodia_model::Barline::Final;
    }
    document.pieces.push(piece);
    document.add_usual_texts();
    Ok(MidiImport {
        document,
        is_damaged: file.is_damaged,
    })
}

/// The parts that each instrument plays, one for each staff from the top.
fn hands(parts: Vec<Part>, options: MidiOptions) -> Vec<Vec<Part>> {
    let mut instruments: Vec<Vec<Part>> = Vec::new();
    for part in parts {
        if let Some(last) = instruments.last_mut()
            && last.len() < 2
            && last[0].is_other_hand(&part)
        {
            last.push(part);
            // The right hand is above, whichever comes first.
            last.sort_by_key(|part| std::cmp::Reverse(part.middle()));
        } else {
            instruments.push(vec![part]);
        }
    }
    for hands in &mut instruments {
        if options.two_hands && hands.len() == 1 && hands[0].is_keyboard() {
            let left = hands[0].split_left();
            if hands[0].notes.is_empty() {
                hands[0] = left;
            } else if !left.notes.is_empty() {
                hands.push(left);
            }
        }
    }
    instruments
}

fn add_instrument(
    document: &mut Document,
    piece: &mut Piece,
    bars: &Bars,
    hands: Vec<Part>,
    options: MidiOptions,
) {
    let ids = &mut document.ids;
    let is_pair = hands.len() > 1;
    let clef = |(index, hand): (usize, &Part)| match hand.middle() {
        _ if hand.is_drums => Clef::PERCUSSION,
        _ if is_pair && index == 0 => Clef::TREBLE,
        _ if is_pair => Clef::BASS,
        ..=56 => Clef::BASS,
        _ => Clef::TREBLE,
    };
    let clefs: Vec<Clef> = hands.iter().enumerate().map(clef).collect();
    let name = hands[0].name.as_str();
    piece.add_instrument(ids, name, &clefs);
    let mut staves = Vec::new();
    if let Some(instrument) = piece.instruments.last_mut() {
        instrument.sound = if hands[0].is_drums {
            Sound::Percussion
        } else {
            Sound::Program(hands[0].program)
        };
        instrument.mix = hands[0].mix;
        staves.clone_from(&instrument.staves);
    }
    if let [first, .., last] = staves[..] {
        piece.groups.push(StaffGroup {
            id: ids.next(),
            first,
            last,
            symbol: GroupSymbol::Brace,
            joined_barlines: true,
            name: Text::default(),
            short_name: Text::default(),
            measures: None,
        });
    }
    for (staff, hand) in staves.into_iter().zip(hands) {
        add_notes(document, piece, bars, staff, &hand, options);
    }
}

fn add_notes(
    document: &mut Document,
    piece: &mut Piece,
    bars: &Bars,
    staff: StaffId,
    hand: &Part,
    options: MidiOptions,
) {
    let notes = quantise::quantise(&hand.notes, bars, options, hand.is_drums);
    let voices = voices::voices(notes);
    for (index, bar) in bars.all.iter().enumerate() {
        let key = piece.key_at(staff, index);
        let layer = notate::layer(&mut document.ids, bar, bars, &voices, key, hand.is_drums);
        if !layer.is_empty() {
            piece.measures[index].staff_mut(staff).layers[0] = layer;
        }
    }
}

/// The keys of the piece with their moments.
fn keys(source: &Source) -> Vec<(i64, KeySignature)> {
    let mut keys = Vec::new();
    for (time, message) in &source.signs {
        if let Message::Signature(fifths, is_minor) = message
            && (-7..=7).contains(fifths)
        {
            let mode = if *is_minor { Mode::Minor } else { Mode::Major };
            let key = KeySignature {
                fifths: *fifths,
                mode,
            };
            keys.push((*time, key));
        }
    }
    // Many programs write C major when nobody told them the key.
    let is_known = keys.iter().any(|(_, key)| *key != KeySignature::default());
    if !is_known {
        let fifths = likely_key(source);
        let mode = Mode::Major;
        return vec![(0, KeySignature { fifths, mode })];
    }
    keys
}

/// The key with the fewest accidentals, as a number of sharps.
fn likely_key(source: &Source) -> i8 {
    let mut heard = [0_usize; 12];
    for part in source.parts.iter().filter(|part| !part.is_drums) {
        for note in &part.notes {
            heard[usize::from(note.key % 12)] += 1;
        }
    }
    let fitting = |fifths: i8| -> usize {
        let is_in = |key: i32| (key * 7 - i32::from(fifths) + 1).rem_euclid(12) < 7;
        let heard = (0..).zip(heard).filter(|(key, _)| is_in(*key));
        heard.map(|(_, count)| count).sum()
    };
    let all: usize = heard.iter().sum();
    let mut best = 0;
    for fifths in [1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6] {
        // A few foreign notes do not make another key.
        if fitting(fifths) > fitting(best) + all / 50 {
            best = fifths;
        }
    }
    best
}

#[cfg(test)]
mod tests;

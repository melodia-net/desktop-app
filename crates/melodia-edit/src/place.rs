use melodia_model::{Document, Fraction, Interval, MeasureId, Piece, Pitch, Sound, StaffId, timed};

use crate::{Refusal, find, modify};

/// A moment in one voice of the music.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    /// The staff.
    pub staff: StaffId,
    /// The measure.
    pub measure: MeasureId,
    /// Time since the start of the measure.
    pub at: Fraction,
    /// The layer, from 0 to 3.
    pub layer: usize,
    /// Whether it is the second voice of the layer.
    pub second: bool,
}

impl Place {
    /// A moment in the first voice of the first layer.
    #[must_use]
    pub const fn new(staff: StaffId, measure: MeasureId, at: Fraction) -> Self {
        Self {
            staff,
            measure,
            at,
            layer: 0,
            second: false,
        }
    }
}

/// The pitch that a click on a line or space means, or a letter that is typed.
///
/// `line` is what is read there, counted in steps from C0: middle C is 28, also
/// on a transposing instrument. The key decides the accidental, or an earlier
/// one on the same line in the measure. Nothing if the place is gone, or if
/// there is no such note.
#[must_use]
pub fn pitch_at(document: &Document, place: Place, line: i32) -> Option<Pitch> {
    let (piece, index) = find::measure(document, place.measure).ok()?;
    let piece = &document.pieces[piece];
    let interval = find::written(document, piece, index, place);
    pitch_in(piece, index, place, line, interval)
}

/// The same, where notes are written so far from where they sound.
pub(crate) fn pitch_in(
    piece: &Piece,
    index: usize,
    place: Place,
    line: i32,
    interval: Interval,
) -> Option<Pitch> {
    // An octave line changes the notes, but not the key.
    let key = piece.key_at(place.staff, index).transposed(interval);
    let mut pitch = modify::in_key(line, key)?;
    if let Some(earlier) = earlier_on_line(piece, index, place, line - interval.steps) {
        pitch.alteration = earlier.transposed(interval).alteration;
    }
    let pitch = pitch.transposed(interval.inverted());
    modify::check(pitch).ok()?;
    Some(pitch)
}

/// The pitch of a key that was played on a MIDI keyboard, written at a place.
/// The key signature decides between sharps and flats.
///
/// # Errors
/// Says why it cannot be written there.
pub fn spell_at(document: &Document, place: Place, key: u8) -> Result<Pitch, Refusal> {
    let (piece, index) = find::measure(document, place.measure)?;
    let piece = &document.pieces[piece];
    let instrument = piece.instrument_of(place.staff);
    if instrument.is_some_and(|instrument| instrument.sound == Sound::Percussion) {
        // Its keys are drums, which have no pitch to write.
        return Err(Refusal::NotPossible);
    }
    // It is spelled as it is read, which can be in another key.
    let interval = find::written(document, piece, index, place);
    let signature = piece.key_at(place.staff, index).transposed(interval);
    let read = u8::try_from(i32::from(key) + interval.semitones);
    let read = read.map_err(|_| Refusal::OutOfRange)?;
    Ok(signature.spell(read).transposed(interval.inverted()))
}

/// The last note before a moment on a line or space of the same measure.
fn earlier_on_line(piece: &Piece, index: usize, place: Place, sounding: i32) -> Option<Pitch> {
    let music = piece.measures[index].music.get(&place.staff)?;
    let passages = music.layers.iter().flat_map(|layer| layer.passages());
    let entries = passages.flat_map(|(start, entries)| timed(start, entries));
    entries
        .filter(|timed| timed.at < place.at)
        .flat_map(|timed| {
            timed
                .entry
                .notes
                .iter()
                .map(move |note| (timed.at, note.pitch))
        })
        .filter(|(_, pitch)| pitch.diatonic() == sounding)
        .max_by_key(|(at, _)| *at)
        .map(|(_, pitch)| pitch)
}

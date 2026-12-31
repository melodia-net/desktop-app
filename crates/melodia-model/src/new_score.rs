use crate::{
    Barline, Clef, Document, Duration, Expression, ExpressionKind, Fraction, GroupSymbol, Insert,
    Interval, KeyChange, KeySignature, Length, Metronome, Offset, PageFormat, PageSide, PageText,
    PageTextKind, Piece, PieceInfo, Placement, Scope, Sound, StaffGroup, Tempo, Text,
    TimeSignature,
};

/// What to know about a score before its first note. [`NewScore::document`]
/// makes the empty score.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewScore {
    /// Title, composer and the like.
    pub info: PieceInfo,
    /// The instruments, in score order.
    pub instruments: Vec<NewInstrument>,
    /// The key, as it sounds.
    pub key: KeySignature,
    /// The time signature.
    pub time: TimeSignature,
    /// The length of a pickup before the first full measure.
    pub pickup: Option<Fraction>,
    /// The tempo at the start. It says nothing when both parts are empty.
    pub tempo: NewTempo,
    /// The number of full measures.
    pub measures: usize,
    /// The paper, and the size of the music.
    pub page: PageFormat,
}

/// The tempo at the start of a new score.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewTempo {
    /// Words, such as "Allegro".
    pub words: String,
    /// Beats per minute. The time signature says how long a beat is.
    pub beats_per_minute: Option<u32>,
}

/// An instrument of a new score.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewInstrument {
    /// The name before the first system.
    pub name: String,
    /// The name before later systems.
    pub short_name: String,
    /// The clef of each staff.
    pub clefs: Vec<Clef>,
    /// The number of lines of each staff. Usually 5.
    pub lines: u8,
    /// From the sounding to the written pitch.
    pub transposition: Interval,
    /// What it sounds like.
    pub sound: Sound,
    /// Neighbours of one family get a bracket.
    pub family: Family,
}

/// A family of instruments, in the order of an orchestral score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[expect(missing_docs, reason = "the names say it all")]
pub enum Family {
    Woodwind,
    Brass,
    Percussion,
    /// Keyboards, harps and guitars. They stand alone, without a bracket.
    Keyboard,
    Voice,
    Strings,
}

impl NewScore {
    /// Makes the empty score.
    #[must_use]
    pub fn document(&self) -> Document {
        let mut document = Document::empty();
        document.add_usual_texts();
        let ids = &mut document.ids;
        if let Some(score) = document.layouts.first_mut() {
            score.page = self.page;
            if !self.info.arranger.is_empty() {
                score.texts.push(PageText {
                    id: ids.next(),
                    text: Text::insert(Insert::Arranger),
                    kind: PageTextKind::Composer,
                    first_page: 1,
                    last_page: Some(1),
                    only_on: None,
                    side: PageSide::Right,
                    lines: None,
                    line_spacing: None,
                    bottom: false,
                    from_edge: false,
                    offset: Offset {
                        x: Length::ZERO,
                        // Below the composer.
                        y: Length::from_mm(22),
                    },
                });
            }
        }
        let mut piece = Piece::new(ids.next());
        piece.info = self.info.clone();
        for new in &self.instruments {
            let id = piece.add_instrument(ids, Text::plain(&new.name), &new.clefs);
            let mut instruments = piece.instruments.iter_mut();
            let Some(instrument) = instruments.find(|instrument| instrument.id == id) else {
                continue;
            };
            instrument.short_name = Text::plain(&new.short_name);
            instrument.transposition = new.transposition;
            instrument.sound = new.sound;
            for staff in &mut piece.staves {
                if instrument.staves.contains(&staff.id) {
                    staff.attributes.lines = new.lines;
                }
            }
        }
        // Outer groups come first.
        for (first, last, symbol, joined_barlines) in self.brackets().chain(self.braces()) {
            let first = piece.instruments[first].staves.first().copied();
            let last = piece.instruments[last].staves.last().copied();
            if let (Some(first), Some(last)) = (first, last) {
                piece.groups.push(StaffGroup {
                    id: ids.next(),
                    first,
                    last,
                    symbol,
                    joined_barlines,
                    name: Text::default(),
                    short_name: Text::default(),
                    measures: None,
                });
            }
        }

        piece.add_measures(ids, self.measures + usize::from(self.pickup.is_some()));
        if let Some(last) = piece.measures.last_mut() {
            last.barline = Barline::Final;
        }
        if let Some(first) = piece.measures.first_mut() {
            first.time = Some(self.time.clone());
            first.key = Some(KeyChange {
                key: self.key,
                hidden: false,
            });
            first.length = self.pickup;
            first.unnumbered = self.pickup.is_some();
            if let Some(tempo) = self.tempo.mark(&self.time) {
                first.expressions.push(Expression {
                    id: ids.next(),
                    scope: Scope::Piece,
                    at: Fraction::ZERO,
                    kind: ExpressionKind::Tempo(tempo),
                    placement: Placement::default(),
                    hidden: false,
                });
            }
        }
        document.pieces.push(piece);
        document
    }

    /// Neighbours of one family: the first, the last, and how they are joined.
    /// Barlines do not run through the words between voices.
    fn brackets(&self) -> impl Iterator<Item = (usize, usize, GroupSymbol, bool)> {
        let mut start = 0;
        let families = self
            .instruments
            .chunk_by(|one, other| one.family == other.family);
        families.filter_map(move |neighbours| {
            let first = start;
            start += neighbours.len();
            let family = neighbours.first()?.family;
            let is_group = neighbours.len() > 1 && family != Family::Keyboard;
            let joined = family != Family::Voice;
            is_group.then_some((first, start - 1, GroupSymbol::Bracket, joined))
        })
    }

    /// Instruments with several staves.
    fn braces(&self) -> impl Iterator<Item = (usize, usize, GroupSymbol, bool)> {
        let all = self.instruments.iter().enumerate();
        let several = all.filter(|(_, instrument)| instrument.clefs.len() > 1);
        several.map(|(index, _)| (index, index, GroupSymbol::Brace, true))
    }
}

impl NewTempo {
    fn mark(&self, time: &TimeSignature) -> Option<Tempo> {
        let words = self.words.trim();
        let beat = time.beats().first().copied();
        let unit = beat.and_then(Duration::from_length);
        let metronome = self
            .beats_per_minute
            .zip(unit)
            .map(|(beats, unit)| Metronome {
                unit,
                millibeats_per_minute: beats.saturating_mul(1000),
            });
        if words.is_empty() && metronome.is_none() {
            return None;
        }
        Some(Tempo {
            words: (!words.is_empty()).then(|| Text::plain(words)),
            metronome,
            show_metronome: metronome.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NoteValue, StaffId};

    fn instrument(name: &str, clefs: &[Clef], family: Family) -> NewInstrument {
        NewInstrument {
            name: name.to_owned(),
            short_name: name[..2].to_owned(),
            clefs: clefs.to_vec(),
            lines: 5,
            transposition: Interval::UNISON,
            sound: Sound::Program(0),
            family,
        }
    }

    fn score(instruments: Vec<NewInstrument>) -> NewScore {
        NewScore {
            info: PieceInfo::default(),
            instruments,
            key: KeySignature::default(),
            time: TimeSignature::new(6, NoteValue::Eighth),
            pickup: None,
            tempo: NewTempo::default(),
            measures: 8,
            page: PageFormat::default(),
        }
    }

    #[test]
    fn families_get_brackets_and_pianos_braces() {
        let document = score(vec![
            instrument("Flute", &[Clef::TREBLE], Family::Woodwind),
            instrument("Oboe", &[Clef::TREBLE], Family::Woodwind),
            instrument("Horn", &[Clef::TREBLE], Family::Brass),
            instrument("Piano", &[Clef::TREBLE, Clef::BASS], Family::Keyboard),
            instrument("Soprano", &[Clef::TREBLE], Family::Voice),
            instrument("Bass", &[Clef::BASS], Family::Voice),
        ])
        .document();
        let piece = &document.pieces[0];
        let place = |id: StaffId| piece.staves.iter().position(|staff| staff.id == id);
        let groups: Vec<_> = piece
            .groups
            .iter()
            .map(|group| {
                let (first, last) = (place(group.first), place(group.last));
                let place = (first.unwrap(), last.unwrap());
                (place, group.symbol, group.joined_barlines)
            })
            .collect();
        let expected = [
            ((0, 1), GroupSymbol::Bracket, true),
            ((5, 6), GroupSymbol::Bracket, false),
            ((3, 4), GroupSymbol::Brace, true),
        ];
        assert_eq!(groups, expected);
        assert_eq!(piece.measures.len(), 8);
        assert_eq!(piece.measures[7].barline, Barline::Final);
    }

    #[test]
    fn a_pickup_comes_before_the_full_measures() {
        let mut new = score(vec![instrument("Flute", &[Clef::TREBLE], Family::Woodwind)]);
        new.pickup = Some(Fraction::new(1, 8));
        new.tempo = NewTempo {
            words: " Allegro ".to_owned(),
            beats_per_minute: Some(96),
        };
        let document = new.document();
        let piece = &document.pieces[0];
        assert_eq!(piece.measures.len(), 9);
        assert_eq!(piece.measure_length(0), Fraction::new(1, 8));
        assert_eq!(piece.measure_length(1), Fraction::new(3, 4));
        assert_eq!(piece.measure_numbers()[..2], [None, Some(1)]);
        let ExpressionKind::Tempo(tempo) = &piece.measures[0].expressions[0].kind else {
            panic!("a tempo");
        };
        assert_eq!(tempo.words, Some(Text::plain("Allegro")));
        // 6/8 counts dotted quarters.
        let unit = tempo.metronome.expect("a metronome mark").unit;
        assert_eq!((unit.value, unit.dots), (NoteValue::Quarter, 1));
    }
}

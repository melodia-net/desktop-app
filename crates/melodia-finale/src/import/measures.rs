use melodia_model::{
    Barline, Ending, Fraction, KeyChange, KeySignature, Measure, MeasureText, Mode, Navigation,
    NavigationKind, NoteValue, NumberRegion, NumberedStaves, Offset, Piece, Placement, Scope,
    ShowNumbers, Text, TimePart, TimeSignature, TimeSymbol, Until,
};

use super::{EDU_PER_WHOLE, Importer, MeasurePlace, small, units};
use crate::Loss;
use crate::exchange::{self, Key, Signature};

/// What a time signature in Finale comes to.
pub(super) struct ImportedTime {
    pub(super) time: TimeSignature,
    /// How long a measure of it really is.
    pub(super) length: Fraction,
}

impl Importer<'_> {
    pub(super) fn measures(&mut self, piece: &mut Piece) {
        let mut previous: Option<(KeySignature, TimeSignature)> = None;
        for source in &self.score.measures {
            let mut measure = Measure::new(self.ids.next());
            let skipped = source.pickup_spacer.unwrap_or_default().0;
            self.places.insert(source.id, piece.measures.len());
            self.measures.push(MeasurePlace {
                id: measure.id,
                skipped,
            });

            let key = self.key(&source.key);
            let real = self.time(&source.time);
            let printed = match &source.shown_time {
                Some(shown) => self.time(shown),
                None => ImportedTime {
                    time: real.time.clone(),
                    length: real.length,
                },
            };
            let length = real.length - skipped;
            if length != printed.time.length() && length > Fraction::ZERO {
                measure.length = Some(length);
            }

            let known = previous.as_ref();
            if known.is_none_or(|(known, _)| *known != key) || source.show_key == Some(true) {
                measure.key = Some(KeyChange {
                    key,
                    hidden: source.show_key == Some(false) || source.key.none,
                });
            }
            if known.is_none_or(|(_, known)| *known != printed.time)
                || source.show_time == Some(true)
            {
                let mut time = printed.time.clone();
                if source.show_time == Some(false) {
                    time.symbol = TimeSymbol::Hidden;
                }
                measure.time = Some(time);
            }
            previous = Some((key, printed.time));

            measure.barline = self.barline(&source.barline);
            if source.left_barline.is_some() {
                self.lose(Loss::Barline);
            }
            measure.unnumbered = source.uncounted;
            measure.repeat_start = source.repeat_start;
            if source.repeat_end {
                measure.repeat_end = Some(small::<u8>(source.repeat_times).max(2));
            }
            measure.ending = source.ending.as_ref().map(|ending| self.ending(ending));
            for jump in &source.jumps {
                self.jump(jump, &mut measure);
            }
            piece.measures.push(measure);
        }
        self.numbering(piece);
    }

    pub(super) fn key(&mut self, key: &Key) -> KeySignature {
        let Some(fifths) = key.fifths else {
            self.lose(Loss::Key);
            return KeySignature::default();
        };
        if key.mode > 1 {
            self.lose(Loss::Key);
        }
        KeySignature {
            fifths: small(fifths),
            mode: if key.mode == 1 {
                Mode::Minor
            } else {
                Mode::Major
            },
        }
    }

    pub(super) fn time(&mut self, signature: &Signature) -> ImportedTime {
        let parts: Option<Vec<TimePart>> = signature.parts.iter().map(time_part).collect();
        let length = signature.parts.iter().filter_map(part_length).sum();
        let symbol = match signature.symbol.as_str() {
            "common" => TimeSymbol::Common,
            "cut" => TimeSymbol::Cut,
            _ => TimeSymbol::Numbers,
        };
        let time = match parts {
            Some(parts) if !parts.is_empty() => TimeSignature { parts, symbol },
            _ => {
                self.lose(Loss::TimeSignature);
                TimeSignature::default()
            }
        };
        ImportedTime { time, length }
    }

    fn barline(&mut self, name: &str) -> Barline {
        match name {
            "none" => Barline::Hidden,
            "double" => Barline::Double,
            "final" => Barline::Final,
            "thick" => Barline::Heavy,
            "dashed" => Barline::Dashed,
            "tick" => Barline::Tick,
            "custom" => {
                self.lose(Loss::Barline);
                Barline::Normal
            }
            _ => Barline::Normal,
        }
    }

    fn ending(&mut self, ending: &exchange::Ending) -> Ending {
        if ending.hidden {
            self.lose(Loss::HiddenEnding);
        }
        let passes: Vec<u8> = ending.passes.iter().map(|&pass| small(pass)).collect();
        let usual: Vec<String> = passes.iter().map(u8::to_string).collect();
        let is_usual = ending.text.trim_end_matches('.') == usual.join(", ");
        Ending {
            id: self.ids.next(),
            passes,
            text: (!is_usual && !ending.text.is_empty()).then(|| Text::plain(ending.text.as_str())),
            measures: small::<u16>(ending.measures).max(1),
            closed: !ending.open,
        }
    }

    /// Finale's repeat texts are free text with an action. Melodia knows what
    /// each sign means, so it goes by the usual words.
    fn jump(&mut self, jump: &exchange::Jump, measure: &mut Measure) {
        if jump.hidden && jump.action == "none" {
            return;
        }
        let text = self.jump_text(jump);
        let glyphs: String = jump
            .glyphs
            .iter()
            .flatten()
            .map(|(name, _)| format!("{name} "))
            .collect();
        if let Some(kind) = navigation(&jump.text, &glyphs) {
            measure.navigation.push(Navigation {
                id: self.ids.next(),
                kind,
                text: (!text.runs.is_empty()).then_some(text),
            });
            return;
        }
        if jump.action != "none" {
            self.lose(Loss::Jump);
        }
        if !jump.hidden && !text.runs.is_empty() {
            measure.texts.push(MeasureText {
                id: self.ids.next(),
                scope: Scope::Piece,
                at: Fraction::ZERO,
                text,
                placement: Placement::Above,
                strokes: Vec::new(),
            });
        }
    }

    fn numbering(&mut self, piece: &mut Piece) {
        let mut regions: Vec<_> = self
            .score
            .number_regions
            .iter()
            .filter_map(|region| Some((*self.places.get(&region.from_measure)?, region)))
            .collect();
        regions.sort_by_key(|&(start, _)| start);

        // Measures outside all regions have no numbers.
        let without = |start: usize, first_number| NumberRegion {
            start: self.measures[start].id,
            first_number,
            prefix: String::new(),
            show: ShowNumbers::Never,
            staves: NumberedStaves::default(),
            place: None,
        };
        let mut covered = 0;
        for (start, region) in regions {
            if covered < start {
                piece.numbering.push(without(covered, 1));
            }
            if region.letters || !region.suffix.is_empty() {
                self.report.lose(Loss::MeasureNumbers);
            }
            piece.numbering.push(NumberRegion {
                start: self.measures[start].id,
                first_number: small(region.first_number),
                prefix: region.prefix.clone(),
                show: match region.every {
                    _ if region.hidden => ShowNumbers::Never,
                    Some(every) => ShowNumbers::Every(small::<u16>(every).max(1)),
                    None if region.at_system_start => ShowNumbers::Systems,
                    None => ShowNumbers::Never,
                },
                staves: match (region.on_top, region.on_bottom) {
                    (true, true) => NumberedStaves::TopAndBottom,
                    (true, false) => NumberedStaves::Top,
                    (false, true) => NumberedStaves::Bottom,
                    (false, false) => NumberedStaves::None,
                },
                place: region.offset.map(|[x, y]| Offset {
                    x: units(x * 64),
                    y: units(y * -64),
                }),
            });
            covered = match self.places.get(&region.to_measure) {
                Some(&end) => end,
                None => self.measures.len(),
            };
        }
        if covered < self.measures.len() {
            piece.numbering.push(without(covered, 1));
        }
    }
}

/// Finale can write a dotted value below: 2 dotted quarters for 6/8. That
/// becomes 6 of the largest undotted value that fits.
fn time_part(part: &exchange::SignaturePart) -> Option<TimePart> {
    let unit: i64 = part.units.iter().copied().sum();
    // Half beats, as in 2½/4, need a smaller unit as well.
    let halves = part.beats.iter().map(|&[_, bottom]| bottom).max()?;
    let value = 1_i64.checked_shl(unit.trailing_zeros())?;
    if unit <= 0 || value > unit || halves <= 0 || value % halves != 0 {
        return None;
    }
    let value = value / halves;
    let counts = part.beats.iter().map(|&[top, bottom]| {
        let count = Fraction::checked_new(top.checked_mul(unit)?, bottom.checked_mul(value)?)?;
        let whole = count.denominator() == 1 && count.numerator() > 0;
        whole.then(|| u16::try_from(count.numerator()).ok())?
    });
    let shape = Fraction::new(value, EDU_PER_WHOLE);
    Some(TimePart {
        counts: counts.collect::<Option<_>>()?,
        unit: NoteValue::ALL
            .into_iter()
            .find(|unit| unit.length() == shape)?,
    })
}

fn part_length(part: &exchange::SignaturePart) -> Option<Fraction> {
    const LIMIT: i64 = 1 << 24;
    let unit: i64 = part.units.iter().copied().sum();
    // Finale only divides beats in halves.
    if !part
        .beats
        .iter()
        .all(|[_, bottom]| bottom.count_ones() == 1)
    {
        return None;
    }
    let beats = part
        .beats
        .iter()
        .map(|&[top, bottom]| Fraction::checked_new(top.clamp(0, LIMIT), bottom.clamp(1, 1024)));
    let beats: Fraction = beats.sum::<Option<_>>()?;
    Some(beats * Fraction::new(unit.clamp(0, LIMIT), EDU_PER_WHOLE))
}

fn navigation(text: &str, glyphs: &str) -> Option<NavigationKind> {
    // "D. S. al Coda" and "ds al coda" are the same.
    let words: String = text
        .to_lowercase()
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .collect();
    let until = if words.contains("coda") {
        Until::Coda
    } else if words.contains("fine") {
        Until::Fine
    } else {
        Until::End
    };
    let starts = |options: &[&str]| options.iter().any(|option| words.starts_with(option));
    if words == "dc" || starts(&["dcal", "dacapo"]) {
        Some(NavigationKind::DaCapo(until))
    } else if words == "ds" || starts(&["dsal", "dalsegno", "delsegno"]) {
        Some(NavigationKind::DalSegno(until))
    } else if starts(&["tocoda", "alcoda"]) {
        Some(NavigationKind::ToCoda)
    } else if words == "fine" {
        Some(NavigationKind::Fine)
    } else if words == "coda" || glyphs.contains("coda") {
        Some(NavigationKind::Coda)
    } else if words == "segno" || glyphs.contains("segno") {
        Some(NavigationKind::Segno)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(beats: &[[i64; 2]], units: &[i64]) -> Option<(Vec<u16>, NoteValue)> {
        let part = time_part(&exchange::SignaturePart {
            beats: beats.to_vec(),
            units: units.to_vec(),
        })?;
        Some((part.counts, part.unit))
    }

    #[test]
    fn time_signatures_keep_their_length() {
        let (quarter, eighth) = (NoteValue::Quarter, NoteValue::Eighth);
        assert_eq!(part(&[[4, 1]], &[1024]), Some((vec![4], quarter)));
        // Two dotted quarters are 6/8.
        assert_eq!(part(&[[2, 1]], &[1536]), Some((vec![6], eighth)));
        assert_eq!(part(&[[3, 1], [2, 1]], &[512]), Some((vec![3, 2], eighth)));
        assert_eq!(part(&[[5, 2]], &[1024]), Some((vec![5], eighth)));
        assert_eq!(part(&[[1, 3]], &[1024]), None);
        assert_eq!(part(&[[1, 1]], &[0]), None);
    }

    #[test]
    fn the_usual_words_give_a_repeat_its_meaning() {
        let cases = [
            ("D. S. al Coda", NavigationKind::DalSegno(Until::Coda)),
            ("D.C.", NavigationKind::DaCapo(Until::End)),
            ("D.C. al Fine", NavigationKind::DaCapo(Until::Fine)),
            ("To Coda", NavigationKind::ToCoda),
            ("Fine", NavigationKind::Fine),
        ];
        for (text, kind) in cases {
            assert_eq!(navigation(text, ""), Some(kind), "{text}");
        }
        assert_eq!(navigation("%", "segno "), Some(NavigationKind::Segno));
        assert_eq!(navigation("dsus4", ""), None);
    }
}

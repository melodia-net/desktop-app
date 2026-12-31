use std::collections::HashMap;

use melodia_model::{
    Alteration, Clef, ClefSign, Fraction, GroupSymbol, Instrument, InstrumentId, Interval, Measure,
    MeasureId, Mix, Notation, Piece, Pitch, Sound, Staff, StaffAttributeChanges, StaffGroup,
    StaffId, StaffStyle, StaffStyleId, Step, StyleRegion, Styles, Text, TextContent, TextRun,
};

use super::{ImportedClef, Importer, small};
use crate::Loss;
use crate::exchange;

impl Importer<'_> {
    pub(super) fn clefs(&mut self) {
        for source in &self.score.clefs {
            let sign = match source.kind.as_str() {
                "f" => ClefSign::F,
                "c" => ClefSign::C,
                "percussion" => ClefSign::Percussion,
                "tab" => ClefSign::Tab,
                _ => ClefSign::G,
            };
            let clef = match sign {
                ClefSign::Percussion => Clef::PERCUSSION,
                ClefSign::Tab => Clef::new(ClefSign::Tab, 3),
                _ => Clef {
                    sign,
                    // From half spaces below the top line to lines above the bottom.
                    line: small((source.position + 8).div_euclid(2) + 1),
                    octave: small(source.octave.clamp(-3, 3)),
                },
            };
            self.clefs.push(ImportedClef {
                clef,
                blank: source.blank,
            });
        }
    }

    /// A clef by its number in Finale's list.
    pub(super) fn clef(&mut self, index: usize) -> ImportedClef {
        let source = self.score.clefs.get(index);
        let (Some(source), Some(&clef)) = (source, self.clefs.get(index)) else {
            self.lose(Loss::Clef);
            return ImportedClef {
                clef: Clef::TREBLE,
                blank: false,
            };
        };
        let middle_c = i64::from(Pitch::new(Step::C, Alteration::NATURAL, 4).diatonic());
        let top_line = i64::from(clef.clef.bottom_line()) + 8;
        if source.kind == "unknown" || source.middle_c != middle_c - top_line {
            self.lose(Loss::Clef);
        }
        clef
    }

    pub(super) fn staves(&mut self, piece: &mut Piece) {
        for source in &self.score.staves {
            let clef = self.clef(self.written_clef(source));
            let mut staff = Staff::new(self.ids.next(), clef.clef);
            self.staves.insert(source.id, staff.id);
            self.look(source).apply(&mut staff.attributes);
            // The instrument has it.
            staff.attributes.transposition = None;
            staff.attributes.clefs &= !clef.blank;
            staff.attributes.measure_numbers =
                !self.numbers_only_there() && source.hide_measure_numbers != Some(true);
            piece.staves.push(staff);
        }
        self.instruments(piece);
        self.groups(piece);
    }

    /// Whether only the top or bottom staff has measure numbers, whatever the
    /// others say.
    fn numbers_only_there(&self) -> bool {
        self.score
            .number_regions
            .iter()
            .any(|region| region.only_there)
    }

    /// The clef that is printed. Some instruments are written in another clef
    /// than the one for how they sound.
    fn written_clef(&self, staff: &exchange::Staff) -> usize {
        let written = staff.transposition.as_ref().and_then(|by| by.clef);
        written
            .filter(|_| self.score.options.written_pitch)
            .or(staff.clef)
            .unwrap_or(0)
    }

    fn instruments(&mut self, piece: &mut Piece) {
        let score = self.score;
        let sources: HashMap<i64, &exchange::Staff> =
            score.staves.iter().map(|staff| (staff.id, staff)).collect();
        let mut previous = None;
        for (order, source) in score.staves.iter().enumerate() {
            let together = score
                .instruments
                .iter()
                .position(|staves| staves.contains(&source.id));
            let staff = piece.staves[order].id;
            if together.is_some() && together == previous {
                if let Some(instrument) = piece.instruments.last_mut() {
                    instrument.staves.push(staff);
                }
                let first = &piece.instruments.last().map(|one| one.transposition);
                let own = interval(source.transposition.as_ref());
                if *first != Some(own) {
                    piece.staves[order].attributes.transposition = Some(own);
                }
                continue;
            }
            previous = together;
            let percussion = source.notation.as_deref() == Some("percussion");
            let instrument = Instrument {
                id: self.ids.next(),
                name: self.staff_name(sources[&source.id]),
                short_name: self.text(&source.short_name),
                transposition: interval(source.transposition.as_ref()),
                sound: if percussion {
                    Sound::Percussion
                } else {
                    Sound::Unset
                },
                mix: Mix::default(),
                staves: vec![staff],
            };
            piece.instruments.push(instrument);
        }
    }

    fn staff_name(&mut self, staff: &exchange::Staff) -> Text {
        if staff.hide_name {
            return Text::default();
        }
        let mut name = self.text(&staff.name);
        let number = staff.name_number.trim();
        if !number.is_empty() && !name.runs.is_empty() {
            let (at, said) = if staff.name_number_first {
                (0, format!("{number} "))
            } else {
                (name.runs.len(), format!(" {number}"))
            };
            let style = name.runs[at.min(name.runs.len() - 1)].style.clone();
            let content = TextContent::Plain(said);
            name.runs.insert(at, TextRun { content, style });
        }
        name
    }

    fn groups(&mut self, piece: &mut Piece) {
        let place = |staff: i64| {
            let sources = &self.score.staves;
            sources.iter().position(|source| source.id == staff)
        };
        let mut groups: Vec<_> = self
            .score
            .groups
            .iter()
            .filter_map(|group| {
                let (first, last) = (place(group.from_staff)?, place(group.to_staff)?);
                Some((first.min(last), first.max(last), group))
            })
            .collect();
        // Outer groups first.
        groups.sort_by_key(|&(first, last, _)| (std::cmp::Reverse(last - first), first));

        for (first, last, source) in groups {
            let measure = |number: Option<i64>, or: Option<&Measure>| {
                let index = number.and_then(|number| self.places.get(&number));
                let found = index.and_then(|&index| piece.measures.get(index));
                found.or(or).map(|measure| measure.id)
            };
            let (start, end) = (piece.measures.first(), piece.measures.last());
            let measures = measure(source.from_measure, start).zip(measure(source.to_measure, end));
            let whole = start.zip(end).map(|(start, end)| (start.id, end.id));
            let measures = measures.filter(|_| measures != whole);
            if source.barlines == "between" || source.barline.is_some() {
                self.lose(Loss::Barline);
            }
            let mut name = self.text(&source.name);
            let mut short_name = self.text(&source.short_name);
            // Finale names a piano by its group. Here it is the instrument's name.
            let (top, bottom) = (piece.staves[first].id, piece.staves[last].id);
            let instrument = piece.instruments.iter_mut().find(|instrument| {
                instrument.staves.first() == Some(&top) && instrument.staves.last() == Some(&bottom)
            });
            if let Some(instrument) = instrument.filter(|_| measures.is_none()) {
                if instrument.name.runs.is_empty() {
                    instrument.name = std::mem::take(&mut name);
                }
                if instrument.short_name.runs.is_empty() {
                    instrument.short_name = std::mem::take(&mut short_name);
                }
            }
            piece.groups.push(StaffGroup {
                id: self.ids.next(),
                first: top,
                last: bottom,
                symbol: match source.bracket.as_str() {
                    "brace" => GroupSymbol::Brace,
                    "bracket" | "line" => GroupSymbol::Bracket,
                    "sub_bracket" => GroupSymbol::Square,
                    _ => GroupSymbol::None,
                },
                joined_barlines: source.barlines == "through",
                name,
                short_name,
                measures,
            });
        }
    }

    /// Staff styles, after the notes, because Finale ends them on a note.
    pub(super) fn staff_styles(&mut self, piece: &mut Piece, styles: &mut Styles) {
        for source in &self.score.staff_styles {
            let changes = self.look(&source.look);
            if source.staff_name.is_some() {
                self.lose(Loss::NameChange);
            }
            let staff = self.staves.get(&source.staff).copied();
            let start = self.moment(source.from_measure, source.from);
            let end = self.style_end(source);
            let (Some(staff), Some((start, at)), Some(end)) = (staff, start, end) else {
                continue;
            };
            let start = (self.measures[start].id, at);
            if changes == StaffAttributeChanges::default() {
                continue;
            }
            let style = self.style(styles, &source.name, changes);
            if let Some(staff) = piece.staves.iter_mut().find(|one| one.id == staff) {
                staff.styles.push(StyleRegion { style, start, end });
            }
        }
    }

    fn style(
        &mut self,
        styles: &mut Styles,
        name: &str,
        changes: StaffAttributeChanges,
    ) -> StaffStyleId {
        let mut known = styles.staff_styles.iter();
        if let Some(style) = known.find(|style| style.name == name && style.changes == changes) {
            return style.id;
        }
        let id = self.ids.next();
        styles.staff_styles.push(StaffStyle {
            id,
            name: name.to_owned(),
            changes,
        });
        id
    }

    /// The first moment that a staff style no longer covers.
    fn style_end(&self, style: &exchange::StaffStyle) -> Option<(MeasureId, Fraction)> {
        let index = *self.places.get(&style.to_measure)?;
        if let Some(last) = style.to {
            let cell = self
                .score
                .cells
                .iter()
                .find(|cell| cell.staff == style.staff && cell.measure == style.to_measure);
            let layers = cell.into_iter().flat_map(|cell| &cell.layers);
            let end = layers
                .flat_map(|layer| &layer.entries)
                .map(|entry| (entry.at.0, entry.at.0 + entry.lasts.0))
                .filter(|&(start, end)| start <= last.0 && last.0 < end)
                .map(|(_, end)| end)
                .min()?;
            let (_, end) = self.moment(style.to_measure, exchange::Time(end))?;
            return Some((self.measures[index].id, end));
        }
        // To the start of the next measure, or past any moment of the last one.
        Some(match self.measures.get(index + 1) {
            Some(next) => (next.id, Fraction::ZERO),
            None => (self.measures[index].id, Fraction::from(1000)),
        })
    }

    /// What a staff's settings, or a staff style, say about its look.
    fn look(&mut self, staff: &exchange::Staff) -> StaffAttributeChanges {
        let ignored = [
            staff.hide_ties,
            staff.hide_dots,
            staff.hide_chords,
            staff.hide_lyrics,
            staff.blank_measures,
        ];
        for _ in ignored.into_iter().filter(|&hidden| hidden == Some(true)) {
            self.lose(Loss::StaffSetting);
        }
        if staff.line_positions.is_some() {
            self.lose(Loss::StaffLines);
        }
        let custom_lines = staff.line_positions.as_ref().map(|lines| {
            let lines = i64::try_from(lines.len());
            lines.unwrap_or(i64::MAX)
        });
        let hidden_lines = (staff.hide_lines == Some(true)).then_some(0);
        let shown = |hidden: Option<bool>| hidden.map(|hidden| !hidden);
        StaffAttributeChanges {
            lines: hidden_lines.or(staff.lines).or(custom_lines).map(small),
            size: None,
            notation: staff.alternate.as_deref().map(|name| match name {
                "slashes" => Notation::Slashes,
                "rhythmic" => Notation::Rhythm,
                "one_bar_repeat" => Notation::RepeatOneMeasure,
                "two_bar_repeat" => Notation::RepeatTwoMeasures,
                "blank" | "blank_with_rests" => Notation::Blank,
                _ => Notation::Standard,
            }),
            clefs: shown(staff.hide_clefs),
            key_signatures: shown(staff.hide_keys),
            time_signatures: shown(staff.hide_times),
            barlines: shown(staff.hide_barlines),
            stems: shown(staff.hide_stems),
            rests: shown(staff.hide_rests),
            measure_numbers: shown(staff.hide_measure_numbers)
                .filter(|_| !self.numbers_only_there()),
            transposition: staff.transposition.as_ref().map(|by| interval(Some(by))),
        }
    }

    pub(super) fn staff(&self, number: i64) -> Option<StaffId> {
        self.staves.get(&number).copied()
    }
}

/// The instrument that each staff belongs to.
pub(super) fn owners(piece: &Piece) -> HashMap<StaffId, InstrumentId> {
    let instruments = piece.instruments.iter();
    instruments
        .flat_map(|instrument| {
            let staves = instrument.staves.iter();
            staves.map(|&staff| (staff, instrument.id))
        })
        .collect()
}

/// From the sounding to the written pitch.
fn interval(by: Option<&exchange::Transposition>) -> Interval {
    const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let Some(by) = by else {
        return Interval::UNISON;
    };
    let steps: i32 = small(by.steps.clamp(-70, 70));
    let distance = usize::try_from(steps.unsigned_abs()).unwrap_or(0);
    let octaves: i32 = small(i64::from(steps.unsigned_abs()) / 7);
    let natural = octaves * 12 + MAJOR[distance % 7];
    // The alteration raises, also when the interval goes down.
    let alteration: i32 = small(by.alteration.clamp(-24, 24));
    Interval {
        steps,
        semitones: natural * steps.signum() + alteration,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transpositions_become_intervals() {
        let by = |steps, alteration| {
            interval(Some(&exchange::Transposition {
                steps,
                alteration,
                clef: None,
            }))
        };
        let is = |steps, semitones| Interval { steps, semitones };
        // B flat and E flat clarinet, alto and tenor saxophone, clarinet in A.
        assert_eq!(by(1, 0), is(1, 2));
        assert_eq!(by(-2, 1), is(-2, -3));
        assert_eq!(by(5, 0), is(5, 9));
        assert_eq!(by(8, 0), is(8, 14));
        assert_eq!(by(2, -1), is(2, 3));
    }
}

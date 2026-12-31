//! Writes MusicXML 4.0, plain or compressed.

mod accidentals;
mod beams;
mod marks;
mod note;
mod part;
mod xml;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Write as _};

use melodia_model::{
    Document, GroupSymbol, Instrument, Length, Margins, Mix, NoteValue, PageFormat, Piece,
    Placement, Sound, StaffId, Text, TextContent,
};
use zip::write::SimpleFileOptions;

use self::xml::Xml;

/// MusicXML numbers lines and voices of one kind from 1 to this.
const MAX_NUMBER: usize = 16;

/// A score as MusicXML.
#[derive(Clone, Debug)]
pub struct Export {
    /// The XML. For a compressed file, pass it to [`compress_musicxml`].
    pub xml: String,
    /// What MusicXML cannot hold, and how often each occurred.
    pub left_out: BTreeMap<LeftOut, usize>,
}

/// Something that does not come along to MusicXML.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LeftOut {
    /// A line whose ends are unclear or on two instruments.
    Line,
    /// A note without any length that is not printed either.
    Note,
    /// A mark that only changes playback, or that only the parts show.
    HiddenMark,
    /// A drawing that belongs to a measure.
    Drawing,
    /// A special symbol on a note.
    Symbol,
    /// A music symbol within a text.
    TextSymbol,
    /// A region where a staff looks different, such as with slashes.
    StaffStyle,
    /// The reverb of an instrument, or that it is muted or heard alone.
    Mix,
}

/// Writes one piece as MusicXML. `software` is the name of the program, which
/// goes into the file.
#[must_use]
pub fn write_musicxml(document: &Document, piece: &Piece, software: &str) -> Export {
    let mut writer = Writer {
        document,
        piece,
        left_out: BTreeMap::new(),
    };
    let mut xml = Xml::new(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" ",
        "\"http://www.musicxml.org/dtds/partwise.dtd\">\n",
    ));
    xml.element("score-partwise", &[("version", Some("4.0"))], |xml| {
        writer.info(xml, software);
        writer.page(xml);
        xml.element("part-list", &[], |xml| writer.part_list(xml));
        for (index, instrument) in piece.instruments.iter().enumerate() {
            let id = part_id(index);
            xml.element("part", &[("id", Some(&id))], |xml| {
                writer.part(xml, instrument, index);
            });
            let mix = instrument.mix;
            if mix.muted || mix.solo || mix.reverb != Mix::REVERB {
                writer.leave_out(LeftOut::Mix);
            }
        }
    });
    Export {
        xml: xml.finish(),
        left_out: writer.left_out,
    }
}

/// Packs MusicXML into a compressed file, with the extension `.mxl`.
///
/// # Errors
/// Fails only if the score is too large for the format.
pub fn compress_musicxml(xml: &str) -> Result<Vec<u8>, zip::result::ZipError> {
    const CONTAINER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <container>\n<rootfiles>\n\
        <rootfile full-path=\"score.musicxml\" \
        media-type=\"application/vnd.recordare.musicxml+xml\"/>\n\
        </rootfiles>\n</container>\n";
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // The kind of file comes first and uncompressed, so that it can be seen
    // without unpacking.
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    archive.start_file("mimetype", stored)?;
    archive.write_all(b"application/vnd.recordare.musicxml")?;
    let options = SimpleFileOptions::default();
    archive.start_file("META-INF/container.xml", options)?;
    archive.write_all(CONTAINER.as_bytes())?;
    archive.start_file("score.musicxml", options)?;
    archive.write_all(xml.as_bytes())?;
    Ok(archive.finish()?.into_inner())
}

fn mixed(xml: &mut Xml, mix: Mix) {
    if mix.volume != Mix::VOLUME {
        xml.text("volume", &[], mix.volume);
    }
    if mix.pan != 0 {
        let side = f64::from(mix.pan) / 100.0;
        xml.text("pan", &[], format!("{:.1}", side.asin().to_degrees()));
    }
}

struct Writer<'a> {
    document: &'a Document,
    piece: &'a Piece,
    left_out: BTreeMap<LeftOut, usize>,
}

impl Writer<'_> {
    fn leave_out(&mut self, what: LeftOut) {
        *self.left_out.entry(what).or_default() += 1;
    }

    fn info(&self, xml: &mut Xml, software: &str) {
        let info = &self.piece.info;
        if !info.title.is_empty() {
            xml.element("work", &[], |xml| xml.text("work-title", &[], &info.title));
        }
        if !info.subtitle.is_empty() {
            xml.text("movement-title", &[], &info.subtitle);
        }
        xml.element("identification", &[], |xml| {
            let creators = [
                ("composer", &info.composer),
                ("arranger", &info.arranger),
                ("lyricist", &info.lyricist),
            ];
            for (kind, name) in creators {
                if !name.is_empty() {
                    xml.text("creator", &[("type", Some(kind))], name);
                }
            }
            if !info.copyright.is_empty() {
                xml.text("rights", &[], &info.copyright);
            }
            xml.element("encoding", &[], |xml| {
                xml.text("software", &[], software);
                // What this program works out by itself where the file is silent.
                for element in ["accidental", "beam", "stem"] {
                    let supported = if element == "stem" { "no" } else { "yes" };
                    let attributes = [("element", Some(element)), ("type", Some(supported))];
                    xml.empty("supports", &attributes);
                }
            });
        });
    }

    fn page(&self, xml: &mut Xml) {
        let Some(page) = self.document.score().map(|score| &score.page) else {
            return;
        };
        if page.size == 0 {
            return;
        }
        xml.element("defaults", &[], |xml| {
            // Forty tenths are the height of a staff.
            let staff = STAFF_HEIGHT.scale(i32::from(page.size), 100);
            xml.element("scaling", &[], |xml| {
                xml.text("millimeters", &[], decimal(millimetres_100(staff), 4));
                xml.text("tenths", &[], 40);
            });
            xml.element("page-layout", &[], |xml| {
                xml.text("page-height", &[], tenths(page.height, page));
                xml.text("page-width", &[], tenths(page.width, page));
                let sides: &[(&str, &Margins)] = match &page.left_pages {
                    Some(left) => &[("odd", &page.margins), ("even", left)],
                    None => &[("both", &page.margins)],
                };
                for (pages, margins) in sides {
                    xml.element("page-margins", &[("type", Some(pages))], |xml| {
                        xml.text("left-margin", &[], tenths(margins.left, page));
                        xml.text("right-margin", &[], tenths(margins.right, page));
                        xml.text("top-margin", &[], tenths(margins.top, page));
                        xml.text("bottom-margin", &[], tenths(margins.bottom, page));
                    });
                }
            });
        });
    }

    fn part_list(&mut self, xml: &mut Xml) {
        let instruments = &self.piece.instruments;
        let owner = |staff: StaffId| {
            let has = |instrument: &Instrument| instrument.staves.contains(&staff);
            instruments.iter().position(has)
        };
        // A group is around whole parts. The brace of one instrument is not a
        // group here, since every program draws it by itself.
        let groups: Vec<_> = self
            .piece
            .groups_at(0)
            .filter_map(|group| {
                let (first, last) = (owner(group.first)?, owner(group.last)?);
                let is_own = first == last && instruments[first].staves.len() > 1;
                (first <= last && !is_own).then_some((first, last, group))
            })
            .take(MAX_NUMBER)
            .collect();
        for (index, instrument) in instruments.iter().enumerate() {
            for (number, (_, _, group)) in groups
                .iter()
                .enumerate()
                .filter(|(_, (first, _, _))| *first == index)
            {
                let number = (number + 1).to_string();
                let attributes = [("type", Some("start")), ("number", Some(number.as_str()))];
                xml.element("part-group", &attributes, |xml| {
                    for (element, name) in [
                        ("group-name", &group.name),
                        ("group-abbreviation", &group.short_name),
                    ] {
                        let name = name.to_plain();
                        if !name.is_empty() {
                            xml.text(element, &[], name);
                        }
                    }
                    let symbol = match group.symbol {
                        GroupSymbol::None => "none",
                        GroupSymbol::Brace => "brace",
                        GroupSymbol::Bracket => "bracket",
                        GroupSymbol::Square => "square",
                    };
                    xml.text("group-symbol", &[], symbol);
                    xml.text("group-barline", &[], yes_or_no(group.joined_barlines));
                });
            }
            self.score_part(xml, index, instrument);
            // The inner groups end first.
            for (number, _) in groups
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, (_, last, _))| *last == index)
            {
                let number = (number + 1).to_string();
                xml.empty(
                    "part-group",
                    &[("type", Some("stop")), ("number", Some(&number))],
                );
            }
        }
    }

    fn score_part(&self, xml: &mut Xml, index: usize, instrument: &Instrument) {
        let id = part_id(index);
        xml.element("score-part", &[("id", Some(&id))], |xml| {
            let name = instrument.name.to_plain();
            let hidden = name.is_empty().then_some("no");
            xml.text("part-name", &[("print-object", hidden)], &name);
            let short_name = instrument.short_name.to_plain();
            if !short_name.is_empty() {
                xml.text("part-abbreviation", &[], short_name);
            }
            let sound = sound_id(&id);
            xml.element("score-instrument", &[("id", Some(&sound))], |xml| {
                xml.text("instrument-name", &[], &name);
            });
            let drums = self.drums(instrument);
            for &key in &drums {
                let id = drum_id(&id, key);
                xml.element("score-instrument", &[("id", Some(&id))], |xml| {
                    xml.text("instrument-name", &[], format!("{name} {key}").trim());
                });
            }
            // Channel 10 is for percussion.
            let channel = match (instrument.sound, index % 15) {
                (Sound::Percussion, _) => 10,
                (_, place) if place < 9 => place + 1,
                (_, place) => place + 2,
            };
            xml.element("midi-instrument", &[("id", Some(&sound))], |xml| {
                xml.text("midi-channel", &[], channel);
                if let Sound::Program(program) = instrument.sound {
                    xml.text("midi-program", &[], i32::from(program) + 1);
                }
                mixed(xml, instrument.mix);
            });
            for &key in &drums {
                let id = drum_id(&id, key);
                xml.element("midi-instrument", &[("id", Some(&id))], |xml| {
                    xml.text("midi-channel", &[], channel);
                    xml.text("midi-unpitched", &[], i32::from(key) + 1);
                    mixed(xml, instrument.mix);
                });
            }
        });
    }

    /// The drums that a percussion instrument plays, as MIDI keys.
    fn drums(&self, instrument: &Instrument) -> BTreeSet<u8> {
        if instrument.sound != Sound::Percussion {
            return BTreeSet::new();
        }
        let measures = self.piece.measures.iter();
        measures
            .flat_map(|measure| &measure.music)
            .filter(|(staff, _)| instrument.staves.contains(staff))
            .flat_map(|(_, music)| &music.layers)
            .flat_map(|layer| {
                let passages = layer.second.iter().map(|passage| &passage.entries);
                std::iter::once(&layer.first).chain(passages)
            })
            .flatten()
            .flat_map(|entry| &entry.notes)
            .filter_map(|note| note.drum)
            .collect()
    }

    /// The words of a text, with automatic values filled in. Symbols of the
    /// music font have no place there.
    fn plain(&mut self, text: &Text) -> String {
        let runs = text.runs.iter();
        runs.map(|run| self.said(&run.content)).collect()
    }

    fn said(&mut self, content: &TextContent) -> String {
        use melodia_model::Insert;
        let info = &self.piece.info;
        match content {
            TextContent::Plain(text) => text.clone(),
            TextContent::Music(_) => {
                self.leave_out(LeftOut::TextSymbol);
                String::new()
            }
            TextContent::Insert(insert) => match insert {
                Insert::Title => info.title.clone(),
                Insert::Subtitle => info.subtitle.clone(),
                Insert::Composer => info.composer.clone(),
                Insert::Arranger => info.arranger.clone(),
                Insert::Lyricist => info.lyricist.clone(),
                Insert::Copyright => info.copyright.clone(),
                // They would be wrong on another page or day.
                Insert::PageNumber
                | Insert::PageCount
                | Insert::LayoutName
                | Insert::FileName
                | Insert::Date
                | Insert::Time => String::new(),
            },
        }
    }
}

/// The height of a staff of five lines at full size.
const STAFF_HEIGHT: Length = Length::from_evpu(96);

fn part_id(index: usize) -> String {
    format!("P{}", index + 1)
}

/// The part's own sound, which notes name when they name no drum.
fn sound_id(part: &str) -> String {
    format!("{part}-I1")
}

fn drum_id(part: &str, key: u8) -> String {
    format!("{part}-D{key}")
}

/// A page distance in tenths of a staff space, as this page is scaled.
fn tenths(length: Length, page: &PageFormat) -> String {
    let staff = STAFF_HEIGHT.scale(i32::from(page.size), 100).units();
    let hundredths = i64::from(length.units()) * 4000 / i64::from(staff.max(1));
    decimal(hundredths, 2)
}

/// In 1/10000 millimetre.
fn millimetres_100(length: Length) -> i64 {
    let inch = i64::from(Length::from_evpu(288).units());
    i64::from(length.units()) * 254_000 / inch
}

/// Writes a whole number of tenths, hundredths and so on as a decimal.
fn decimal(number: i64, places: u32) -> String {
    let unit = 10_u64.pow(places);
    let sign = if number < 0 { "-" } else { "" };
    let number = number.unsigned_abs();
    let digits = usize::try_from(places).unwrap_or(0);
    let text = format!("{sign}{}.{:0digits$}", number / unit, number % unit);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

const fn yes_or_no(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

const fn side(placement: Placement) -> Option<&'static str> {
    match placement {
        Placement::Auto => None,
        Placement::Above => Some("above"),
        Placement::Below => Some("below"),
    }
}

/// The name of a note value. The shortest have none.
const fn value_name(value: NoteValue) -> Option<&'static str> {
    Some(match value {
        NoteValue::N4096th | NoteValue::N2048th => return None,
        NoteValue::N1024th => "1024th",
        NoteValue::N512th => "512th",
        NoteValue::N256th => "256th",
        NoteValue::N128th => "128th",
        NoteValue::N64th => "64th",
        NoteValue::N32nd => "32nd",
        NoteValue::N16th => "16th",
        NoteValue::Eighth => "eighth",
        NoteValue::Quarter => "quarter",
        NoteValue::Half => "half",
        NoteValue::Whole => "whole",
        NoteValue::Breve => "breve",
        NoteValue::Longa => "long",
        NoteValue::Maxima => "maxima",
    })
}

#[cfg(test)]
mod tests;

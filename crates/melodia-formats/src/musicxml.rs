//! Reads and writes MusicXML, plain or compressed.

mod directions;
mod measure;
mod note;
mod symbols;
mod write;

pub use write::{Export, LeftOut, compress_musicxml, write_musicxml};

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io::{Cursor, Read};

use melodia_model::{
    Barline, Clef, ClefSign, Document, GroupSymbol, InstrumentId, MarkId, Mix, Piece, PieceInfo,
    PieceLayout, Sound, StaffAttributes, StaffGroup, StaffId, SystemSettings, SystemStart, Text,
};
use roxmltree::{Node, ParsingOptions};

/// No score is anywhere near this large, but a damaged or hostile archive can
/// claim to be.
const MAX_XML_BYTES: u64 = 512 * 1024 * 1024;

/// What to take over from a MusicXML file.
#[derive(Clone, Copy, Debug)]
pub struct MusicXmlOptions {
    /// Starts systems and pages where the file does.
    pub keep_breaks: bool,
}

impl Default for MusicXmlOptions {
    fn default() -> Self {
        Self { keep_breaks: true }
    }
}

/// A score that was read from a file.
#[derive(Clone, Debug)]
pub struct Import {
    /// The score.
    pub document: Document,
    /// The names of MusicXML elements that were left out, and how often each
    /// occurred.
    pub left_out: BTreeMap<String, usize>,
}

/// Why a file could not be read as MusicXML.
#[derive(Debug)]
pub enum MusicXmlError {
    /// The compressed file is damaged.
    Archive(zip::result::ZipError),
    /// The compressed file holds no score.
    NoScore,
    /// The score is too large to be real.
    TooLarge,
    /// The text is in an unknown encoding.
    Encoding,
    /// The XML is damaged.
    Xml(roxmltree::Error),
    /// The XML is not a MusicXML score that Melodia knows.
    NotAScore,
}

impl fmt::Display for MusicXmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Archive(error) => write!(f, "the compressed file is damaged: {error}"),
            Self::NoScore => write!(f, "the compressed file holds no score"),
            Self::TooLarge => write!(f, "the score is too large"),
            Self::Encoding => write!(f, "the text is in an unknown encoding"),
            Self::Xml(error) => write!(f, "the XML is damaged: {error}"),
            Self::NotAScore => write!(f, "the file is not a part-wise MusicXML score"),
        }
    }
}

impl std::error::Error for MusicXmlError {}

/// Reads a MusicXML score, plain (`.musicxml`, `.xml`) or compressed (`.mxl`).
///
/// # Errors
/// Fails if the file is damaged or is not a part-wise MusicXML score.
pub fn read_musicxml(bytes: &[u8], options: MusicXmlOptions) -> Result<Import, MusicXmlError> {
    let xml = if bytes.starts_with(b"PK") {
        decode(&unpack(bytes)?)?
    } else {
        decode(bytes)?
    };
    let parsing = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let tree =
        roxmltree::Document::parse_with_options(&xml, parsing).map_err(MusicXmlError::Xml)?;
    let root = tree.root_element();
    if !root.has_tag_name("score-partwise") {
        return Err(MusicXmlError::NotAScore);
    }
    Ok(Reader::new(options).read(root))
}

fn unpack(bytes: &[u8]) -> Result<Vec<u8>, MusicXmlError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(MusicXmlError::Archive)?;
    let mut read = |name: &str| -> Result<Vec<u8>, MusicXmlError> {
        let file = archive.by_name(name).map_err(MusicXmlError::Archive)?;
        let mut content = Vec::new();
        file.take(MAX_XML_BYTES + 1)
            .read_to_end(&mut content)
            .map_err(|error| MusicXmlError::Archive(error.into()))?;
        if content.len() as u64 > MAX_XML_BYTES {
            return Err(MusicXmlError::TooLarge);
        }
        Ok(content)
    };
    let container = decode(&read("META-INF/container.xml")?)?;
    let container = roxmltree::Document::parse(&container).map_err(MusicXmlError::Xml)?;
    let score = container
        .descendants()
        .find(|node| node.has_tag_name("rootfile"))
        .and_then(|node| node.attribute("full-path"))
        .ok_or(MusicXmlError::NoScore)?;
    read(score)
}

/// MusicXML is in UTF-8 or UTF-16.
fn decode(bytes: &[u8]) -> Result<String, MusicXmlError> {
    let utf16 = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        let units = bytes.as_chunks().0.iter().map(|&pair| unit(pair));
        char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .map_err(|_| MusicXmlError::Encoding)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] | rest => {
            String::from_utf8(rest.to_vec()).map_err(|_| MusicXmlError::Encoding)
        }
    }
}

/// Finds the first child with a name.
fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|child| child.has_tag_name(name))
}

/// The text of a child, without the space around it.
fn child_text<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(node, name)?.text().map(str::trim)
}

/// The number in a child.
/// How a `midi-instrument` is mixed.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "both are in range"
)]
fn mix(midi: Node<'_, '_>) -> Mix {
    let number = |name| child_number::<f64>(midi, name).filter(|number| number.is_finite());
    let usual = Mix::default();
    Mix {
        volume: number("volume").map_or(usual.volume, |volume| {
            volume.clamp(0.0, 100.0).round() as u8
        }),
        // What comes from behind sounds like what comes from the front.
        pan: number("pan").map_or(usual.pan, |degrees| {
            (degrees.to_radians().sin() * 100.0).round() as i8
        }),
        ..usual
    }
}

fn child_number<T: std::str::FromStr>(node: Node<'_, '_>, name: &str) -> Option<T> {
    child_text(node, name)?.parse().ok()
}

struct Reader {
    options: MusicXmlOptions,
    document: Document,
    piece: Piece,
    layout: PieceLayout,
    left_out: BTreeMap<String, usize>,
    /// The numbers of the rolled chords in the measure that is being read.
    rolls: HashMap<MarkId, String>,
}

impl Reader {
    fn new(options: MusicXmlOptions) -> Self {
        let mut document = Document::empty();
        let piece = Piece::new(document.ids.next());
        Self {
            options,
            document,
            piece,
            layout: PieceLayout::default(),
            left_out: BTreeMap::new(),
            rolls: HashMap::new(),
        }
    }

    fn leave_out(&mut self, node: Node<'_, '_>) {
        let name = node.tag_name().name();
        *self.left_out.entry(name.to_owned()).or_default() += 1;
    }

    fn read(mut self, root: Node<'_, '_>) -> Import {
        self.info(root);
        let parts: Vec<Node<'_, '_>> = root
            .children()
            .filter(|node| node.has_tag_name("part"))
            .collect();
        let measures = |part: &Node<'_, '_>| {
            let measures = part.children();
            measures.filter(|node| node.has_tag_name("measure")).count()
        };
        let count = parts.iter().map(measures).max().unwrap_or(0);
        self.piece.add_measures(&mut self.document.ids, count);

        let mut staves = BTreeMap::new();
        for part in &parts {
            let id = part.attribute("id").unwrap_or_default();
            let instrument = self.instrument(root, id, *part);
            let own = self.piece.instruments.last();
            let own = own.map(|own| own.staves.clone()).unwrap_or_default();
            let drums = drums(definition(root, id));
            measure::read_part(&mut self, *part, instrument, drums, &own);
            staves.insert(id.to_owned(), own);
        }
        self.groups(root, &staves);
        if self
            .piece
            .measures
            .iter()
            .all(|measure| measure.barline == Barline::Normal)
            && let Some(last) = self.piece.measures.last_mut()
        {
            last.barline = Barline::Final;
        }

        self.document.add_usual_texts();
        if let Some(score) = self.document.layouts.first_mut() {
            score.pieces.insert(self.piece.id, self.layout);
        }
        self.document.pieces.push(self.piece);
        Import {
            document: self.document,
            left_out: self.left_out,
        }
    }

    /// Title and names, from their own elements or else from the credits, which
    /// only say how they look.
    fn info(&mut self, root: Node<'_, '_>) {
        let info = &mut self.piece.info;
        let text = |node: Option<Node<'_, '_>>, name| {
            node.and_then(|node| child_text(node, name))
                .unwrap_or_default()
                .to_owned()
        };
        let work = child(root, "work");
        let movement = text(Some(root), "movement-title");
        info.title = text(work, "work-title");
        if info.title.is_empty() {
            info.title = movement;
        } else if movement != info.title {
            info.subtitle = movement;
        }
        let identification = child(root, "identification");
        info.copyright = text(identification, "rights");
        for creator in identification.into_iter().flat_map(|node| node.children()) {
            let name = creator.text().unwrap_or_default().trim().to_owned();
            match creator.attribute("type") {
                Some("composer") => info.composer = name,
                Some("arranger") => info.arranger = name,
                Some("lyricist" | "poet") => info.lyricist = name,
                _ => {}
            }
        }
        credits(root, info);
    }

    fn instrument(&mut self, root: Node<'_, '_>, id: &str, part: Node<'_, '_>) -> InstrumentId {
        let definition = definition(root, id);
        let text = |name| {
            let shown = definition.and_then(|node| child(node, name));
            let hidden = shown.is_some_and(|node| node.attribute("print-object") == Some("no"));
            let text = shown.and_then(|node| node.text()).unwrap_or_default();
            if hidden {
                Text::default()
            } else {
                name_text(text)
            }
        };
        let staves = part
            .descendants()
            .filter(|node| node.has_tag_name("staves"))
            .filter_map(|node| node.text()?.trim().parse::<usize>().ok())
            .max()
            .unwrap_or(1)
            .clamp(1, 16);
        let clefs: Vec<Clef> = (1..=staves).map(|staff| first_clef(part, staff)).collect();
        let ids = &mut self.document.ids;
        let instrument = self.piece.add_instrument(ids, text("part-name"), &clefs);
        let first = self.piece.staves.len() - staves;
        for (number, own) in (1..).zip(&mut self.piece.staves[first..]) {
            for details in first_attributes(part, "staff-details", number) {
                read_staff_details(details, &mut own.attributes);
            }
        }
        if let Some(added) = self.piece.instruments.last_mut() {
            added.short_name = text("part-abbreviation");
            let midi = definition.and_then(|node| child(node, "midi-instrument"));
            let number = |name| midi.and_then(|midi| child_number::<u8>(midi, name));
            // A singer who also claps is not a drummer.
            let sounds = definition.into_iter().flat_map(|node| node.children());
            let sounds = sounds.filter(|node| node.has_tag_name("midi-instrument"));
            let drums = drums(definition).len();
            if number("midi-channel") == Some(10) || (drums > 0 && drums == sounds.count()) {
                added.sound = Sound::Percussion;
            } else if let Some(program @ 1..=128) = number("midi-program") {
                added.sound = Sound::Program(program - 1);
            }
            added.mix = midi.map(mix).unwrap_or_default();
            if let [first, .., last] = added.staves[..] {
                self.piece.groups.push(StaffGroup {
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
        }
        instrument
    }

    fn groups(&mut self, root: Node<'_, '_>, staves: &BTreeMap<String, Vec<StaffId>>) {
        let mut open: Vec<(&str, usize)> = Vec::new();
        let mut groups: Vec<StaffGroup> = Vec::new();
        let list = child(root, "part-list");
        for node in list.into_iter().flat_map(|list| list.children()) {
            if node.has_tag_name("score-part") {
                let own = node.attribute("id").and_then(|id| staves.get(id));
                let Some([first, .., last] | [first @ last]) = own.map(Vec::as_slice) else {
                    continue;
                };
                for &(_, group) in &open {
                    if groups[group].last == StaffId::from(0) {
                        groups[group].first = *first;
                    }
                    groups[group].last = *last;
                }
            } else if node.has_tag_name("part-group") {
                let number = node.attribute("number").unwrap_or("1");
                if node.attribute("type") == Some("stop") {
                    open.retain(|&(name, _)| name != number);
                    continue;
                }
                open.push((number, groups.len()));
                let name = |name| name_text(child_text(node, name).unwrap_or_default());
                groups.push(StaffGroup {
                    id: self.document.ids.next(),
                    first: StaffId::from(0),
                    last: StaffId::from(0),
                    symbol: match child_text(node, "group-symbol") {
                        Some("brace") => GroupSymbol::Brace,
                        Some("bracket") => GroupSymbol::Bracket,
                        Some("square" | "line") => GroupSymbol::Square,
                        _ => GroupSymbol::None,
                    },
                    joined_barlines: child_text(node, "group-barline") == Some("yes"),
                    name: name("group-name"),
                    short_name: name("group-abbreviation"),
                    measures: None,
                });
            }
        }
        groups.retain(|group| group.last != StaffId::from(0));
        // Outer groups come first, and an instrument's own brace is innermost.
        groups.append(&mut self.piece.groups);
        self.piece.groups = groups;
    }

    fn system_break(&mut self, measure: usize, start: SystemStart) {
        if self.options.keep_breaks
            && measure > 0
            && let Some(measure) = self.piece.measures.get(measure)
        {
            let settings: &mut SystemSettings = self.layout.systems.entry(measure.id).or_default();
            settings.start = start;
        }
    }
}

/// What the part list says about a part.
fn definition<'a, 'input>(root: Node<'a, 'input>, id: &str) -> Option<Node<'a, 'input>> {
    let mut parts = child(root, "part-list")?.children();
    parts.find(|node| node.has_tag_name("score-part") && node.attribute("id") == Some(id))
}

/// The drums that a part names, as MIDI keys. The file counts them from 1.
fn drums<'a>(definition: Option<Node<'a, '_>>) -> BTreeMap<&'a str, u8> {
    let own = definition.into_iter().flat_map(|node| node.children());
    own.filter(|node| node.has_tag_name("midi-instrument"))
        .filter_map(|node| {
            let key: u8 = child_number(node, "midi-unpitched")?;
            Some((node.attribute("id")?, key.checked_sub(1)?.min(127)))
        })
        .collect()
}

fn name_text(text: &str) -> Text {
    if text.is_empty() {
        Text::default()
    } else {
        Text::plain(text)
    }
}

/// Fills in what is still missing from the texts on the first page.
fn credits(root: Node<'_, '_>, info: &mut PieceInfo) {
    let mut fill = |kind: &str, text: &str| {
        let field = match kind {
            "title" => &mut info.title,
            "subtitle" => &mut info.subtitle,
            "composer" => &mut info.composer,
            "lyricist" => &mut info.lyricist,
            "rights" => &mut info.copyright,
            _ => return,
        };
        if field.is_empty() {
            text.clone_into(field);
        }
    };
    let on_first_page = |node: &Node<'_, '_>| {
        node.has_tag_name("credit") && matches!(node.attribute("page"), None | Some("1"))
    };
    for credit in root.children().filter(on_first_page) {
        let words = |node: &Node<'_, '_>| node.has_tag_name("credit-words");
        let Some(first) = credit.children().find(words) else {
            continue;
        };
        let text: String = credit
            .children()
            .filter(words)
            .filter_map(|node| node.text())
            .collect();
        let lines: Vec<&str> = text.split_whitespace().collect();
        let text = lines.join(" ");
        let kind = child_text(credit, "credit-type").unwrap_or_else(|| {
            let place = ["justify", "halign"]
                .iter()
                .find_map(|&name| first.attribute(name));
            match (place, first.attribute("valign")) {
                (Some("center"), Some("bottom")) => "rights",
                (Some("center"), _) => "title",
                (Some("right"), Some("top" | "bottom")) => "composer",
                _ => "",
            }
        });
        fill(kind, &text);
    }
}

fn first_clef(part: Node<'_, '_>, staff: usize) -> Clef {
    first_attributes(part, "clef", staff)
        .find_map(read_clef)
        .unwrap_or(Clef::TREBLE)
}

/// What a part says about a staff before any music, which is what the staff
/// starts with.
fn first_attributes<'a, 'i>(
    part: Node<'a, 'i>,
    name: &'static str,
    staff: usize,
) -> impl Iterator<Item = Node<'a, 'i>> {
    let first = part.children().find(|node| node.has_tag_name("measure"));
    first
        .into_iter()
        .flat_map(|measure| measure.children().filter(Node::is_element))
        .take_while(|node| !node.has_tag_name("note"))
        .filter(|node| node.has_tag_name("attributes"))
        .flat_map(|attributes| attributes.children())
        .filter(move |node| node.has_tag_name(name) && staff_number(*node) == staff)
}

/// Reads the size and the lines of a staff. Returns whether that is all there is.
fn read_staff_details(node: Node<'_, '_>, attributes: &mut StaffAttributes) -> bool {
    let mut is_all = node.attribute("print-object") != Some("no");
    for item in node.children().filter(Node::is_element) {
        let text = item.text().unwrap_or_default().trim();
        match item.tag_name().name() {
            "staff-lines" => {
                if let Ok(lines) = text.parse::<u8>() {
                    attributes.lines = lines.min(20);
                }
            }
            "staff-size" => {
                if let Some(size) = text.parse::<f32>().ok().filter(|size| *size > 0.0) {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "the size is between the limits"
                    )]
                    let size = size.round().clamp(10.0, 400.0) as u16;
                    attributes.size = size;
                }
            }
            _ => is_all = false,
        }
    }
    is_all
}

/// The staff that a clef, key or time is for, from its `number`.
fn staff_number(node: Node<'_, '_>) -> usize {
    node.attribute("number")
        .and_then(|number| number.parse().ok())
        .unwrap_or(1)
}

fn read_clef(node: Node<'_, '_>) -> Option<Clef> {
    let (sign, usual_line) = match child_text(node, "sign")? {
        "G" => (ClefSign::G, 2),
        "F" => (ClefSign::F, 4),
        "C" => (ClefSign::C, 3),
        "percussion" => (ClefSign::Percussion, 3),
        "TAB" => (ClefSign::Tab, 3),
        _ => return None,
    };
    Some(Clef {
        sign,
        line: child_number(node, "line").unwrap_or(usual_line),
        octave: child_number(node, "clef-octave-change").unwrap_or(0),
    })
}

#[cfg(test)]
mod tests;

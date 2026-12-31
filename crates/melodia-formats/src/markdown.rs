//! Writes a text file with the titles and lyrics of a piece, and links to
//! pictures of its music.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use melodia_model::{Fraction, LyricConnection, LyricLine, Piece, StaffId, timed};

/// Headings, in the reader's language.
#[derive(Clone, Debug)]
pub struct MarkdownWords {
    /// "Lyrics".
    pub lyrics: String,
    /// "Verse", before a number.
    pub verse: String,
    /// "Chorus", before a number.
    pub chorus: String,
    /// "Section", before a number.
    pub section: String,
}

/// Writes Markdown. Each picture is the name of a file beside it and what it
/// shows. Without a piece, it is only the pictures.
#[must_use]
pub fn write_markdown(
    piece: Option<&Piece>,
    pictures: &[(String, String)],
    words: &MarkdownWords,
) -> String {
    let mut blocks = Vec::new();
    let info = piece.map(|piece| &piece.info);
    if let Some(info) = info {
        let mut add = |start: &str, text: &str, end: &str| {
            let text = plain(text);
            if !text.is_empty() {
                blocks.push(format!("{start}{text}{end}"));
            }
        };
        add("# ", &info.title, "");
        add("*", &info.subtitle, "*");
        for name in [&info.lyricist, &info.composer, &info.arranger] {
            add("", name, "");
        }
    }
    for (name, shows) in pictures {
        blocks.push(format!("![{}]({})", plain(shows), address(name)));
    }
    if let Some(piece) = piece {
        lyrics(piece, words, &mut blocks);
        let copyright = plain(&piece.info.copyright);
        if !copyright.is_empty() {
            blocks.push(copyright);
        }
    }
    blocks.join("\n\n") + "\n"
}

fn lyrics(piece: &Piece, words: &MarkdownWords, blocks: &mut Vec<String>) {
    let mut lines: BTreeMap<LyricLine, Vec<(StaffId, String)>> = BTreeMap::new();
    for staff in &piece.staves {
        for (line, text) in sung(piece, staff.id) {
            let texts = lines.entry(line).or_default();
            // Choirs often sing the same words in every voice.
            if texts
                .iter()
                .all(|(_, other)| letters(other) != letters(&text))
            {
                texts.push((staff.id, text));
            }
        }
    }
    if lines.is_empty() {
        return;
    }
    blocks.push(format!("## {}", plain(&words.lyrics)));
    let is_one = lines.len() == 1;
    for (line, texts) in lines {
        if !is_one {
            let (word, number) = match line {
                LyricLine::Verse(number) => (&words.verse, number),
                LyricLine::Chorus(number) => (&words.chorus, number),
                LyricLine::Section(number) => (&words.section, number),
            };
            blocks.push(format!("### {} {number}", plain(word)));
        }
        let several = texts.len() > 1;
        for (staff, text) in texts {
            let name = plain(&voice(piece, staff));
            let text = plain(&text);
            blocks.push(if several && !name.is_empty() {
                format!("**{name}:** {text}")
            } else {
                text
            });
        }
    }
}

/// What is sung on a staff, line by line, with the syllables put together.
fn sung(piece: &Piece, staff: StaffId) -> BTreeMap<LyricLine, String> {
    let mut lines = BTreeMap::<LyricLine, String>::new();
    for measure in &piece.measures {
        let Some(music) = measure.music.get(&staff) else {
            continue;
        };
        let mut syllables: Vec<(Fraction, LyricLine, String, LyricConnection)> = Vec::new();
        for (start, entries) in music.layers.iter().flat_map(|layer| layer.passages()) {
            for one in timed(start, entries) {
                for syllable in &one.entry.lyrics {
                    let text = syllable.text.to_plain();
                    let is_there = |(at, line, ..): &(Fraction, LyricLine, _, _)| {
                        *at == one.at && *line == syllable.line
                    };
                    // Two voices with the same words.
                    if one.entry.grace.is_none() && syllables.iter().any(is_there) {
                        continue;
                    }
                    syllables.push((one.at, syllable.line, text, syllable.connection));
                }
            }
        }
        syllables.sort_by_key(|(at, ..)| *at);
        for (_, line, text, connection) in syllables {
            let sung = lines.entry(line).or_default();
            sung.push_str(text.trim());
            if connection != LyricConnection::Hyphen && !text.trim().is_empty() {
                sung.push(' ');
            }
        }
    }
    lines.retain(|_, text| !text.trim().is_empty());
    lines
}

/// The letters of a text, to compare it with another.
fn letters(text: &str) -> String {
    let letters = text.chars().filter(|letter| letter.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

fn voice(piece: &Piece, staff: StaffId) -> String {
    let mut instruments = piece.instruments.iter();
    let instrument = instruments.find(|instrument| instrument.staves.contains(&staff));
    instrument.map_or(String::new(), |instrument| instrument.name.to_plain())
}

/// Text on one line in which nothing means anything to Markdown.
fn plain(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut safe = String::with_capacity(text.len());
    let digits = text.find(|letter: char| !letter.is_ascii_digit());
    for (at, letter) in text.char_indices() {
        // "1." starts a list, and a dash or a hash sign can start something too.
        let is_start = (at == 0 && "#+-=".contains(letter))
            || (digits == Some(at) && at > 0 && ".)".contains(letter));
        if is_start || r"\`*_[]<>&~|$".contains(letter) {
            safe.push('\\');
        }
        safe.push(letter);
    }
    safe
}

/// The name of a file as an address.
fn address(name: &str) -> String {
    let mut address = String::with_capacity(name.len());
    for letter in name.chars() {
        // Other programs find accented letters better as they are.
        if letter.is_alphanumeric() || "-_.!~".contains(letter) {
            address.push(letter);
        } else {
            for byte in letter.encode_utf8(&mut [0; 4]).bytes() {
                let _ = write!(address, "%{byte:02X}");
            }
        }
    }
    address
}

#[cfg(test)]
mod tests {
    use melodia_model::{Clef, Document, Entry, EntryId, NoteValue, Syllable, Text};

    use super::*;

    fn words() -> MarkdownWords {
        MarkdownWords {
            lyrics: "Lyrics".to_owned(),
            verse: "Verse".to_owned(),
            chorus: "Chorus".to_owned(),
            section: "Section".to_owned(),
        }
    }

    fn sing(document: &mut Document, staff: usize, syllables: &[(LyricLine, &str)]) {
        let piece = &mut document.pieces[0];
        let staff = piece.staves[staff].id;
        for (index, (line, text)) in syllables.iter().enumerate() {
            let (text, connection) = match text.strip_suffix('-') {
                Some(text) => (text, LyricConnection::Hyphen),
                None => (*text, LyricConnection::End),
            };
            let music = piece.measures[index / 4].music.entry(staff).or_default();
            let id = EntryId::from(1000 + u32::try_from(index).unwrap());
            let mut entry = Entry::rest(id, NoteValue::Quarter);
            entry.lyrics.push(Syllable {
                line: *line,
                text: Text::plain(text),
                connection,
            });
            music.layers[0].first.push(entry);
        }
    }

    #[test]
    fn titles_pictures_and_lyrics() {
        let mut document = Document::with_instrument("", &[Clef::TREBLE, Clef::BASS], 2);
        let verse = LyricLine::Verse(1);
        let song = [
            (verse, "Hal-"),
            (verse, "le-"),
            (verse, "lu-"),
            (verse, "jah!"),
            (verse, "A-"),
            (verse, "men"),
        ];
        sing(&mut document, 0, &song);
        sing(&mut document, 1, &song);
        let info = &mut document.pieces[0].info;
        info.title = "1. A *new* song".to_owned();
        info.composer = "Nobody\nat all".to_owned();
        let pictures = [("Été (1)-music-1.svg".to_owned(), "line 1".to_owned())];
        let written = write_markdown(document.pieces.first(), &pictures, &words());
        let wanted = r"# 1\. A \*new\* song

Nobody at all

![line 1](Été%20%281%29-music-1.svg)

## Lyrics

Hallelujah! Amen
";
        assert_eq!(written, wanted);
        let only = write_markdown(None, &pictures, &words());
        assert_eq!(only, "![line 1](Été%20%281%29-music-1.svg)\n");
    }

    #[test]
    fn verses_and_voices_are_told_apart() {
        let mut document = Document::with_instrument("Duet", &[Clef::TREBLE, Clef::BASS], 1);
        let (verse, chorus) = (LyricLine::Verse(2), LyricLine::Chorus(1));
        sing(&mut document, 0, &[(verse, "You"), (chorus, "la")]);
        sing(&mut document, 1, &[(verse, "Me")]);
        let written = write_markdown(document.pieces.first(), &[], &words());
        let wanted =
            "## Lyrics\n\n### Verse 2\n\n**Duet:** You\n\n**Duet:** Me\n\n### Chorus 1\n\nla\n";
        assert_eq!(written, wanted);
    }
}

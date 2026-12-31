//! Standard MIDI files, as bytes.

use std::fmt;

/// The largest number that MIDI files write with a variable length.
const MOST: u32 = 0x0fff_ffff;

/// Everything in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct File {
    /// Ticks in a quarter note.
    pub(crate) resolution: u32,
    /// Whether ticks count time and not beats, as with film. The quarter note is
    /// then half a second.
    pub(crate) is_timed: bool,
    /// Whether some of the file is missing or makes no sense.
    pub(crate) is_damaged: bool,
    pub(crate) tracks: Vec<Track>,
}

pub(crate) type Track = Vec<(u64, Message)>;

/// What Melodia understands of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Message {
    /// A key goes down, or up with a velocity of 0.
    Key {
        channel: u8,
        key: u8,
        velocity: u8,
    },
    Controller {
        channel: u8,
        number: u8,
        value: u8,
    },
    Program {
        channel: u8,
        program: u8,
    },
    /// The name of the track, or of the piece in the first one.
    Name(String),
    Lyric(String),
    /// Which of several MIDI outputs the track is for, with 16 channels each.
    Port(u8),
    /// Microseconds in a quarter note.
    Tempo(u32),
    /// The numbers of a time signature. The lower one is a power of 2.
    Time(u8, u8),
    /// Sharps, or flats when negative, and whether it is minor.
    Signature(i8, bool),
    /// The track ends. A track that was read always has this last.
    End,
}

/// Why a file could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiError {
    /// It is no MIDI file.
    NotMidi,
    /// It ends too early or makes no sense.
    Damaged,
    /// It has no notes.
    Empty,
}

impl fmt::Display for MidiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotMidi => "it is not a MIDI file",
            Self::Damaged => "the MIDI file is damaged",
            Self::Empty => "the MIDI file has no notes",
        })
    }
}

impl std::error::Error for MidiError {}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], MidiError> {
        let (taken, rest) = self.0.split_at_checked(count).ok_or(MidiError::Damaged)?;
        self.0 = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, MidiError> {
        Ok(self.take(1)?[0])
    }

    /// A number in this many bytes.
    fn number(&mut self, count: usize) -> Result<u32, MidiError> {
        let bytes = self.take(count)?.iter();
        Ok(bytes.fold(0, |number, byte| number << 8 | u32::from(*byte)))
    }

    /// A number with seven bits in each byte.
    fn variable(&mut self) -> Result<u32, MidiError> {
        let mut number = 0;
        for _ in 0..4 {
            let byte = self.byte()?;
            number = number << 7 | u32::from(byte & 0x7f);
            if byte < 0x80 {
                return Ok(number);
            }
        }
        Err(MidiError::Damaged)
    }

    /// The next chunk, with its name and whether it is whole. A last one that is
    /// cut off is taken as far as it goes.
    fn chunk(&mut self) -> Result<(&'a [u8], Bytes<'a>, bool), MidiError> {
        let name = self.take(4)?;
        let length = usize::try_from(self.number(4)?).unwrap_or(usize::MAX);
        let is_whole = length <= self.0.len();
        let content = self.take(length.min(self.0.len()))?;
        Ok((name, Bytes(content), is_whole))
    }
}

impl File {
    pub(crate) fn read(contents: &[u8]) -> Result<Self, MidiError> {
        // Some files are wrapped in another format, with a header before it.
        let start = if contents.starts_with(b"RIFF") {
            let mut windows = contents.windows(4);
            windows.position(|name| name == b"MThd")
        } else {
            contents.starts_with(b"MThd").then_some(0)
        };
        let mut bytes = Bytes(&contents[start.ok_or(MidiError::NotMidi)?..]);
        let (_, mut header, _) = bytes.chunk()?;
        let _format = header.number(2)?;
        let count = usize::try_from(header.number(2)?).unwrap_or(0);
        let division = header.number(2)?;
        let is_timed = division & 0x8000 != 0;
        // Ticks in a quarter note, and what to multiply all times with for that.
        let (resolution, (many, few)) = if is_timed {
            // Frames in a second, as a negative number, and ticks in a frame. Half
            // of an odd number would not be whole, so the ticks are halved.
            match (256 - (division >> 8), division & 0xff) {
                // This stands for the 29.97 frames of television.
                (29, ticks) => (30 * ticks, (2002, 1000)),
                (frames, ticks) => (frames * ticks, (2, 1)),
            }
        } else {
            (division, (1, 1))
        };
        if resolution == 0 {
            return Err(MidiError::Damaged);
        }
        let mut tracks = Vec::new();
        let mut is_damaged = false;
        while !bytes.0.is_empty() {
            // Some files have something else at their end.
            let Ok((name, content, is_whole)) = bytes.chunk() else {
                break;
            };
            if name == b"MTrk" {
                let (mut track, is_readable) = track(content);
                for (time, _) in &mut track {
                    *time = *time * many / few;
                }
                tracks.push(track);
                is_damaged |= !is_whole || !is_readable;
            }
        }
        is_damaged |= tracks.len() < count;
        Ok(Self {
            resolution,
            is_timed,
            is_damaged,
            tracks,
        })
    }

    pub(crate) fn write(&self) -> Vec<u8> {
        let mut bytes = b"MThd\0\0\0\x06\0\x01".to_vec();
        let short = |number: u32| u16::try_from(number).unwrap_or(u16::MAX).to_be_bytes();
        let count = u32::try_from(self.tracks.len()).unwrap_or(u32::MAX);
        bytes.extend(short(count));
        bytes.extend(short(self.resolution));
        for track in &self.tracks {
            let content = track_bytes(track);
            bytes.extend(b"MTrk");
            let length = u32::try_from(content.len()).unwrap_or(u32::MAX);
            bytes.extend(length.to_be_bytes());
            bytes.extend(content);
        }
        bytes
    }
}

/// Reads as much of a track as makes sense, and says whether that is all.
fn track(mut bytes: Bytes<'_>) -> (Track, bool) {
    let mut track = Vec::new();
    let (mut time, mut status) = (0, 0);
    let mut is_readable = true;
    while !bytes.0.is_empty() {
        let wait = bytes.variable();
        time += u64::from(wait.unwrap_or(0));
        match wait.and_then(|_| message(&mut bytes, &mut status)) {
            Ok(Some(Message::End)) => break,
            Ok(Some(message)) => track.push((time, message)),
            Ok(None) => {}
            Err(_) => {
                is_readable = false;
                break;
            }
        }
    }
    track.push((time, Message::End));
    (track, is_readable)
}

/// One message, or nothing if Melodia has no use for it. `status` says what kind
/// the last one was, because the next one may leave that out.
fn message(bytes: &mut Bytes<'_>, status: &mut u8) -> Result<Option<Message>, MidiError> {
    let first = *bytes.0.first().ok_or(MidiError::Damaged)?;
    if first >= 0x80 {
        bytes.byte()?;
        if first < 0xf0 {
            *status = first;
        }
    }
    match first {
        0xff => {
            let kind = bytes.byte()?;
            let length = usize::try_from(bytes.variable()?).unwrap_or(usize::MAX);
            let content = bytes.take(length)?;
            return Ok(meta(kind, content));
        }
        0xf0 | 0xf7 => {
            let length = usize::try_from(bytes.variable()?).unwrap_or(usize::MAX);
            bytes.take(length)?;
            return Ok(None);
        }
        // Clocks and the like, which devices send while someone plays.
        0xf8..=0xfe => return Ok(None),
        0xf1..=0xf6 => return Err(MidiError::Damaged),
        _ => {}
    }
    let channel = *status & 0x0f;
    Ok(match *status >> 4 {
        kind @ (0x8 | 0x9) => {
            let (key, velocity) = (bytes.byte()? & 0x7f, bytes.byte()? & 0x7f);
            Some(Message::Key {
                channel,
                key,
                velocity: if kind == 0x9 { velocity } else { 0 },
            })
        }
        0xb => Some(Message::Controller {
            channel,
            number: bytes.byte()? & 0x7f,
            value: bytes.byte()? & 0x7f,
        }),
        0xc => Some(Message::Program {
            channel,
            program: bytes.byte()? & 0x7f,
        }),
        0xa | 0xe => {
            bytes.take(2)?;
            None
        }
        0xd => {
            bytes.byte()?;
            None
        }
        _ => return Err(MidiError::Damaged),
    })
}

fn meta(kind: u8, content: &[u8]) -> Option<Message> {
    match (kind, content) {
        (0x03, _) => Some(Message::Name(text(content))),
        (0x05, _) => Some(Message::Lyric(text(content))),
        (0x21, [port]) => Some(Message::Port(*port)),
        (0x2f, _) => Some(Message::End),
        (0x51, [a, b, c]) => Some(Message::Tempo(u32::from_be_bytes([0, *a, *b, *c]))),
        (0x58, [count, unit, ..]) => Some(Message::Time(*count, *unit)),
        (0x59, [fifths, minor]) => Some(Message::Signature(fifths.cast_signed(), *minor == 1)),
        _ => None,
    }
}

/// Texts have no fixed encoding. Older files are mostly in the one of western
/// Windows, which is close to the first page of Unicode.
fn text(content: &[u8]) -> String {
    let text = std::str::from_utf8(content).map_or_else(
        |_| content.iter().map(|byte| char::from(*byte)).collect(),
        str::to_owned,
    );
    text.trim_matches(['\0', ' ', '\r', '\n']).to_owned()
}

fn track_bytes(track: &Track) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut last = 0;
    for (time, message) in track {
        variable(&mut bytes, time.saturating_sub(last));
        last = *time;
        let mut meta = |kind: u8, content: &[u8]| {
            bytes.extend([0xff, kind]);
            variable(&mut bytes, content.len() as u64);
            bytes.extend(content);
        };
        match message {
            Message::Name(name) => meta(0x03, name.as_bytes()),
            Message::Lyric(lyric) => meta(0x05, lyric.as_bytes()),
            Message::Port(port) => meta(0x21, &[*port]),
            Message::Tempo(tempo) => meta(0x51, &tempo.to_be_bytes()[1..]),
            // The click comes every quarter note, which has 8 of 32.
            Message::Time(count, unit) => meta(0x58, &[*count, *unit, 24, 8]),
            Message::Signature(fifths, minor) => {
                meta(0x59, &[fifths.cast_unsigned(), u8::from(*minor)]);
            }
            Message::Key {
                channel,
                key,
                velocity,
            } => {
                let kind = if *velocity > 0 { 0x90 } else { 0x80 };
                bytes.extend([kind | channel, *key, *velocity]);
            }
            Message::Controller {
                channel,
                number,
                value,
            } => bytes.extend([0xb0 | channel, *number, *value]),
            Message::Program { channel, program } => bytes.extend([0xc0 | channel, *program]),
            Message::End => meta(0x2f, &[]),
        }
    }
    if !matches!(track.last(), Some((_, Message::End))) {
        bytes.extend([0, 0xff, 0x2f, 0]);
    }
    bytes
}

fn variable(bytes: &mut Vec<u8>, number: u64) {
    let number = u32::try_from(number).unwrap_or(MOST).min(MOST);
    for shift in [21, 14, 7] {
        if number >> shift > 0 {
            bytes.push(0x80 | (number >> shift & 0x7f) as u8);
        }
    }
    bytes.push((number & 0x7f) as u8);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_come_back() {
        let track = vec![
            (0, Message::Name("Flûte".to_owned())),
            (0, Message::Tempo(500_000)),
            (0, Message::Time(6, 3)),
            (0, Message::Signature(-3, true)),
            (
                0,
                Message::Program {
                    channel: 1,
                    program: 73,
                },
            ),
            (
                0,
                Message::Key {
                    channel: 1,
                    key: 60,
                    velocity: 80,
                },
            ),
            (
                200_000,
                Message::Key {
                    channel: 1,
                    key: 60,
                    velocity: 0,
                },
            ),
            (200_100, Message::End),
        ];
        let file = File {
            resolution: 960,
            is_timed: false,
            is_damaged: false,
            tracks: vec![track, vec![(0, Message::End)]],
        };
        assert_eq!(File::read(&file.write()), Ok(file));
    }

    #[test]
    fn a_kind_can_be_left_out() {
        let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0b".to_vec();
        bytes.extend([0, 0x93, 60, 80, 0x60, 60, 0, 0, 0xff, 0x2f, 0]);
        let file = File::read(&bytes).unwrap();
        let key = |velocity| Message::Key {
            channel: 3,
            key: 60,
            velocity,
        };
        let end = |time| (time, Message::End);
        assert_eq!(file.tracks, [[(0, key(80)), (96, key(0)), end(96)]]);
        assert!(!file.is_damaged);
        // What is there before a file breaks off is kept.
        let cut = File::read(&bytes[..bytes.len() - 6]).unwrap();
        assert_eq!(cut.tracks, [[(0, key(80)), end(96)]]);
        assert!(cut.is_damaged);
    }

    #[test]
    fn times_of_film_become_quarter_notes() {
        // 29.97 frames in a second with 40 ticks each, and a note of a second.
        let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\xe3\x28MTrk\0\0\0\x0c".to_vec();
        bytes.extend([0, 0x90, 60, 80, 0x89, 0x2f, 60, 0, 0, 0xff, 0x2f, 0]);
        let file = File::read(&bytes).unwrap();
        assert!(file.is_timed);
        assert_eq!(file.resolution, 1200);
        // One tick is two here, so this is as near as it gets to two quarters.
        assert_eq!(file.tracks[0][1].0, 2400);
    }

    #[test]
    fn anything_else_is_refused() {
        assert_eq!(File::read(b"RIFF"), Err(MidiError::NotMidi));
        assert_eq!(File::read(b"MThd"), Err(MidiError::Damaged));
        assert_eq!(File::read(b""), Err(MidiError::NotMidi));
    }
}

use melodia_model::{Alteration, Duration, Entry, Fraction, Pitch, StaffMeasure, timed};
use melodia_play::perform;

use super::*;
use crate::file::Track;
use crate::write_midi;

const QUARTER: u64 = 480;

/// A track with keys from their start, their length and their number.
fn track(channel: u8, program: u8, notes: &[(u64, u64, u8)]) -> Track {
    let mut track = vec![(0, Message::Program { channel, program })];
    for &(start, length, key) in notes {
        let message = |velocity| Message::Key {
            channel,
            key,
            velocity,
        };
        track.push((start, message(80)));
        track.push((start + length, message(0)));
    }
    track.sort_by_key(|(time, message)| {
        (*time, !matches!(message, Message::Key { velocity: 0, .. }))
    });
    track
}

fn bytes(tracks: Vec<Track>) -> Vec<u8> {
    let file = File {
        resolution: 480,
        is_timed: false,
        is_damaged: false,
        tracks,
    };
    file.write()
}

fn read(bytes: &[u8], options: MidiOptions) -> Document {
    read_midi(bytes, options).unwrap().document
}

fn import(tracks: Vec<Track>) -> Document {
    read(&bytes(tracks), MidiOptions::default())
}

fn music(document: &Document, measure: usize, staff: usize) -> &StaffMeasure {
    let piece = &document.pieces[0];
    &piece.measures[measure].music[&piece.staves[staff].id]
}

fn name(pitch: Pitch) -> String {
    let sign = match pitch.alteration {
        Alteration::FLAT => "b",
        Alteration::SHARP => "#",
        _ => "",
    };
    format!("{:?}{sign}{}", pitch.step, pitch.octave)
}

/// Entries such as `C4+E4:4. r:8~`, with the number of their shape.
fn written(entries: &[Entry]) -> String {
    let entry = |entry: &Entry| {
        let notes: Vec<String> = entry.notes.iter().map(|note| name(note.pitch)).collect();
        let notes = if notes.is_empty() {
            "r".to_owned()
        } else {
            notes.join("+")
        };
        let Duration { value, dots } = entry.duration;
        let shape = Fraction::WHOLE / value.length();
        let tie = if entry.notes.iter().any(|note| note.tie.is_some()) {
            "~"
        } else {
            ""
        };
        let start = if entry.tuplets.is_empty() { "" } else { "3" };
        format!(
            "{start}{notes}:{}{}{tie}",
            shape.numerator(),
            ".".repeat(dots.into())
        )
    };
    entries.iter().map(entry).collect::<Vec<_>>().join(" ")
}

fn first(document: &Document, measure: usize) -> String {
    written(&music(document, measure, 0).layers[0].first)
}

#[test]
fn inexact_playing_becomes_plain_notes() {
    let document = import(vec![track(
        0,
        40,
        &[
            (7, 400, 60),
            (473, 230, 62),
            (729, 200, 64),
            (965, 900, 65),
            (1915, 1880, 67),
        ],
    )]);
    assert_eq!(first(&document, 0), "C4:4 D4:8 E4:8 F4:2");
    assert_eq!(first(&document, 1), "G4:1");
    assert_eq!(document.pieces[0].measures.len(), 2);
}

#[test]
fn triplets_are_found() {
    let document = import(vec![track(
        0,
        40,
        &[
            (0, 150, 60),
            (165, 150, 62),
            (318, 150, 64),
            (480, 310, 65),
            (800, 150, 67),
            (960, 310, 69),
            (1280, 310, 71),
            (1600, 310, 72),
        ],
    )]);
    let expected = "3C4:8 D4:8 E4:8 3F4:4 G4:8 3A4:4 B4:4 C5:4";
    assert_eq!(first(&document, 0), expected);
}

#[test]
fn long_notes_are_tied_and_gaps_are_rests() {
    let document = import(vec![track(
        0,
        40,
        &[(480, 480, 60), (1680, 720, 62), (2880, 960, 64)],
    )]);
    assert_eq!(first(&document, 0), "r:4 C4:4 r:4 r:8 D4:8~");
    assert_eq!(first(&document, 1), "D4:4 r:4 E4:2");
}

#[test]
fn two_voices_and_two_hands() {
    let document = import(vec![track(
        0,
        0,
        &[
            (0, 1900, 72),
            (0, 470, 64),
            (480, 470, 65),
            (960, 940, 67),
            (0, 1900, 36),
            (0, 1900, 43),
        ],
    )]);
    let right = music(&document, 0, 0);
    assert_eq!(written(&right.layers[0].first), "C5:1");
    assert_eq!(
        written(&right.layers[0].second[0].entries),
        "E4:4 F4:4 G4:2"
    );
    assert_eq!(written(&music(&document, 0, 1).layers[0].first), "C2+G2:1");
    assert_eq!(document.pieces[0].instruments.len(), 1);
}

#[test]
fn a_pickup_and_the_signs_are_read() {
    let signs = vec![
        (0, Message::Name("Song".to_owned())),
        (0, Message::Tempo(400_000)),
        (0, Message::Time(1, 2)),
        (0, Message::Signature(-2, false)),
        (QUARTER, Message::Time(3, 2)),
    ];
    let melody = track(3, 73, &[(0, 470, 65), (480, 1430, 70), (1920, 1430, 63)]);
    let document = import(vec![signs, melody]);
    let piece = &document.pieces[0];
    assert_eq!(piece.info.title, "Song");
    assert_eq!(piece.measures[0].length, Some(Fraction::QUARTER));
    assert_eq!(piece.measure_numbers(), [None, Some(1), Some(2)]);
    assert_eq!(piece.measures[1].time, None);
    assert_eq!(first(&document, 1), "Bb4:2.");
    assert_eq!(first(&document, 2), "Eb4:2.");
    let melodia_model::ExpressionKind::Tempo(tempo) = &piece.measures[0].expressions[0].kind else {
        panic!("a tempo");
    };
    let metronome = tempo.metronome.unwrap();
    assert_eq!(metronome.millibeats_per_minute, 150_000);
}

#[test]
fn drums_keep_their_sounds() {
    let document = import(vec![track(
        9,
        0,
        &[(0, 20, 36), (0, 20, 42), (240, 20, 42), (480, 20, 38)],
    )]);
    let piece = &document.pieces[0];
    assert_eq!(piece.instruments[0].sound, Sound::Percussion);
    let entries = &music(&document, 0, 0).layers[0].first;
    let drums: Vec<Vec<_>> = entries
        .iter()
        .map(|entry| entry.notes.iter().map(|note| note.drum).collect())
        .collect();
    assert_eq!(
        drums[..3],
        [vec![Some(36), Some(42)], vec![Some(42)], vec![Some(38)]]
    );
}

#[test]
fn a_likely_key_is_chosen() {
    let scale = [62, 64, 66, 67, 69, 71, 73, 74];
    let notes: Vec<_> = (0..)
        .zip(scale)
        .map(|(index, key)| (index * QUARTER, 470, key))
        .collect();
    let document = import(vec![track(0, 40, &notes)]);
    let staff = document.pieces[0].staves[0].id;
    assert_eq!(document.pieces[0].key_at(staff, 0).fifths, 2);
}

#[test]
fn a_written_file_reads_the_same() {
    let before = import(vec![
        track(
            0,
            0,
            &[
                (0, 940, 60),
                (0, 940, 64),
                (960, 300, 67),
                (1280, 150, 65),
                (1440, 470, 64),
            ],
        ),
        track(0, 0, &[(0, 1900, 48)]),
        track(1, 40, &[(480, 470, 72), (960, 940, 74)]),
    ]);
    let rendition = perform(&before.pieces[0], |_| true);
    let bytes = write_midi(&before.pieces[0], &rendition);
    let after = read(&bytes, MidiOptions::default());
    assert_eq!(after.pieces[0].instruments.len(), 2);
    for staff in 0..3 {
        let layer = |document| written(&music(document, 0, staff).layers[0].first);
        assert_eq!(layer(&after), layer(&before));
    }
}

/// The first measure of a melody, with any other voice after a bar.
fn voices(notes: &[(u64, u64, u8)], options: MidiOptions) -> String {
    let document = read(&bytes(vec![track(0, 40, notes)]), options);
    let layer = &music(&document, 0, 0).layers[0];
    let second = layer.second.iter();
    let second = second.map(|passage| format!(" | {}", written(&passage.entries)));
    written(&layer.first) + &second.collect::<String>()
}

#[test]
fn exact_notes_stay_as_they_are() {
    let usual = MidiOptions::default();
    // Another voice moves shortly before a note ends.
    let held = [(0, 480, 64), (0, 360, 72), (360, 120, 74), (480, 1440, 64)];
    assert_eq!(voices(&held, usual), "C5:8. D5:16 E4:4~ E4:2 | E4:4");
    let eighths = MidiOptions {
        smallest: NoteValue::Eighth,
        ..usual
    };
    let held = [(0, 480, 64), (0, 240, 72), (240, 240, 74), (480, 1440, 64)];
    assert_eq!(voices(&held, eighths), "C5:8 D5:8 E4:4~ E4:2 | E4:4");
    // The rests between eighths.
    let short = [(0, 240, 64), (480, 240, 65), (960, 960, 67)];
    assert_eq!(voices(&short, usual), "E4:8 r:8 F4:8 r:8 G4:2");
}

#[test]
fn played_voices_and_rests_are_heard() {
    let usual = MidiOptions::default();
    let held = [(3, 460, 64), (0, 350, 72), (366, 100, 74), (485, 1400, 64)];
    assert_eq!(voices(&held, usual), "C5:8. D5:16 E4:4~ E4:2 | E4:4");
    let short = [(3, 225, 64), (486, 222, 65), (955, 940, 67)];
    assert_eq!(voices(&short, usual), "E4:8 r:8 F4:8 r:8 G4:2");
    // Legato, and a chord whose fingers come up one after the other.
    let legato = [(0, 505, 60), (478, 260, 62), (724, 270, 64), (961, 900, 65)];
    assert_eq!(voices(&legato, usual), "C4:4 D4:8 E4:8 F4:2");
    let chord = [(0, 410, 60), (4, 450, 64), (2, 470, 67), (482, 1400, 65)];
    assert_eq!(voices(&chord, usual), "C4+E4+G4:4 F4:4~ F4:2");
}

#[test]
fn late_signs_belong_to_their_barline() {
    let signs = vec![
        (0, Message::Time(4, 2)),
        (0, Message::Tempo(500_000)),
        (10, Message::Tempo(1_000_000)),
        (1921, Message::Time(3, 2)),
        (2880, Message::Tempo(400_000)),
    ];
    let document = import(vec![
        signs,
        track(0, 40, &[(0, 1920, 60), (1920, 1440, 62)]),
    ]);
    let piece = &document.pieces[0];
    assert_eq!(piece.measures.len(), 2);
    assert!(piece.measures[1].time.is_some());
    let tempo = |measure: usize| {
        let all = &piece.measures[measure].expressions;
        let melodia_model::ExpressionKind::Tempo(tempo) = &all[0].kind else {
            panic!("a tempo");
        };
        assert_eq!(all.len(), 1);
        (all[0].at, tempo.metronome.unwrap().millibeats_per_minute)
    };
    assert_eq!(tempo(0), (Fraction::ZERO, 60_000));
    // It is written where it starts, also in the middle of the last measure.
    assert_eq!(tempo(1), (Fraction::new(1, 2), 150_000));
}

#[test]
fn only_hands_share_an_instrument() {
    let named = |name: &str, program, key| {
        let mut track = track(0, program, &[(0, 1920, key)]);
        track.insert(0, (0, Message::Name(name.to_owned())));
        track
    };
    let count = |names: [&str; 2], program| {
        let tracks = vec![named(names[0], program, 72), named(names[1], program, 48)];
        import(tracks).pieces[0].instruments.len()
    };
    assert_eq!(count(["Soprano", "Tenor"], 0), 2);
    assert_eq!(count(["Piano, right hand", "Piano, left hand"], 0), 1);
    assert_eq!(count(["Celesta", "Celesta"], 8), 1);
    assert_eq!(count(["Marimba", "Marimba"], 12), 1);
}

#[test]
fn settings_count_from_the_first_note() {
    let mut melody = track(0, 40, &[(480, 480, 60)]);
    let volume = |value| Message::Controller {
        channel: 0,
        number: 7,
        value,
    };
    melody.insert(0, (0, volume(0)));
    melody.insert(1, (0, volume(127)));
    melody.push((1000, volume(0)));
    let document = import(vec![melody.clone()]);
    assert_eq!(document.pieces[0].instruments[0].mix.volume, 100);
    // Nothing starts silent.
    melody.remove(1);
    let document = import(vec![melody]);
    assert_eq!(document.pieces[0].instruments[0].mix.volume, 80);
}

#[test]
fn held_keys_end_with_the_track() {
    let mut melody = track(0, 40, &[(0, 1920, 60)]);
    let key = Message::Key {
        channel: 0,
        key: 62,
        velocity: 80,
    };
    melody.push((1920, key));
    melody.push((3840, Message::End));
    assert_eq!(first(&import(vec![melody.clone()]), 1), "D4:1");
    melody.pop();
    assert_eq!(first(&import(vec![melody]), 1), "D4:4 r:4 r:2");
}

#[test]
fn staves_with_the_same_key_have_channels_of_their_own() {
    let hands = |low| {
        vec![
            track(0, 0, &[(0, 1920, 60), (0, 1920, 76)]),
            track(0, 0, &[(0, 480, low), (480, 1440, 40)]),
        ]
    };
    let channels = |low| {
        let document = import(hands(low));
        let piece = &document.pieces[0];
        assert_eq!((piece.instruments.len(), piece.staves.len()), (1, 2));
        let file = File::read(&write_midi(piece, &perform(piece, |_| true))).unwrap();
        let channels = file.tracks.iter().flatten();
        let channels = channels.filter_map(|(_, message)| match message {
            Message::Program { channel, .. } => Some(*channel),
            _ => None,
        });
        channels.collect::<Vec<_>>()
    };
    assert_eq!(channels(48), [0, 0]);
    assert_eq!(channels(60), [0, 1]);
}

#[test]
fn missing_music_is_told() {
    let bytes = bytes(vec![track(0, 40, &[(0, 480, 60), (480, 480, 62)])]);
    let options = MidiOptions::default();
    assert!(!read_midi(&bytes, options).unwrap().is_damaged);
    let cut = read_midi(&bytes[..bytes.len() - 8], options).unwrap();
    assert!(cut.is_damaged);
}

#[test]
fn every_measure_is_full() {
    // Numbers that look random and are the same in every run.
    let mut dice = 1_u32;
    let mut roll = |sides: u32| {
        dice ^= dice << 13;
        dice ^= dice >> 17;
        dice ^= dice << 5;
        dice % sides
    };
    for smallest in [NoteValue::Eighth, NoteValue::N16th, NoteValue::N32nd] {
        for (count, unit) in [(4, 2), (6, 3), (5, 3), (7, 4), (3, 1)] {
            let mut notes = Vec::new();
            let mut at = 0;
            for _ in 0..200 {
                at += u64::from(roll(600));
                let key = u8::try_from(40 + roll(50)).unwrap();
                notes.push((at, u64::from(20 + roll(900)), key));
            }
            let signs = vec![(0, Message::Time(count, unit)), (3333, Message::Time(4, 2))];
            let bytes = bytes(vec![signs, track(0, 0, &notes)]);
            let options = MidiOptions {
                smallest,
                ..MidiOptions::default()
            };
            let document = read(&bytes, options);
            let piece = &document.pieces[0];
            for (index, measure) in piece.measures.iter().enumerate() {
                let length = piece.measure_length(index);
                for layer in measure.music.values().map(|music| &music.layers[0]) {
                    let end = |start, entries| {
                        let last = timed(start, entries)
                            .last()
                            .map(|last| last.at + last.length);
                        last.unwrap()
                    };
                    assert_eq!(end(Fraction::ZERO, &layer.first), length);
                    for passage in &layer.second {
                        let last = end(passage.at, &passage.entries);
                        assert!(
                            last <= length,
                            "{index} {} {last} {length} {}",
                            passage.at,
                            written(&passage.entries)
                        );
                    }
                }
            }
        }
    }
}

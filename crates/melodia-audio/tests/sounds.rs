//! Plays short performances with the sounds that come with Melodia.

#![expect(clippy::unwrap_used, reason = "a failure here fails the test")]

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use melodia_audio::{BankError, Renderer, SoundBank};
use melodia_play::{Level, Note, Part, Performance, Sound, Volume};

const RATE: u32 = 48_000;

fn bank() -> SoundBank {
    static FILE: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/sounds");
        std::fs::read(format!("{folder}/MuseScore_General_Lite.sf3")).unwrap()
    });
    SoundBank::new(FILE.as_slice()).unwrap()
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn note(part: usize, key: u8, start: u64, end: u64) -> Note {
    Note {
        part,
        start: ms(start),
        end: ms(end),
        key,
        velocity: 90,
    }
}

/// Both sides mixed, from the start until all is silent or `length` is over.
fn render(sounds: &[Sound], notes: Vec<Note>, volumes: Vec<Volume>, length: u64) -> Vec<f32> {
    let parts = sounds.iter().map(|&sound| Part { sound }).collect();
    let performance = Arc::new(Performance::new(parts, notes, volumes));
    let mut renderer = Renderer::new(&mut bank(), performance, RATE).unwrap();
    let frames = usize::try_from(length).unwrap() * RATE as usize / 1000;
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    // In uneven stretches, as a sound card may ask for them.
    for (left, right) in left.chunks_mut(441).zip(right.chunks_mut(441)) {
        renderer.render(left, right);
    }
    left.iter().zip(right).map(|(l, r)| (l + r) / 2.0).collect()
}

/// The part of the sound between two moments.
fn between(sound: &[f32], start: usize, end: usize) -> &[f32] {
    &sound[start * RATE as usize / 1000..end * RATE as usize / 1000]
}

fn loudness(sound: &[f32]) -> f32 {
    let frames = f32::from(u16::try_from(sound.len()).unwrap());
    (sound.iter().map(|value| value * value).sum::<f32>() / frames).sqrt()
}

/// How strongly a frequency sounds, by the Goertzel algorithm.
fn strength(sound: &[f32], frequency: f32) -> f32 {
    let turn = std::f32::consts::TAU * frequency / 48_000.0;
    let (mut last, mut before) = (0.0_f32, 0.0_f32);
    for value in sound {
        (last, before) = (value + 2.0 * turn.cos() * last - before, last);
    }
    (last * last + before * before - 2.0 * turn.cos() * last * before).sqrt()
}

#[test]
fn every_general_midi_sound_is_there() {
    let bank = bank();
    for program in 0..128 {
        assert!(bank.has(Sound::instrument(program)), "{program}");
    }
    assert!(bank.has(Sound::drums(0)) && bank.has(Sound::drums(48)));
}

#[test]
fn notes_sound_in_tune_and_on_time() {
    let sounds = [
        Sound::PIANO,
        Sound::instrument(40),
        Sound::instrument(56),
        Sound::instrument(73),
    ];
    for sound in sounds {
        let played = render(&[sound], vec![note(0, 69, 200, 900)], vec![], 1000);
        assert!(loudness(between(&played, 0, 199)) < 1e-6, "{sound:?}");
        let heard = between(&played, 400, 800);
        assert!(loudness(heard) > 0.005, "{sound:?}");
        // The A above middle C, and not its neighbours.
        let a = strength(heard, 440.0);
        assert!(a > 4.0 * strength(heard, 415.3), "{sound:?}");
        assert!(a > 4.0 * strength(heard, 466.2), "{sound:?}");
    }
}

#[test]
fn a_sustained_note_keeps_sounding_and_then_ends() {
    let violin = Sound::instrument(40);
    let played = render(&[violin], vec![note(0, 67, 0, 4000)], vec![], 6000);
    let held = loudness(between(&played, 3500, 3900));
    assert!(held > 0.3 * loudness(between(&played, 500, 900)));
    assert!(loudness(between(&played, 5500, 5900)) < 0.02 * held);
}

#[test]
fn volume_changes_a_held_note() {
    let violin = Sound::instrument(40);
    let level = |time, level| Volume {
        part: 0,
        time: ms(time),
        level,
    };
    let volumes = vec![level(0, 40), level(1000, 127)];
    let played = render(&[violin], vec![note(0, 67, 0, 2000)], volumes, 2000);
    let (soft, loud) = (between(&played, 500, 900), between(&played, 1500, 1900));
    assert!(loudness(loud) > 5.0 * loudness(soft));
}

#[test]
fn a_soft_part_starts_softly() {
    let volume = |level| {
        let volume = Volume {
            part: 0,
            time: ms(0),
            level,
        };
        let played = render(
            &[Sound::drums(0)],
            vec![note(0, 38, 0, 500)],
            vec![volume],
            10,
        );
        loudness(&played)
    };
    let ratio = volume(127) / volume(40);
    assert!((9.0..11.0).contains(&ratio), "{ratio}");
}

#[test]
fn an_orchestra_has_more_parts_than_one_synthesizer() {
    // Only the last of 40 parts plays.
    let mut sounds = vec![Sound::instrument(48); 39];
    sounds.push(Sound::instrument(73));
    let played = render(&sounds, vec![note(39, 81, 0, 500)], vec![], 500);
    assert!(strength(&played, 880.0) > 4.0 * strength(&played, 830.6));
}

#[test]
fn drums_and_unusual_choices_play_something() {
    let missing = Sound {
        bank: 77,
        program: 0,
    };
    // The last key is outside a violin's range.
    for (sound, key) in [
        (Sound::drums(0), 38),
        (Sound::drums(99), 38),
        (missing, 60),
        (Sound::instrument(40), 127),
    ] {
        let played = render(&[sound], vec![note(0, key, 0, 200)], vec![], 200);
        assert!(loudness(&played) > 0.0 || key == 127, "{sound:?}");
    }
}

#[test]
fn a_full_chord_does_not_distort() {
    let notes = (30..100)
        .step_by(2)
        .map(|key| Note {
            velocity: 127,
            ..note(0, key, 0, 900)
        })
        .collect();
    let played = render(&[Sound::PIANO], notes, vec![], 1000);
    assert!(loudness(&played) > 0.1);
    assert!(played.iter().all(|value| value.abs() <= 0.98));
}

#[test]
fn a_damaged_file_is_refused() {
    assert_eq!(SoundBank::new(&b""[..]).err(), Some(BankError::Invalid));
    assert_eq!(
        SoundBank::new(&b"RIFF\0\0\0\0sfbk"[..]).err(),
        Some(BankError::Invalid)
    );
}

#[test]
fn the_mixer_changes_a_part_while_it_sounds() {
    let parts = vec![
        Part {
            sound: Sound::instrument(73),
        },
        Part {
            sound: Sound::instrument(73),
        },
    ];
    let notes = vec![note(0, 60, 0, 2000), note(1, 66, 0, 2000)];
    let performance = Arc::new(Performance::new(parts, notes, Vec::new()));
    let mut renderer = Renderer::new(&mut bank(), performance, RATE).unwrap();
    let mut render = |levels: [Level; 2]| {
        renderer.set_levels(&levels);
        let (mut left, mut right) = (vec![0.0; 24_000], vec![0.0; 24_000]);
        renderer.render(&mut left, &mut right);
        // The room rings on for a while.
        [left, right].map(|side| [261.6, 370.0].map(|note| strength(&side[12_000..], note)))
    };
    let usual = Level::default();
    let [left, right] = render([usual; 2]);
    let side = Level {
        left: 0.0,
        room: 0.0,
        ..usual
    };
    let [silent, loud] = render([side, usual]);
    assert!(silent[0] < 0.1 * left[0] && loud[0] > 0.5 * right[0]);
    assert!(silent[1] > 0.5 * left[1]);
    let [muted, _] = render([usual, Level::SILENT]);
    assert!(muted[1] < 0.1 * left[1] && muted[0] > 0.5 * left[0]);
}

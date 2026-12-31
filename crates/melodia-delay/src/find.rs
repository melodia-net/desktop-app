//! Finds a key press and the answer of the computer in a recording.

use std::f32::consts::PI;
use std::time::Duration;

/// How long the answer sounds.
const LENGTH: f32 = 0.02;
/// Its pitch rises from the first to the second, in hertz. No key or voice
/// sounds like that.
const PITCH: (f32, f32) = (1500.0, 5000.0);
/// How alike the recording and the answer must be, from 0 to 1.
const LIKENESS: f32 = 0.35;
/// A press is this many times louder than the room.
const LOUDER: f32 = 6.0;
/// The quietest press, against a full scale of 1.
const QUIETEST: f32 = 0.0005;

/// The answer: a short sound that rises.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is short"
)]
pub fn answer(rate: u32) -> Vec<f32> {
    let count = (LENGTH * rate as f32) as usize;
    (0..count)
        .map(|frame| {
            let time = frame as f32 / rate as f32;
            let rise = (PITCH.1 - PITCH.0) / LENGTH;
            let phase = 2.0 * PI * (PITCH.0 + 0.5 * rise * time) * time;
            let swell = (PI * time / LENGTH).sin();
            swell * phase.sin()
        })
        .collect()
}

/// What a recording shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finding {
    /// The time from the sound of the key to the answer.
    Delay(Duration),
    /// The answer is there, but no key before it.
    NoPress,
    /// No answer.
    NoAnswer,
}

/// Looks for a press and then the answer, from the frame `after` on. The room
/// must be quiet there.
pub fn find(recording: &[f32], rate: u32, after: usize) -> Finding {
    let Some(start) = find_answer(recording, &answer(rate), after) else {
        return Finding::NoAnswer;
    };
    let frames =
        |time: Duration| usize::try_from(time.as_micros()).unwrap_or(0) * rate as usize / 1_000_000;
    // The answer rises softly, so its first moment does not count as a press.
    let block = frames(Duration::from_millis(1)).max(1);
    let before = &recording[after..start.saturating_sub(block).max(after)];
    let levels: Vec<f32> = before.chunks_exact(block).map(level).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let room = sorted.get(sorted.len() / 4).copied().unwrap_or(0.0);
    let limit = (LOUDER * room).max(QUIETEST);
    match levels.iter().position(|level| *level > limit) {
        Some(place) => {
            let distance = u64::try_from(start - after - place * block).unwrap_or(0);
            Finding::Delay(Duration::from_micros(
                distance * 1_000_000 / u64::from(rate),
            ))
        }
        None => Finding::NoPress,
    }
}

/// The frame at which the recording is most like the answer.
fn find_answer(recording: &[f32], answer: &[f32], after: usize) -> Option<usize> {
    let power = |sound: &[f32]| sound.iter().map(|value| value * value).sum::<f32>();
    let own = power(answer);
    let recording = recording.get(after..)?;
    let (place, likeness) = recording
        .windows(answer.len())
        .map(|window| {
            let both = window.iter().zip(answer).map(|(a, b)| a * b).sum::<f32>();
            // A loudspeaker can turn the sound around.
            both.abs() / (own * power(window)).sqrt().max(1e-6)
        })
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))?;
    (likeness > LIKENESS).then_some(after + place)
}

/// The loudness of a moment, without hum and other low sounds.
#[expect(clippy::cast_precision_loss, reason = "it is short")]
fn level(sound: &[f32]) -> f32 {
    let steps = sound.array_windows().map(|[a, b]| (b - a) * (b - a));
    (steps.sum::<f32>() / sound.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// A second of a noisy room with hum, a press at 300 ms and an answer
    /// after `delay` milliseconds.
    fn record(press: f32, volume: f32, delay: usize) -> Vec<f32> {
        let mut seed = 1_u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f32::from(u16::try_from(seed >> 16).unwrap()) / 32_768.0 - 1.0
        };
        let mut sound: Vec<f32> = (0..48_000_u16)
            .map(|frame| 0.001 * noise() + 0.05 * (f32::from(frame) * 0.0065).sin())
            .collect();
        for frame in 0..960_u16 {
            let fade = (-f32::from(frame) / 200.0).exp();
            sound[14_400 + usize::from(frame)] += press * fade * noise();
        }
        for (frame, value) in answer(RATE).into_iter().enumerate() {
            sound[14_400 + delay * 48 + frame] -= volume * value;
        }
        sound
    }

    #[test]
    fn a_press_and_its_answer_are_found() {
        for delay in [12, 35, 200] {
            let Finding::Delay(found) = find(&record(0.1, 0.05, delay), RATE, 9_600) else {
                panic!("nothing found for {delay} ms");
            };
            let difference = found.as_secs_f32() * 1000.0 - f32::from(u8::try_from(delay).unwrap());
            assert!(difference.abs() < 2.0, "{delay} ms: {found:?}");
        }
    }

    #[test]
    fn missing_sounds_are_noticed() {
        assert_eq!(find(&record(0.1, 0.0, 50), RATE, 9_600), Finding::NoAnswer);
        assert_eq!(find(&record(0.0, 0.05, 50), RATE, 9_600), Finding::NoPress);
        assert_eq!(find(&[], RATE, 0), Finding::NoAnswer);
    }
}

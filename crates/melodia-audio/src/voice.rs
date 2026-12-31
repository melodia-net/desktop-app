//! One sounding string, pipe or drum: a sample with its envelopes, vibrato and
//! filter.

use crate::region::{self, Generators, Sample};

/// Frames for which a voice keeps the same pitch and filter. The volume moves
/// smoothly from one stretch to the next.
pub(crate) const STEP: usize = 32;

/// Decibels below which nothing can be heard.
const SILENCE: f32 = 96.0;
/// Above this the filter lets everything through.
const OPEN: f32 = 18_000.0;

pub(crate) struct Voice {
    pub(crate) part: usize,
    pub(crate) key: u8,
    /// Index of the region in its sound.
    pub(crate) region: usize,
    /// Striking a sound of a class ends the others, as a closed hi-hat ends an
    /// open one.
    pub(crate) exclusive: i32,
    /// Counts up with each note, to find the oldest.
    pub(crate) age: u64,
    pub(crate) reverb: f32,
    is_released: bool,

    /// Position in the sample, with 32 bits after the point.
    position: u64,
    end: usize,
    loop_start: usize,
    loop_end: usize,
    looping: Looping,
    /// Speed in samples per frame, at the pitch of the key.
    speed: f64,

    gain: [f32; 2],
    /// Volume at the end of the last stretch. Nothing before the first one.
    level: Option<f32>,
    settings: Generators,
    volume: Envelope,
    modulation: Envelope,
    vibrato: Lfo,
    lfo: Lfo,
    filter: Filter,
    frame: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Looping {
    Never,
    Always,
    UntilRelease,
}

pub(crate) struct Note {
    pub(crate) part: usize,
    pub(crate) key: u8,
    pub(crate) region: usize,
    pub(crate) age: u64,
}

impl Voice {
    /// Returns nothing if the sample is empty.
    pub(crate) fn new(
        note: &Note,
        settings: Generators,
        sample: &Sample,
        rate: f32,
    ) -> Option<Self> {
        let length = i64::try_from(sample.sound.len()).ok()?;
        let place = |from: usize, fine, coarse| {
            let offset =
                i64::from(settings.whole(fine)) + 32_768 * i64::from(settings.whole(coarse));
            let place = i64::try_from(from).map_or(length, |from| from + offset);
            usize::try_from(place.clamp(0, length)).unwrap_or(0)
        };
        let start = place(0, region::START, region::START_COARSE);
        let end = place(sample.sound.len(), region::END, region::END_COARSE);
        let loop_start = place(
            sample.loop_start,
            region::LOOP_START,
            region::LOOP_START_COARSE,
        );
        let loop_end = place(sample.loop_end, region::LOOP_END, region::LOOP_END_COARSE).min(end);
        if start >= end {
            return None;
        }
        let looping = match settings.whole(region::LOOPING) & 3 {
            _ if loop_start >= loop_end => Looping::Never,
            1 => Looping::Always,
            3 => Looping::UntilRelease,
            _ => Looping::Never,
        };

        let key = settings.get(region::FIXED_KEY);
        let root = settings.get(region::ROOT_KEY);
        let root = match (root < 0.0, sample.key) {
            (false, _) => root,
            (true, 0..=127) => sample.key.into(),
            (true, _) => 60.0,
        };
        let cents = (key - root) * settings.get(region::SCALE_TUNING)
            + settings.get(region::COARSE_TUNE) * 100.0
            + settings.get(region::FINE_TUNE)
            + f32::from(sample.correction);
        let speed = f64::from(sample.rate) / f64::from(rate) * (f64::from(cents) / 1200.0).exp2();

        // The filter takes back half of what its resonance adds.
        let attenuation = settings.get(region::ATTENUATION).max(0.0) / 10.0
            + settings.get(region::RESONANCE).clamp(0.0, 960.0) / 20.0;
        let gain = decibels(-attenuation) / 32_768.0;
        let pan = (settings.get(region::PAN) / 1000.0).clamp(-0.5, 0.5) + 0.5;
        let (right, left) = (pan * std::f32::consts::FRAC_PI_2).sin_cos();

        Some(Self {
            part: note.part,
            key: note.key,
            region: note.region,
            exclusive: settings.whole(region::EXCLUSIVE),
            age: note.age,
            reverb: (settings.get(region::REVERB) / 1000.0).clamp(0.0, 1.0),
            is_released: false,
            position: (start as u64) << 32,
            end,
            loop_start,
            loop_end,
            looping,
            speed,
            gain: [left * gain, right * gain],
            level: None,
            volume: Envelope::new(&settings, region::VOLUME_ENVELOPE, key),
            modulation: Envelope::new(&settings, region::MOD_ENVELOPE, key),
            vibrato: Lfo::new(&settings, region::VIBRATO_DELAY, region::VIBRATO_FREQUENCY),
            lfo: Lfo::new(&settings, region::MOD_LFO_DELAY, region::MOD_LFO_FREQUENCY),
            filter: Filter::default(),
            frame: 1.0 / rate,
            settings,
        })
    }

    pub(crate) fn release(&mut self) {
        self.is_released = true;
        self.volume.release();
        self.modulation.release();
        if self.looping == Looping::UntilRelease {
            self.looping = Looping::Never;
        }
    }

    /// Ends within a few hundredths of a second.
    pub(crate) fn cut(&mut self) {
        self.release();
        self.volume.released = Some((0.0, self.volume.last));
        self.volume.release_time = 0.05;
    }

    pub(crate) fn is_released(&self) -> bool {
        self.is_released
    }

    /// How loud the voice is by itself.
    pub(crate) fn loudness(&self) -> f32 {
        self.level.unwrap_or(1.0) * self.gain[0].max(self.gain[1])
    }

    /// Adds sound to both sides, for [`STEP`] frames at most. Returns whether
    /// there is more to come.
    pub(crate) fn render(
        &mut self,
        sample: &Sample,
        part_gain: [[f32; 2]; 2],
        [left, right]: [&mut [f32]; 2],
    ) -> bool {
        #[expect(clippy::cast_precision_loss, reason = "a step is short")]
        let time = left.len() as f32 * self.frame;
        let modulation = self.modulation.linear(time);
        let vibrato = self.vibrato.next(time);
        let lfo = self.lfo.next(time);
        let settings = &self.settings;

        let cents = vibrato * settings.get(region::VIBRATO_TO_PITCH)
            + lfo * settings.get(region::MOD_LFO_TO_PITCH)
            + modulation * settings.get(region::MOD_ENVELOPE_TO_PITCH);
        let speed = self.speed * (f64::from(cents) / 1200.0).exp2();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a speed is positive, and far below the limit"
        )]
        let speed = (speed * 4_294_967_296.0) as u64;

        let cutoff = settings.get(region::CUTOFF)
            + lfo * settings.get(region::MOD_LFO_TO_CUTOFF)
            + modulation * settings.get(region::MOD_ENVELOPE_TO_CUTOFF);
        self.filter
            .set(cutoff, settings.get(region::RESONANCE), self.frame);

        let level =
            self.volume.decibels(time) + lfo * settings.get(region::MOD_LFO_TO_VOLUME) / 10.0;
        let is_silent = self.volume.is_over();
        let level = if is_silent { 0.0 } else { decibels(level) };
        let from = self
            .level
            .unwrap_or(if self.volume.has_attack() { 0.0 } else { level });
        self.level = Some(level);
        let gains = [0, 1].map(|side| {
            let start = from * self.gain[side] * part_gain[side][0];
            let end = level * self.gain[side] * part_gain[side][1];
            #[expect(clippy::cast_precision_loss, reason = "a step is short")]
            let step = (end - start) / left.len() as f32;
            (start, step)
        });
        let [(mut left_gain, left_step), (mut right_gain, right_step)] = gains;

        let loop_length = self.loop_end.saturating_sub(self.loop_start);
        for (left, right) in left.iter_mut().zip(right) {
            let mut at = (self.position >> 32) as usize;
            if self.looping == Looping::Never {
                if at >= self.end {
                    return false;
                }
            } else if at >= self.loop_end {
                let back = (at - self.loop_start) / loop_length * loop_length;
                self.position -= (back as u64) << 32;
                at -= back;
            }
            let value = self.filter.next(self.interpolate(&sample.sound, at));
            left_gain += left_step;
            right_gain += right_step;
            *left += value * left_gain;
            *right += value * right_gain;
            self.position += speed;
        }
        !is_silent
    }

    /// The sound between two samples, on a smooth curve through four.
    fn interpolate(&self, sound: &[i16], at: usize) -> f32 {
        let limit = if self.looping == Looping::Never {
            self.end
        } else {
            self.loop_end
        };
        let points: [f32; 4] = if at > 0 && at + 2 < limit {
            [sound[at - 1], sound[at], sound[at + 1], sound[at + 2]].map(f32::from)
        } else {
            let get = |mut at: usize| {
                if self.looping != Looping::Never && at >= self.loop_end {
                    at = self.loop_start
                        + (at - self.loop_start) % (self.loop_end - self.loop_start);
                }
                sound
                    .get(at)
                    .filter(|_| at < self.end)
                    .map_or(0.0, |value| (*value).into())
            };
            let before = if at > 0 { get(at - 1) } else { 0.0 };
            [before, get(at), get(at + 1), get(at + 2)]
        };
        #[expect(clippy::cast_precision_loss, reason = "the part after the point")]
        let x = (self.position & 0xFFFF_FFFF) as f32 / 4_294_967_296.0;
        let [a, b, c, d] = points;
        let slope = 0.5 * (c - a);
        let bend = a - 2.5 * b + 2.0 * c - 0.5 * d;
        let twist = 0.5 * (d - a) + 1.5 * (b - c);
        ((twist * x + bend) * x + slope) * x + b
    }
}

fn decibels(decibels: f32) -> f32 {
    (decibels * (std::f32::consts::LN_10 / 20.0)).exp()
}

/// Rises, falls to a level that it keeps, and dies away when released.
struct Envelope {
    delay: f32,
    attack: f32,
    hold: f32,
    decay: f32,
    /// How far below the top it stays, in tenths of a percent for modulation
    /// and tenths of a decibel for the volume.
    sustain: f32,
    release_time: f32,
    /// Seconds since the note began.
    time: f32,
    /// Seconds since it was let go, and the level it had then.
    released: Option<(f32, f32)>,
    last: f32,
}

impl Envelope {
    fn new(settings: &Generators, first: usize, key: f32) -> Self {
        let by_key = |generator: usize| ((60.0 - key) * settings.get(generator) / 1200.0).exp2();
        // The shortest time in a file means none at all.
        let seconds = |generator| match settings.seconds(first + generator) {
            time if time <= 0.001 => 0.0,
            time => time,
        };
        Self {
            delay: seconds(0),
            attack: seconds(1),
            hold: seconds(2) * by_key(first + 6),
            decay: seconds(3) * by_key(first + 7),
            sustain: settings.get(first + 4).clamp(0.0, 1440.0),
            release_time: settings.seconds(first + 5).max(0.005),
            time: 0.0,
            released: None,
            last: 0.0,
        }
    }

    fn has_attack(&self) -> bool {
        self.delay + self.attack > 0.0
    }

    fn release(&mut self) {
        if self.released.is_none() {
            self.released = Some((0.0, self.last));
        }
    }

    /// Goes on by `time`. Gives the rise so far, or how far it fell since: from
    /// 0 to 1, and in seconds of a full fall.
    fn advance(&mut self, time: f32) -> Result<f32, f32> {
        self.time += time;
        let since = self.time - self.delay;
        if since < self.attack {
            return Ok((since / self.attack).max(0.0));
        }
        let fall = since - self.attack - self.hold;
        Err(if fall <= 0.0 {
            0.0
        } else if self.decay > 0.0 {
            fall / self.decay
        } else {
            f32::INFINITY
        })
    }

    /// From 0 to 1, for pitch and brightness.
    fn linear(&mut self, time: f32) -> f32 {
        self.last = if let Some((since, from)) = &mut self.released {
            *since += time;
            (*from - *since / self.release_time).max(0.0)
        } else {
            let sustain = 1.0 - (self.sustain / 1000.0).min(1.0);
            match self.advance(time) {
                // Fast at first, as the format asks.
                Ok(rise) => 1.0 - (1.0 - rise) * (1.0 - rise),
                Err(fall) => (1.0 - fall).max(sustain),
            }
        };
        self.last
    }

    /// The volume in decibels, which is never above 0.
    fn decibels(&mut self, time: f32) -> f32 {
        self.last = if let Some((since, from)) = &mut self.released {
            *since += time;
            *from - 100.0 * *since / self.release_time
        } else {
            let sustain = -self.sustain / 10.0;
            match self.advance(time) {
                Ok(rise) => 20.0 * rise.max(1e-5).log10(),
                Err(fall) => (-100.0 * fall).max(sustain),
            }
        };
        self.last
    }

    /// Whether the volume has died away for good.
    fn is_over(&self) -> bool {
        let is_rising = self.released.is_none() && self.time < self.delay + self.attack;
        !is_rising && self.last < -SILENCE
    }
}

/// A slow wave, for vibrato and tremolo.
struct Lfo {
    delay: f32,
    frequency: f32,
    /// In turns.
    phase: f32,
}

impl Lfo {
    fn new(settings: &Generators, delay: usize, frequency: usize) -> Self {
        Self {
            delay: settings.seconds(delay),
            frequency: 8.176 * (settings.get(frequency).clamp(-16_000.0, 4_500.0) / 1200.0).exp2(),
            phase: 0.0,
        }
    }

    /// A triangle from -1 to 1 that starts at 0.
    fn next(&mut self, time: f32) -> f32 {
        if self.delay > 0.0 {
            self.delay -= time;
            return 0.0;
        }
        self.phase = (self.phase + time * self.frequency).fract();
        1.0 - 4.0 * ((self.phase + 0.25).fract() - 0.5).abs()
    }
}

/// Takes off the high frequencies.
#[derive(Default)]
struct Filter {
    /// The cutoff in cents for which the numbers below were made.
    cutoff: Option<f32>,
    is_open: bool,
    input: [f32; 2],
    feedback: [f32; 2],
    memory: [f32; 2],
}

impl Filter {
    /// Sets the cutoff in cents above 8.176 Hz and the resonance in tenths of a
    /// decibel.
    fn set(&mut self, cutoff: f32, resonance: f32, frame: f32) {
        if self.cutoff.is_some_and(|last| (last - cutoff).abs() < 1.0) {
            return;
        }
        self.cutoff = Some(cutoff);
        let frequency = 8.176 * (cutoff.clamp(1_500.0, 13_500.0) / 1200.0).exp2();
        self.is_open = frequency >= OPEN && resonance <= 0.0;
        // A second-order low-pass filter by the bilinear transform. Without
        // resonance it is as flat as possible.
        let turn = std::f32::consts::TAU * (frequency * frame).min(0.45);
        let quality =
            decibels(resonance.clamp(0.0, 960.0) / 10.0) * std::f32::consts::FRAC_1_SQRT_2;
        let (sin, cos) = turn.sin_cos();
        let width = sin / (2.0 * quality);
        let scale = 1.0 / (1.0 + width);
        let input = 0.5 * (1.0 - cos) * scale;
        self.input = [input, 2.0 * input];
        self.feedback = [2.0 * cos * scale, (width - 1.0) * scale];
    }

    fn next(&mut self, value: f32) -> f32 {
        if self.is_open {
            return value;
        }
        let output = self.input[0] * value + self.memory[0];
        self.memory[0] = self.input[1] * value + self.feedback[0] * output + self.memory[1];
        self.memory[1] = self.input[0] * value + self.feedback[1] * output;
        output
    }
}

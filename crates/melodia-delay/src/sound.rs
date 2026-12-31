//! The loudspeaker, which answers, and the microphone, which listens.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, Device, Error, ErrorKind, FromSample, InputCallbackInfo, OutputCallbackInfo,
    Sample, SampleFormat, SizedSample, StreamConfig,
};

use crate::find::answer;

/// How loud the answer is, against a full scale of 1.
const VOLUME: f32 = 0.5;

/// Runs a function for the sample format of a device.
macro_rules! with_format {
    ($format:expr, $function:ident($($argument:expr),*)) => {
        match $format {
            SampleFormat::F64 => $function::<f64>($($argument),*),
            SampleFormat::I8 => $function::<i8>($($argument),*),
            SampleFormat::I16 => $function::<i16>($($argument),*),
            SampleFormat::I24 => $function::<cpal::I24>($($argument),*),
            SampleFormat::I32 => $function::<i32>($($argument),*),
            SampleFormat::U8 => $function::<u8>($($argument),*),
            SampleFormat::U16 => $function::<u16>($($argument),*),
            SampleFormat::U32 => $function::<u32>($($argument),*),
            _ => $function::<f32>($($argument),*),
        }
    };
}

/// Asks the loudspeaker for an answer, from any thread and without waiting.
#[derive(Clone)]
pub struct Trigger {
    start: Instant,
    /// Whether the next press gets an answer.
    armed: Arc<AtomicBool>,
    /// Microseconds from `start` to the press, or 0.
    pressed: Arc<AtomicU64>,
}

impl Trigger {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            armed: Arc::default(),
            pressed: Arc::default(),
        }
    }

    /// Makes the next press count. Those after it do not, until this is called
    /// again.
    pub fn arm(&self) {
        self.armed.store(true, Ordering::Release);
    }

    /// Returns whether the press counts.
    pub fn press(&self) -> bool {
        let counts = self.armed.swap(false, Ordering::AcqRel);
        if counts {
            self.pressed.store(self.now().max(1), Ordering::Release);
        }
        counts
    }

    fn now(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_micros()).unwrap_or(u64::MAX)
    }

    /// How long ago the press was, once for each press.
    fn take(&self) -> Option<Duration> {
        let pressed = self.pressed.swap(0, Ordering::Acquire);
        (pressed > 0).then(|| Duration::from_micros(self.now().saturating_sub(pressed)))
    }
}

/// What happened each time that the sound card asked for sound.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub frames: usize,
    /// How long the sound card says that this sound takes to be heard.
    pub delay: Duration,
    /// How long a press waited until now, if one did.
    pub waited: Option<Duration>,
    /// Whether the sound card had already played everything it had.
    pub is_late: bool,
}

/// Why a device stopped working, once it has.
type Failure = Arc<OnceLock<String>>;

fn fail(failure: &Failure, error: &Error) {
    if !matches!(
        error.kind(),
        ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged
    ) {
        let _ = failure.set(error.to_string());
    }
}

pub struct Loudspeaker {
    pub name: String,
    pub rate: u32,
    pub moments: rtrb::Consumer<Moment>,
    failure: Failure,
    _stream: cpal::Stream,
}

impl Loudspeaker {
    /// Opens the loudspeaker that the system uses. `frames` is how much sound
    /// it may keep, or nothing for the usual amount.
    pub fn open(trigger: Trigger, frames: Option<u32>) -> Result<Self, Error> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or(ErrorKind::DeviceNotAvailable)?;
        let usual = device.default_output_config()?;
        let mut config: StreamConfig = usual.into();
        config.buffer_size = frames.map_or(BufferSize::Default, BufferSize::Fixed);
        let (sender, moments) = rtrb::RingBuffer::new(10_000);
        let failure = Failure::default();
        let stream = with_format!(
            usual.sample_format(),
            speak(&device, config, trigger, sender, failure.clone())
        )?;
        stream.play()?;
        Ok(Self {
            name: name(&device),
            rate: usual.sample_rate(),
            moments,
            failure,
            _stream: stream,
        })
    }

    pub fn failure(&self) -> Option<&String> {
        self.failure.get()
    }
}

fn speak<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    trigger: Trigger,
    mut moments: rtrb::Producer<Moment>,
    failure: Failure,
) -> Result<cpal::Stream, Error> {
    let sound = answer(config.sample_rate);
    let mut at = sound.len();
    let channels = usize::from(config.channels).max(1);
    let rate = config.sample_rate;
    // When everything that the sound card has will have been played.
    let mut end: Option<Instant> = None;
    device.build_output_stream(
        config,
        move |data: &mut [T], info: &OutputCallbackInfo| {
            let now = Instant::now();
            let is_late = end.is_some_and(|end| end < now);
            let waited = trigger.take();
            if waited.is_some() {
                at = 0;
            }
            for frame in data.chunks_mut(channels) {
                let value = sound.get(at).map_or(0.0, |value| VOLUME * value);
                at = at.saturating_add(1);
                frame.fill(T::from_sample(value));
            }
            let times = info.timestamp();
            let delay = times.playback.checked_duration_since(times.callback);
            let delay = delay.unwrap_or_default();
            let frames = data.len() / channels;
            let length = Duration::from_secs(1) * u32::try_from(frames).unwrap_or(0) / rate;
            end = Some(now + delay + length);
            // When nobody reads them any more, they are not needed.
            let _ = moments.push(Moment {
                frames,
                delay,
                waited,
                is_late,
            });
        },
        move |error| fail(&failure, &error),
        None,
    )
}

pub struct Microphone {
    pub name: String,
    pub rate: u32,
    recorded: rtrb::Consumer<f32>,
    failure: Failure,
    _stream: cpal::Stream,
}

impl Microphone {
    /// Opens the microphone that the system uses.
    pub fn open() -> Result<Self, Error> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or(ErrorKind::DeviceNotAvailable)?;
        let usual = device.default_input_config()?;
        let rate = usual.sample_rate();
        // More than anyone waits between two presses would not fit, so the
        // recording is emptied while waiting.
        let (sender, recorded) = rtrb::RingBuffer::new(rate as usize * 10);
        let failure = Failure::default();
        let stream = with_format!(
            usual.sample_format(),
            listen(&device, usual.into(), sender, failure.clone())
        )?;
        stream.play()?;
        Ok(Self {
            name: name(&device),
            rate,
            recorded,
            failure,
            _stream: stream,
        })
    }

    pub fn failure(&self) -> Option<&String> {
        self.failure.get()
    }

    /// Adds what was heard since the last time.
    pub fn read(&mut self, recording: &mut Vec<f32>) {
        while let Ok(value) = self.recorded.pop() {
            recording.push(value);
        }
    }
}

fn listen<T: SizedSample>(
    device: &Device,
    config: StreamConfig,
    mut recorded: rtrb::Producer<f32>,
    failure: Failure,
) -> Result<cpal::Stream, Error>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels).max(1);
    device.build_input_stream(
        config,
        move |data: &[T], _: &InputCallbackInfo| {
            for frame in data.chunks(channels) {
                // One channel is enough. Together they could cancel out.
                let _ = recorded.push(f32::from_sample(frame[0]));
            }
        },
        move |error| fail(&failure, &error),
        None,
    )
}

fn name(device: &Device) -> String {
    let description = device.description();
    description.map_or_else(|_| "?".to_owned(), |it| it.name().to_owned())
}

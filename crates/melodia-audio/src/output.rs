use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, OutputCallbackInfo, SampleFormat, SizedSample};
use melodia_play::{Event, Level};

use crate::clock::Clock;
use crate::limiter::Limiter;
use crate::player::Player;

/// The most frames made at a time.
const FRAMES: usize = 1024;
/// More commands than anyone gives between two moments of sound. All players of
/// an orchestra can be mixed anew at once.
const COMMANDS: usize = 1024;
/// More keys than two hands press and release in that time.
const TOUCHES: usize = 256;
/// Seconds over which a replaced performance fades away.
const FADE: f32 = 0.05;
/// How long the sound may stay away after a problem.
const PATIENCE: Duration = Duration::from_millis(500);

pub(crate) enum Command {
    /// Changes what is played. The old player comes back through the bin.
    Load(Box<Player>),
    Play(Duration),
    Stop,
    /// Mixes a part of the player in another way.
    Mix(usize, Level),
}

impl Command {
    /// Whether the clock shows something else after it.
    fn moves(&self) -> bool {
        !matches!(self, Self::Mix(..))
    }
}

/// What the sound thread reports about its connection.
#[derive(Default)]
struct Health {
    lost: AtomicBool,
    /// Something went wrong, and the sound card has not asked for sound since.
    troubled: AtomicBool,
}

/// An open connection to the sound card. Closing it is dropping it.
pub(crate) struct Output {
    pub(crate) rate: u32,
    commands: rtrb::Producer<Command>,
    /// Takes what someone plays by hand straight to the sound thread.
    hands: Option<rtrb::Producer<Event>>,
    sent: u32,
    /// Players that are no longer needed. Giving their memory back takes too
    /// long for the sound thread.
    bin: rtrb::Consumer<Box<Player>>,
    health: Arc<Health>,
    /// When a problem was first noticed that is not over yet.
    troubled_since: Option<Instant>,
    _stream: cpal::Stream,
}

impl Output {
    /// Opens the sound card that the system uses.
    pub(crate) fn open(clock: &Arc<Clock>) -> Result<Self, cpal::Error> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or(ErrorKind::DeviceNotAvailable)?;
        let config = device.default_output_config()?;
        let rate = config.sample_rate();
        let (commands, incoming) = rtrb::RingBuffer::new(COMMANDS);
        let (outgoing, bin) = rtrb::RingBuffer::new(COMMANDS);
        let (hands, touched) = rtrb::RingBuffer::new(TOUCHES);
        clock.set_handled(0);
        let source = Source::new(incoming, touched, outgoing, clock.clone(), rate);
        let health = Arc::new(Health::default());
        let start = match config.sample_format() {
            SampleFormat::F64 => start::<f64>,
            SampleFormat::I8 => start::<i8>,
            SampleFormat::I16 => start::<i16>,
            SampleFormat::I24 => start::<cpal::I24>,
            SampleFormat::I32 => start::<i32>,
            SampleFormat::U8 => start::<u8>,
            SampleFormat::U16 => start::<u16>,
            SampleFormat::U32 => start::<u32>,
            _ => start::<f32>,
        };
        let stream = start(&device, config.into(), source, health.clone())?;
        stream.play()?;
        Ok(Self {
            rate,
            commands,
            hands: Some(hands),
            sent: 0,
            bin,
            health,
            troubled_since: None,
            _stream: stream,
        })
    }

    /// The way to the sound thread for someone who plays by hand.
    pub(crate) fn take_hands(&mut self) -> Option<rtrb::Producer<Event>> {
        self.hands.take()
    }

    /// Passes a command on. It is lost if the sound card has stopped asking for
    /// sound, which [`Self::is_lost`] reports.
    pub(crate) fn send(&mut self, command: Command) {
        while self.bin.pop().is_ok() {}
        let moves = command.moves();
        if self.commands.push(command).is_ok() {
            self.sent = self.sent.wrapping_add(u32::from(moves));
        } else {
            self.health.lost.store(true, Ordering::Relaxed);
        }
    }

    /// Whether the clock shows the effect of every command.
    pub(crate) fn is_up_to_date(&self, clock: &Clock) -> bool {
        clock.handled() == self.sent
    }

    /// Whether something went wrong and is not over yet.
    pub(crate) fn is_troubled(&self) -> bool {
        self.health.troubled.load(Ordering::Relaxed)
    }

    /// Whether the sound card has gone, for example because it was unplugged.
    pub(crate) fn is_lost(&mut self) -> bool {
        self.troubled_since = if self.is_troubled() {
            self.troubled_since.or_else(|| Some(Instant::now()))
        } else {
            None
        };
        let is_stuck = self
            .troubled_since
            .is_some_and(|since| since.elapsed() >= PATIENCE);
        is_stuck || self.health.lost.load(Ordering::Relaxed)
    }
}

fn start<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut source: Source,
    health: Arc<Health>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let on_error = health.clone();
    device.build_output_stream(
        config,
        move |data: &mut [T], info: &OutputCallbackInfo| {
            health.troubled.store(false, Ordering::Relaxed);
            let times = info.timestamp();
            let delay = times.playback.checked_duration_since(times.callback);
            source.fill(data, channels, delay.unwrap_or_default());
        },
        move |error| {
            match error.kind() {
                // The sound goes on after these.
                ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {}
                ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated => {
                    on_error.lost.store(true, Ordering::Relaxed);
                }
                // It often does after others too, such as a hiccup of PulseAudio
                // when it starts.
                _ => on_error.troubled.store(true, Ordering::Relaxed),
            }
        },
        None,
    )
}

fn to_u32(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

/// What the sound thread owns.
struct Source {
    commands: rtrb::Consumer<Command>,
    touched: rtrb::Consumer<Event>,
    handled: u32,
    bin: rtrb::Producer<Box<Player>>,
    clock: Arc<Clock>,
    rate: u32,
    player: Option<Box<Player>>,
    /// After the end, how long it takes until that has been heard.
    ending: Option<Duration>,
    fading: Option<Box<Player>>,
    /// Volume of the player that fades.
    fade: f32,
    limiter: Limiter,
    left: Vec<f32>,
    right: Vec<f32>,
    fading_left: Vec<f32>,
    fading_right: Vec<f32>,
}

impl Source {
    fn new(
        commands: rtrb::Consumer<Command>,
        touched: rtrb::Consumer<Event>,
        bin: rtrb::Producer<Box<Player>>,
        clock: Arc<Clock>,
        rate: u32,
    ) -> Self {
        let silence = || vec![0.0; FRAMES];
        Self {
            commands,
            touched,
            handled: 0,
            bin,
            clock,
            rate,
            player: None,
            ending: None,
            fading: None,
            fade: 0.0,
            limiter: Limiter::new(rate),
            left: silence(),
            right: silence(),
            fading_left: silence(),
            fading_right: silence(),
        }
    }

    /// Fills the sound card's memory, which is heard after `delay`.
    fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
        delay: Duration,
    ) {
        let mut changed = false;
        while let Ok(command) = self.commands.pop() {
            if command.moves() {
                self.ending = None;
                self.handled = self.handled.wrapping_add(1);
                changed = true;
            }
            self.handle(command);
        }
        // Without a player yet, the keys wait for it.
        if let Some(player) = &mut self.player {
            while let Ok(event) = self.touched.pop() {
                player.touch(event);
            }
        }
        let before = self
            .player
            .as_ref()
            .map(|player| (player.is_playing(), player.position(), player.wait()));
        for data in data.chunks_mut(FRAMES * channels) {
            let frames = data.len() / channels;
            self.render(frames);
            for (frame, data) in data.chunks_mut(channels).enumerate() {
                let (left, right) = (self.left[frame], self.right[frame]);
                match data {
                    [only] => *only = T::from_sample(0.5 * (left + right)),
                    [first, second, others @ ..] => {
                        *first = T::from_sample(left);
                        *second = T::from_sample(right);
                        others.fill(T::EQUILIBRIUM);
                    }
                    [] => {}
                }
            }
        }
        if let (Some(player), Some((was_playing, position, wait))) = (&self.player, before) {
            if was_playing {
                self.clock.set_playing(position, delay + wait);
                self.ending = (!player.is_playing()).then_some(delay);
            }
            // The clock goes on until the sound card has caught up.
            let length = Duration::from_secs(1) * to_u32(data.len() / channels) / self.rate;
            match self.ending {
                Some(ending) if ending > length => self.ending = Some(ending - length),
                _ if !player.is_playing() => {
                    self.ending = None;
                    self.clock.set_stopped(player.position());
                }
                _ => {}
            }
        }
        if changed {
            self.clock.set_handled(self.handled);
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Load(player) => {
                let old = self.player.replace(player);
                let older = std::mem::replace(&mut self.fading, old);
                self.fade = 1.0;
                self.discard(older);
            }
            Command::Play(from) => {
                if let Some(player) = &mut self.player {
                    player.play(from);
                }
            }
            Command::Stop => {
                if let Some(player) = &mut self.player {
                    player.stop();
                }
            }
            Command::Mix(part, level) => {
                if let Some(player) = &mut self.player {
                    player.mix(part, level);
                }
            }
        }
    }

    fn discard(&mut self, player: Option<Box<Player>>) {
        if let Some(player) = player {
            // There is always room, because each player comes with a command.
            let _ = self.bin.push(player);
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "sample rates are small")]
    fn render(&mut self, frames: usize) {
        let (left, right) = (&mut self.left[..frames], &mut self.right[..frames]);
        if let Some(player) = &mut self.player {
            player.render(left, right);
        } else {
            left.fill(0.0);
            right.fill(0.0);
        }
        if let Some(fading) = &mut self.fading {
            let (old_left, old_right) = (
                &mut self.fading_left[..frames],
                &mut self.fading_right[..frames],
            );
            fading.render(old_left, old_right);
            let step = 1.0 / (FADE * self.rate as f32);
            for frame in 0..frames {
                self.fade = (self.fade - step).max(0.0);
                left[frame] += old_left[frame] * self.fade;
                right[frame] += old_right[frame] * self.fade;
            }
        }
        self.limiter.apply(left, right);
        if self.fade <= 0.0 {
            let faded = self.fading.take();
            self.discard(faded);
        }
    }
}

#[cfg(test)]
mod tests {
    use melodia_play::{Note, Part, Performance, Sound};

    use super::*;
    use crate::bank::Font;
    use crate::synth::Synth;

    const RATE: u32 = 48_000;

    /// A performance of one second. It makes no sound, because the font is
    /// empty.
    fn player() -> Box<Player> {
        player_after(None)
    }

    fn player_after(count_in: Option<Arc<Performance>>) -> Box<Player> {
        let note = Note {
            part: 0,
            start: Duration::ZERO,
            end: Duration::from_secs(1),
            key: 60,
            velocity: 80,
        };
        let part = Part {
            sound: Sound::PIANO,
        };
        let performance = Arc::new(Performance::new(vec![part], vec![note], vec![]));
        let synth = Synth::new(Arc::new(Font::default()), &performance, RATE);
        Box::new(Player::new(synth, performance, count_in, RATE))
    }

    #[test]
    fn the_music_waits_for_the_count_in() {
        let clock = Arc::new(Clock::new());
        let (mut commands, incoming) = rtrb::RingBuffer::new(COMMANDS);
        let (outgoing, _bin) = rtrb::RingBuffer::new(COMMANDS);
        let (_hands, touched) = rtrb::RingBuffer::new(TOUCHES);
        let mut source = Source::new(incoming, touched, outgoing, clock.clone(), RATE);
        let count_in = Performance::default().lasting(Duration::from_millis(150));
        let player = player_after(Some(Arc::new(count_in)));
        commands.push(Command::Load(player)).unwrap();
        let from = Duration::from_millis(500);
        commands.push(Command::Play(from)).unwrap();
        let position = |source: &mut Source| {
            // A tenth of a second, in stereo.
            source.fill(&mut vec![0.0_f32; 9600], 2, Duration::ZERO);
            source.player.as_ref().unwrap().position().as_millis()
        };
        assert_eq!(position(&mut source), 500);
        let (is_playing, heard) = clock.read();
        assert!(is_playing && heard < from);
        assert_eq!(position(&mut source), 550);
        // It counts only once.
        commands.push(Command::Play(from)).unwrap();
        assert_eq!(position(&mut source), 600);
    }

    #[test]
    fn commands_reach_the_clock() {
        let clock = Arc::new(Clock::new());
        let (mut commands, incoming) = rtrb::RingBuffer::new(COMMANDS);
        let (outgoing, mut bin) = rtrb::RingBuffer::new(COMMANDS);
        let (_hands, touched) = rtrb::RingBuffer::new(TOUCHES);
        let mut source = Source::new(incoming, touched, outgoing, clock.clone(), RATE);
        // A tenth of a second, in stereo.
        let mut data = vec![0.0_f32; 9600];
        let fill = |source: &mut Source, data: &mut [f32]| source.fill(data, 2, Duration::ZERO);

        fill(&mut source, &mut data);
        assert_eq!(clock.read(), (false, Duration::ZERO));

        commands.push(Command::Load(player())).unwrap();
        let from = Duration::from_millis(500);
        commands.push(Command::Play(from)).unwrap();
        fill(&mut source, &mut data);
        assert_eq!(clock.handled(), 2);
        let (playing, position) = clock.read();
        assert!(playing && position >= from);

        commands.push(Command::Stop).unwrap();
        fill(&mut source, &mut data);
        assert_eq!(clock.read(), (false, Duration::from_millis(600)));

        // It stops by itself at the end.
        commands.push(Command::Play(from)).unwrap();
        for _ in 0..6 {
            fill(&mut source, &mut data);
        }
        assert_eq!(clock.read(), (false, Duration::from_secs(1)));

        // The end shows only when it has been heard.
        commands.push(Command::Play(from)).unwrap();
        for _ in 0..6 {
            source.fill(&mut data, 2, Duration::from_millis(250));
        }
        assert!(clock.read().0);
        source.fill(&mut data, 2, Duration::from_millis(250));
        source.fill(&mut data, 2, Duration::from_millis(250));
        assert_eq!(clock.read(), (false, Duration::from_secs(1)));

        // The replaced player fades away and then comes back.
        commands.push(Command::Load(player())).unwrap();
        fill(&mut source, &mut data);
        assert!(bin.pop().is_ok());
    }
}

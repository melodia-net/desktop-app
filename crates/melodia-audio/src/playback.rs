use std::collections::BTreeMap;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use melodia_play::{Performance, Sound};
use web_time::Instant;

use crate::bank::{BankError, Font, Keys, SoundBank};
use crate::clock::Clock;
use crate::output::{Command, Output};
use crate::player::Player;
use crate::renderer::keys_used;
use crate::synth::Synth;

/// How long the sound card stays open without music. The last notes ring out in
/// this time, and playing again starts at once.
const IDLE: Duration = Duration::from_secs(10);
/// How often to look whether the sounds are ready.
const SOON: Duration = Duration::from_millis(15);

/// What playback is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing plays.
    Stopped,
    /// The music starts as soon as its sounds are unpacked.
    Preparing,
    /// The music plays.
    Playing,
}

/// Why the music does not play.
#[derive(Debug)]
pub enum PlaybackError {
    /// The computer has no working sound card, or another program keeps it.
    NoOutput(String),
    /// The sound card has gone.
    OutputLost,
    /// The instrument sounds are damaged.
    Sounds(BankError),
}

impl std::fmt::Display for PlaybackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoOutput(reason) => write!(f, "cannot open the sound card: {reason}"),
            Self::OutputLost => f.write_str("the sound card has gone"),
            Self::Sounds(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for PlaybackError {}

/// Plays one performance at a time.
///
/// None of this waits, so the interface can own it. Call [`Self::update`] while
/// drawing, and draw again after [`Self::next_update`].
pub struct Playback {
    unpacker: Unpacker,
    clock: Arc<Clock>,
    performance: Arc<Performance>,
    /// Its sounds, once they are unpacked.
    font: Option<Result<Arc<Font>, BankError>>,
    output: Option<Output>,
    /// Whether the sound card has the current performance.
    loaded: bool,
    /// Where to start once the sounds are ready.
    waiting: Option<Duration>,
    /// What the last command asked for, and from where.
    playing: bool,
    from: Duration,
    idle_since: Instant,
}

impl Playback {
    /// Uses the instruments of `bank`. The sound card opens at the first
    /// [`Self::play`].
    #[must_use]
    pub fn new(bank: SoundBank) -> Self {
        Self {
            unpacker: Unpacker::new(bank),
            clock: Arc::new(Clock::new()),
            performance: Arc::default(),
            font: None,
            output: None,
            loaded: false,
            waiting: None,
            playing: false,
            from: Duration::ZERO,
            idle_since: Instant::now(),
        }
    }

    /// Stops the music and changes what is played. Its sounds are unpacked
    /// right away, so that it can start without a pause.
    pub fn set_performance(&mut self, performance: Arc<Performance>) {
        self.stop();
        self.unpacker.request(keys_used(&performance));
        self.from = self.from.min(performance.end());
        self.performance = performance;
        self.font = None;
        self.loaded = false;
    }

    /// What is played.
    #[must_use]
    pub fn performance(&self) -> &Performance {
        &self.performance
    }

    /// Plays from a moment, also when the music already plays.
    pub fn play(&mut self, from: Duration) {
        self.waiting = Some(from);
    }

    /// Stops the music where it is.
    pub fn stop(&mut self) {
        self.waiting = None;
        self.from = self.position();
        if self.state() == State::Playing {
            self.send(Command::Stop);
        }
        self.playing = false;
    }

    /// Stops the music and moves to another moment, where it can go on.
    pub fn go_to(&mut self, moment: Duration) {
        self.stop();
        self.from = moment.min(self.performance.end());
    }

    /// Does what has become possible since the last time.
    ///
    /// # Errors
    ///
    /// Reports once why the music stopped or did not start.
    pub fn update(&mut self) -> Result<(), PlaybackError> {
        if let Some(font) = self.unpacker.result() {
            self.font = Some(font);
        }
        if self.output.as_mut().is_some_and(Output::is_lost) {
            let playing = self.state() == State::Playing;
            self.from = self.position();
            self.close();
            if playing {
                return Err(PlaybackError::OutputLost);
            }
        }
        if let (Some(from), Some(font)) = (self.waiting, self.font.clone()) {
            self.waiting = None;
            self.from = from;
            self.start(from, &font.map_err(PlaybackError::Sounds)?)?;
        }
        if self.state() != State::Stopped {
            self.idle_since = Instant::now();
        } else if self.output.is_some() && self.idle_since.elapsed() >= IDLE {
            self.from = self.position();
            self.close();
        }
        Ok(())
    }

    fn start(&mut self, from: Duration, font: &Arc<Font>) -> Result<(), PlaybackError> {
        if self.output.as_ref().is_some_and(Output::is_troubled) {
            // It may have died while nobody listened.
            self.close();
        }
        if self.output.is_none() {
            let output = Output::open(&self.clock)
                .map_err(|error| PlaybackError::NoOutput(error.to_string()))?;
            self.output = Some(output);
        }
        if let Some(output) = &mut self.output {
            if !self.loaded {
                let synth = Synth::new(font.clone(), &self.performance, output.rate);
                let player = Player::new(synth, self.performance.clone(), output.rate);
                output.send(Command::Load(Box::new(player)));
                self.loaded = true;
            }
            output.send(Command::Play(from));
            self.from = from;
            self.playing = true;
        }
        Ok(())
    }

    /// Stops the music, keeps its place and lets go of the sound card. Some
    /// sound cards serve only one at a time.
    pub fn leave(&mut self) {
        self.stop();
        self.close();
    }

    fn close(&mut self) {
        self.output = None;
        self.loaded = false;
        self.playing = false;
    }

    fn send(&mut self, command: Command) {
        if let Some(output) = &mut self.output {
            output.send(command);
        }
    }

    /// What playback is doing.
    #[must_use]
    pub fn state(&self) -> State {
        if self.waiting.is_some() {
            State::Preparing
        } else if self.playing && self.clock().is_none_or(|(playing, _)| playing) {
            State::Playing
        } else {
            State::Stopped
        }
    }

    /// The moment of the performance that is being heard. The delay of the
    /// sound card is taken off, so a cursor drawn here is with the music.
    #[must_use]
    pub fn position(&self) -> Duration {
        if let Some(from) = self.waiting {
            return from;
        }
        match self.clock() {
            Some((_, position)) if self.playing => {
                position.clamp(self.from, self.performance.end().max(self.from))
            }
            _ => self.from,
        }
    }

    /// When to call [`Self::update`] at the latest. Nothing changes by itself
    /// before that. A moving cursor needs it for every picture instead.
    #[must_use]
    pub fn next_update(&self) -> Option<Duration> {
        match self.state() {
            State::Stopped => self.output.as_ref().map(|_| IDLE),
            State::Preparing | State::Playing => Some(SOON),
        }
    }

    /// The clock, unless it has yet to show the last command.
    fn clock(&self) -> Option<(bool, Duration)> {
        let output = self.output.as_ref()?;
        output.is_up_to_date(&self.clock).then(|| self.clock.read())
    }
}

type Sounds = BTreeMap<Sound, Keys>;
type Unpacked = Result<Arc<Font>, BankError>;

/// Unpacks sounds beside the interface. A browser has no threads for this, so
/// there it happens in between.
#[cfg(not(target_arch = "wasm32"))]
struct Unpacker {
    requests: std::sync::mpsc::Sender<Sounds>,
    results: std::sync::mpsc::Receiver<Unpacked>,
    /// Requests without a result. Only the last one matters.
    open: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl Unpacker {
    fn new(mut bank: SoundBank) -> Self {
        let (requests, incoming) = std::sync::mpsc::channel::<Sounds>();
        let (outgoing, results) = std::sync::mpsc::channel();
        // It ends when the requests do.
        std::thread::spawn(move || {
            while let Ok(sounds) = incoming.recv() {
                if outgoing.send(bank.unpack(&sounds).map(Arc::new)).is_err() {
                    break;
                }
            }
        });
        Self {
            requests,
            results,
            open: 0,
        }
    }

    fn request(&mut self, sounds: Sounds) {
        self.open += 1;
        // If this fails, so will looking for the result.
        let _ = self.requests.send(sounds);
    }

    fn result(&mut self) -> Option<Unpacked> {
        let mut last = None;
        while self.open > 0 {
            match self.results.try_recv() {
                Ok(font) => {
                    self.open -= 1;
                    last = Some(font);
                }
                Err(TryRecvError::Empty) => break,
                // A sound so damaged that unpacking it failed altogether.
                Err(TryRecvError::Disconnected) => {
                    self.open = 0;
                    last = Some(Err(BankError::Invalid));
                }
            }
        }
        last.filter(|_| self.open == 0)
    }
}

#[cfg(target_arch = "wasm32")]
struct Unpacker {
    bank: SoundBank,
    request: Option<Sounds>,
}

#[cfg(target_arch = "wasm32")]
impl Unpacker {
    fn new(bank: SoundBank) -> Self {
        Self {
            bank,
            request: None,
        }
    }

    fn request(&mut self, sounds: Sounds) {
        self.request = Some(sounds);
    }

    fn result(&mut self) -> Option<Unpacked> {
        self.request
            .take()
            .map(|sounds| self.bank.unpack(&sounds).map(Arc::new))
    }
}

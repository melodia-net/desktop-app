use std::sync::Arc;
use std::time::Duration;

use melodia_play::{Level, Performance};
use web_time::Instant;

use crate::bank::{BankError, Font, SoundBank};
use crate::clock::Clock;
use crate::output::{Command, Output};
use crate::player::Player;
use crate::renderer::keys_used;
use crate::synth::Synth;
use crate::unpacker::Unpacker;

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
    /// How each of its parts is mixed.
    levels: Vec<Level>,
    /// Its sounds, once they are unpacked.
    font: Option<Result<Arc<Font>, BankError>>,
    output: Option<Output>,
    /// Whether the sound card has the current performance.
    loaded: bool,
    /// Where to start once the sounds are ready.
    waiting: Option<Duration>,
    /// What to count in with then.
    count_in: Option<Arc<Performance>>,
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
            levels: Vec::new(),
            font: None,
            output: None,
            loaded: false,
            waiting: None,
            count_in: None,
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

    /// Mixes the parts of the performance, in their order. Parts without a level
    /// are heard as they are. The music goes on.
    pub fn set_levels(&mut self, levels: Vec<Level>) {
        if let Some(output) = self.output.as_mut().filter(|_| self.loaded) {
            for (part, level) in levels.iter().enumerate() {
                if self.levels.get(part) != Some(level) {
                    output.send(Command::Mix(part, *level));
                }
            }
        }
        self.levels = levels;
    }

    /// What is played.
    #[must_use]
    pub fn performance(&self) -> &Performance {
        &self.performance
    }

    /// Plays from a moment, also when the music already plays.
    pub fn play(&mut self, from: Duration) {
        self.waiting = Some(from);
        self.count_in = None;
    }

    /// Plays from a moment once something else is over, such as
    /// [`melodia_play::count_in`]. It has the parts of the performance itself.
    pub fn play_after(&mut self, count_in: Arc<Performance>, from: Duration) {
        self.waiting = Some(from);
        self.count_in = Some(count_in);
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
            let count_in = self.count_in.take();
            if !self.loaded || count_in.is_some() {
                let synth = Synth::new(font.clone(), &self.performance, output.rate);
                let mut player =
                    Player::new(synth, self.performance.clone(), count_in, output.rate);
                for (part, level) in self.levels.iter().enumerate() {
                    player.mix(part, *level);
                }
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

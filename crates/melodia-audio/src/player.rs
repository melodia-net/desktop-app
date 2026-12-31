use std::sync::Arc;
use std::time::Duration;

use melodia_play::{Event, Level, Performance};

use crate::synth::Synth;

/// Plays a performance into memory. This runs on the sound thread, so it never
/// waits and never asks for memory.
pub(crate) struct Player {
    synth: Synth,
    performance: Arc<Performance>,
    /// What counts in before the first start.
    count_in: Option<Arc<Performance>>,
    counting: Counting,
    rate: u32,
    /// Index of the event that comes next.
    next: usize,
    /// Position in frames.
    frame: u64,
    playing: bool,
}

/// How far the count-in is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Counting {
    Waiting,
    /// The index of the event that comes next, and the position in frames.
    At(usize, u64),
    Over,
}

impl Player {
    pub(crate) fn new(
        synth: Synth,
        performance: Arc<Performance>,
        count_in: Option<Arc<Performance>>,
        rate: u32,
    ) -> Self {
        Self {
            synth,
            performance,
            count_in,
            counting: Counting::Waiting,
            rate,
            next: 0,
            frame: 0,
            playing: false,
        }
    }

    /// Plays from a moment. Notes that began before it stay silent.
    pub(crate) fn play(&mut self, from: Duration) {
        self.synth.release();
        self.synth.reset_volumes();
        self.frame = self.frame_at(from);
        self.next = 0;
        while let Some(event) = self.performance.events().get(self.next) {
            if self.frame_at(event.time) >= self.frame {
                break;
            }
            // Volumes that were set before still count.
            if matches!(event.event, Event::Volume { .. }) {
                self.synth.send(event.part, event.event);
            }
            self.next += 1;
        }
        self.playing = true;
        self.counting = match self.counting {
            Counting::Waiting if self.count_in.is_some() => Counting::At(0, 0),
            _ => Counting::Over,
        };
    }

    /// Lets the notes ring out and stays where it is.
    pub(crate) fn stop(&mut self) {
        self.synth.release();
        self.playing = false;
    }

    /// Lets someone play along with the first part.
    pub(crate) fn touch(&mut self, event: Event) {
        self.synth.send(0, event);
    }

    /// Mixes a part in another way.
    pub(crate) fn mix(&mut self, part: usize, level: Level) {
        self.synth.mix(part, level);
    }

    pub(crate) fn is_playing(&self) -> bool {
        self.playing
    }

    pub(crate) fn position(&self) -> Duration {
        self.time_at(self.frame)
    }

    /// How long the count-in still goes on.
    pub(crate) fn wait(&self) -> Duration {
        let (Counting::At(_, frame), Some(count_in)) = (self.counting, &self.count_in) else {
            return Duration::ZERO;
        };
        let left = self.frame_at(count_in.end()).saturating_sub(frame);
        self.time_at(left)
    }

    pub(crate) fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let mut done = 0;
        while done < left.len() {
            let mut end = left.len();
            let count = if self.playing {
                self.count(end - done)
            } else {
                None
            };
            let counts = count.is_some();
            end = count.map_or(end, |frames| done + frames);
            if self.playing && !counts {
                self.send_events();
                let next = self.performance.events().get(self.next);
                let next = next.map_or(self.performance.end(), |event| event.time);
                let wait = self.frame_at(next).saturating_sub(self.frame);
                if wait == 0 {
                    self.playing = false;
                } else {
                    end = usize::try_from(wait).map_or(end, |wait| end.min(done + wait));
                }
            }
            self.synth
                .render(&mut left[done..end], &mut right[done..end]);
            if self.playing && !counts {
                self.frame += (end - done) as u64;
            }
            done = end;
        }
    }

    /// Goes on with the count-in, for this many frames at most. Returns for how
    /// many nothing else happens, or nothing once it is over.
    fn count(&mut self, frames: usize) -> Option<usize> {
        let Counting::At(mut next, frame) = self.counting else {
            return None;
        };
        let count_in = self.count_in.as_deref()?;
        let events = count_in.events();
        while let Some(event) = events.get(next)
            && self.frame_at(event.time) <= frame
        {
            self.synth.send(event.part, event.event);
            next += 1;
        }
        let end = self.frame_at(count_in.end());
        let until = events
            .get(next)
            .map_or(end, |event| self.frame_at(event.time));
        let wait = until.min(end).saturating_sub(frame);
        if wait == 0 {
            self.counting = Counting::Over;
            return None;
        }
        let frames = usize::try_from(wait).map_or(frames, |wait| frames.min(wait));
        self.counting = Counting::At(next, frame + frames as u64);
        Some(frames)
    }

    /// Sends everything that is due.
    fn send_events(&mut self) {
        while let Some(event) = self.performance.events().get(self.next)
            && self.frame_at(event.time) <= self.frame
        {
            self.synth.send(event.part, event.event);
            self.next += 1;
        }
    }

    fn time_at(&self, frame: u64) -> Duration {
        let rate = u64::from(self.rate);
        let part = frame % rate * 1_000_000_000 / rate;
        Duration::from_secs(frame / rate) + Duration::from_nanos(part)
    }

    fn frame_at(&self, time: Duration) -> u64 {
        let rate = u64::from(self.rate);
        time.as_secs() * rate + u64::from(time.subsec_nanos()) * rate / 1_000_000_000
    }
}

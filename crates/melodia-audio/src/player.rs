use std::sync::Arc;
use std::time::Duration;

use melodia_play::{Event, Performance};

use crate::synth::Synth;

/// Plays a performance into memory. This runs on the sound thread, so it never
/// waits and never asks for memory.
pub(crate) struct Player {
    synth: Synth,
    performance: Arc<Performance>,
    rate: u32,
    /// Index of the event that comes next.
    next: usize,
    /// Position in frames.
    frame: u64,
    playing: bool,
}

impl Player {
    pub(crate) fn new(synth: Synth, performance: Arc<Performance>, rate: u32) -> Self {
        Self {
            synth,
            performance,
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

    pub(crate) fn is_playing(&self) -> bool {
        self.playing
    }

    pub(crate) fn position(&self) -> Duration {
        let rate = u64::from(self.rate);
        let part = self.frame % rate * 1_000_000_000 / rate;
        Duration::from_secs(self.frame / rate) + Duration::from_nanos(part)
    }

    pub(crate) fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let mut done = 0;
        while done < left.len() {
            let mut end = left.len();
            if self.playing {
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
            if self.playing {
                self.frame += (end - done) as u64;
            }
            done = end;
        }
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

    fn frame_at(&self, time: Duration) -> u64 {
        let rate = u64::from(self.rate);
        time.as_secs() * rate + u64::from(time.subsec_nanos()) * rate / 1_000_000_000
    }
}

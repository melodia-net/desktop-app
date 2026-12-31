use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::time::Duration;

use web_time::Instant;

/// Tells the interface what is being heard, without ever making the sound
/// thread wait.
pub(crate) struct Clock {
    epoch: Instant,
    /// While playing, twice the moment at which the start of the performance
    /// was heard, plus one. Otherwise twice the position. One number holds
    /// both, so that they cannot be read halfway through a change.
    value: AtomicI64,
    /// How many commands the sound thread has carried out.
    handled: AtomicU32,
}

impl Clock {
    pub(crate) fn new() -> Self {
        Self {
            epoch: Instant::now(),
            value: AtomicI64::new(0),
            handled: AtomicU32::new(0),
        }
    }

    /// Notes that `position` will be heard after `delay`.
    pub(crate) fn set_playing(&self, position: Duration, delay: Duration) {
        let start = nanoseconds(self.epoch.elapsed() + delay) - nanoseconds(position);
        self.value.store(start * 2 + 1, Ordering::Relaxed);
    }

    pub(crate) fn set_stopped(&self, position: Duration) {
        self.value
            .store(nanoseconds(position) * 2, Ordering::Relaxed);
    }

    /// Whether the music is moving, and what is being heard.
    pub(crate) fn read(&self) -> (bool, Duration) {
        let value = self.value.load(Ordering::Relaxed);
        let playing = value & 1 == 1;
        let position = if playing {
            nanoseconds(self.epoch.elapsed()) - (value >> 1)
        } else {
            value >> 1
        };
        // Negative until the first sound comes out.
        let position = Duration::from_nanos(u64::try_from(position).unwrap_or(0));
        (playing, position)
    }

    pub(crate) fn set_handled(&self, commands: u32) {
        self.handled.store(commands, Ordering::Release);
    }

    pub(crate) fn handled(&self) -> u32 {
        self.handled.load(Ordering::Acquire)
    }
}

fn nanoseconds(duration: Duration) -> i64 {
    // Halved, because the clock uses one bit for itself.
    i64::try_from(duration.as_nanos())
        .unwrap_or(i64::MAX)
        .min(i64::MAX / 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_moves_only_while_playing() {
        let clock = Clock::new();
        clock.set_stopped(Duration::from_secs(3));
        assert_eq!(clock.read(), (false, Duration::from_secs(3)));

        clock.set_playing(Duration::from_secs(5), Duration::ZERO);
        let (playing, position) = clock.read();
        assert!(playing && position >= Duration::from_secs(5));
    }

    #[test]
    fn sound_on_its_way_is_not_heard_yet() {
        let clock = Clock::new();
        clock.set_playing(Duration::from_secs(5), Duration::from_secs(2));
        let (_, position) = clock.read();
        assert!(position < Duration::from_secs(4));
    }
}

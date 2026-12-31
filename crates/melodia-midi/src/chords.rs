use std::time::Duration;

use web_time::Instant;

use crate::{KeyEvent, Played};

/// Nobody presses the keys of a chord at exactly the same time. Notes that are
/// meant one after the other are further apart, even in fast playing.
const TOGETHER: Duration = Duration::from_millis(50);

/// Puts keys that go down together into chords.
#[derive(Clone, Debug, Default)]
pub struct Chords {
    /// The chord that may still grow, in the order in which it is played.
    keys: Vec<u8>,
    since: Option<Instant>,
}

impl Chords {
    /// Takes what was played, up to now, and returns the chords that are
    /// complete. Each has its keys from low to high.
    pub fn add(&mut self, played: &[Played], now: Instant) -> Vec<Vec<u8>> {
        let mut chords = Vec::new();
        for Played { event, at, .. } in played {
            let KeyEvent::Pressed { key, .. } = *event else {
                continue;
            };
            chords.extend(self.finish(*at));
            if self.keys.contains(&key) {
                // The same key twice is two notes, however fast.
                chords.extend(self.end());
            }
            self.since.get_or_insert(*at);
            self.keys.push(key);
        }
        chords.extend(self.finish(now));
        chords
    }

    /// How long to wait before calling [`Self::add`] again. Nothing while
    /// nobody plays.
    #[must_use]
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let age = now.saturating_duration_since(self.since?);
        Some(TOGETHER.saturating_sub(age))
    }

    fn finish(&mut self, now: Instant) -> Option<Vec<u8>> {
        self.wait(now)
            .filter(Duration::is_zero)
            .and_then(|_| self.end())
    }

    /// Completes the chord at once, because something else happens now.
    pub fn end(&mut self) -> Option<Vec<u8>> {
        self.since = None;
        let mut keys = std::mem::take(&mut self.keys);
        keys.sort_unstable();
        (!keys.is_empty()).then_some(keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_go_down_together_are_a_chord() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let press = |ms, key| Played::by_hand(KeyEvent::Pressed { key, velocity: 80 }, at(ms));
        let mut chords = Chords::default();
        assert_eq!(chords.wait(at(0)), None);
        assert!(
            chords
                .add(&[press(0, 67), press(20, 60)], at(25))
                .is_empty()
        );
        assert_eq!(chords.wait(at(30)), Some(Duration::from_millis(20)));
        assert_eq!(chords.add(&[press(45, 64)], at(50)), [[60, 64, 67]]);
        assert_eq!(chords.wait(at(50)), None);

        // The interface was busy, and hears of several notes at once.
        let release = Played::by_hand(KeyEvent::Released { key: 60 }, at(110));
        let run = [press(100, 60), release, press(170, 62), press(180, 62)];
        assert_eq!(chords.add(&run, at(300)), [[60], [62], [62]]);

        chords.add(&[press(400, 60)], at(400));
        assert_eq!(chords.end(), Some(vec![60]));
        assert_eq!(chords.end(), None);
    }
}

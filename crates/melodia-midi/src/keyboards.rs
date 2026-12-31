use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use web_time::Instant;

use crate::message::Message;

/// Something that happens to a key. Keys are numbered as in MIDI, where 60 is
/// middle C.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEvent {
    /// A key goes down.
    Pressed {
        /// Which key.
        key: u8,
        /// How hard, from 1 to 127.
        velocity: u8,
    },
    /// A key goes up.
    Released {
        /// Which key.
        key: u8,
    },
}

/// A [`KeyEvent`] and when it arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Played {
    /// What happened.
    pub event: KeyEvent,
    /// When.
    pub at: Instant,
    /// Which of the keyboards it was.
    keyboard: u64,
}

#[cfg(test)]
impl Played {
    pub(crate) const fn by_hand(event: KeyEvent, at: Instant) -> Self {
        Self {
            event,
            at,
            keyboard: 0,
        }
    }
}

/// All the MIDI keyboards of a computer, also those that are plugged in later.
/// Whoever plays, on whichever of them, plays for Melodia.
pub struct Keyboards {
    shared: Arc<Shared>,
    played: Receiver<Played>,
    held: BTreeSet<(u8, u64)>,
    /// The search for keyboards ends when this goes away.
    #[cfg(not(target_arch = "wasm32"))]
    _search: Option<Sender<()>>,
}

impl std::fmt::Debug for Keyboards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keyboards")
            .field("names", &self.names())
            .field("held", &self.held)
            .finish_non_exhaustive()
    }
}

/// What all keyboards need.
pub(crate) struct Shared {
    sender: Mutex<Sender<Played>>,
    listener: Box<dyn Fn(KeyEvent) + Send + Sync>,
    names: Mutex<Vec<String>>,
    /// How many keyboards there have been.
    count: AtomicU64,
}

impl Shared {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn set_names(&self, names: Vec<String>) {
        *self.names.lock().unwrap_or_else(PoisonError::into_inner) = names;
    }
}

impl Keyboards {
    /// Looks for keyboards from now on. `listener` hears of each key at once,
    /// on the thread of the MIDI driver, so it must be quick.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn find(listener: impl Fn(KeyEvent) + Send + Sync + 'static) -> Self {
        let mut keyboards = Self::new(listener);
        keyboards._search = Some(crate::devices::search(keyboards.shared.clone()));
        keyboards
    }

    /// A single keyboard that plays what it is told, for tests.
    #[must_use]
    pub fn by_hand(listener: impl Fn(KeyEvent) + Send + Sync + 'static) -> (Self, Keys) {
        let keyboards = Self::new(listener);
        let keys = Keys::new(keyboards.shared.clone());
        (keyboards, keys)
    }

    fn new(listener: impl Fn(KeyEvent) + Send + Sync + 'static) -> Self {
        let (sender, played) = channel();
        Self {
            shared: Arc::new(Shared {
                sender: Mutex::new(sender),
                listener: Box::new(listener),
                names: Mutex::default(),
                count: AtomicU64::new(0),
            }),
            played,
            held: BTreeSet::new(),
            #[cfg(not(target_arch = "wasm32"))]
            _search: None,
        }
    }

    /// Everything that was played since the last time.
    pub fn take(&mut self) -> Vec<Played> {
        let played: Vec<Played> = self.played.try_iter().collect();
        for played in &played {
            match played.event {
                KeyEvent::Pressed { key, .. } => self.held.insert((key, played.keyboard)),
                KeyEvent::Released { key } => self.held.remove(&(key, played.keyboard)),
            };
        }
        played
    }

    /// The keys that were down at the last [`Self::take`], from low to high.
    #[must_use]
    pub fn held(&self) -> Vec<u8> {
        let mut keys: Vec<u8> = self.held.iter().map(|(key, _)| *key).collect();
        keys.dedup();
        keys
    }

    /// The names of the keyboards that are plugged in and ready.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        let names = self.shared.names.lock();
        names.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// The keys of one keyboard. When it goes away, all its keys go up.
pub struct Keys {
    shared: Arc<Shared>,
    keyboard: u64,
    /// Channel and key.
    down: BTreeSet<(u8, u8)>,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keys")
            .field("down", &self.down)
            .finish_non_exhaustive()
    }
}

impl Keys {
    pub(crate) fn new(shared: Arc<Shared>) -> Self {
        Self {
            keyboard: shared.count.fetch_add(1, Ordering::Relaxed),
            shared,
            down: BTreeSet::new(),
        }
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    /// Understands a MIDI message. Those that are not about keys do nothing.
    pub fn send(&mut self, message: &[u8]) {
        match Message::read(message) {
            Some(Message::Press {
                channel,
                key,
                velocity,
            }) => {
                // With two sounds in layers, a key speaks on two channels.
                let was_down = self.is_down(key);
                if self.down.insert((channel, key)) && was_down {
                    return;
                }
                if was_down {
                    self.pass_on(KeyEvent::Released { key });
                }
                self.pass_on(KeyEvent::Pressed { key, velocity });
            }
            Some(Message::Release { channel, key }) => {
                self.release(|down| down == (channel, key));
            }
            Some(Message::ReleaseAll { channel }) => self.release(|down| down.0 == channel),
            None => {}
        }
    }

    fn is_down(&self, key: u8) -> bool {
        self.down.iter().any(|(_, down)| *down == key)
    }

    fn release(&mut self, goes_up: impl Fn((u8, u8)) -> bool) {
        let up = self.down.extract_if(.., |down| goes_up(*down));
        let up: BTreeSet<u8> = up.map(|(_, key)| key).collect();
        for key in up {
            if !self.is_down(key) {
                self.pass_on(KeyEvent::Released { key });
            }
        }
    }

    fn pass_on(&self, event: KeyEvent) {
        let played = Played {
            event,
            at: Instant::now(),
            keyboard: self.keyboard,
        };
        // Whoever the listener wakes finds the key here.
        let sender = self.shared.sender.lock();
        let _ = sender.unwrap_or_else(PoisonError::into_inner).send(played);
        (self.shared.listener)(event);
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.release(|_| true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: [u8; 3] = [0x90, 60, 80];
    const E: [u8; 3] = [0x90, 64, 80];

    fn events(keyboards: &mut Keyboards) -> Vec<KeyEvent> {
        let played = keyboards.take();
        played.iter().map(|played| played.event).collect()
    }

    #[test]
    fn keys_are_held_until_they_go_up() {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let own = heard.clone();
        let (mut keyboards, mut keys) =
            Keyboards::by_hand(move |event| own.lock().unwrap().push(event));
        keys.send(&E);
        keys.send(&C);
        assert_eq!(keyboards.held(), []);
        let pressed = |key| KeyEvent::Pressed { key, velocity: 80 };
        assert_eq!(events(&mut keyboards), [pressed(64), pressed(60)]);
        assert_eq!(keyboards.held(), [60, 64]);
        keys.send(&[0x80, 64, 0]);
        // A second release of the same key says nothing new.
        keys.send(&[0x90, 64, 0]);
        let released = KeyEvent::Released { key: 64 };
        assert_eq!(events(&mut keyboards), [released]);
        assert_eq!(keyboards.held(), [60]);
        assert_eq!(*heard.lock().unwrap(), [pressed(64), pressed(60), released]);
    }

    #[test]
    fn a_key_with_two_sounds_is_one_key() {
        let (mut keyboards, mut keys) = Keyboards::by_hand(|_| {});
        let pressed = KeyEvent::Pressed {
            key: 60,
            velocity: 80,
        };
        let released = KeyEvent::Released { key: 60 };
        keys.send(&C);
        keys.send(&[0x91, 60, 80]);
        assert_eq!(events(&mut keyboards), [pressed]);
        // One of the sounds ends first.
        keys.send(&[0xB1, 123, 0]);
        assert_eq!(events(&mut keyboards), []);
        keys.send(&[0x80, 60, 0]);
        assert_eq!(events(&mut keyboards), [released]);
        // The release of the first press got lost.
        keys.send(&C);
        keys.send(&C);
        assert_eq!(events(&mut keyboards), [pressed, released, pressed]);
    }

    #[test]
    fn unplugging_lets_go_of_the_keys() {
        let (mut keyboards, mut first) = Keyboards::by_hand(|_| {});
        let mut second = Keys::new(keyboards.shared.clone());
        first.send(&C);
        second.send(&C);
        second.send(&E);
        keyboards.take();
        assert_eq!(keyboards.held(), [60, 64]);
        drop(second);
        keyboards.take();
        // The other keyboard still holds this one.
        assert_eq!(keyboards.held(), [60]);
    }
}

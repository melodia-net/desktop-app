use std::collections::BTreeMap;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::TryRecvError;

use melodia_play::Sound;

use crate::bank::{BankError, Font, Keys, SoundBank};

pub(crate) type Sounds = BTreeMap<Sound, Keys>;
pub(crate) type Unpacked = Result<Arc<Font>, BankError>;

/// Unpacks sounds beside the interface. A browser has no threads for this, so
/// there it happens in between.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Unpacker {
    requests: std::sync::mpsc::Sender<Sounds>,
    results: std::sync::mpsc::Receiver<Unpacked>,
    /// Requests without a result. Only the last one matters.
    open: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl Unpacker {
    pub(crate) fn new(mut bank: SoundBank) -> Self {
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

    pub(crate) fn request(&mut self, sounds: Sounds) {
        self.open += 1;
        // If this fails, so will looking for the result.
        let _ = self.requests.send(sounds);
    }

    pub(crate) fn result(&mut self) -> Option<Unpacked> {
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
pub(crate) struct Unpacker {
    bank: SoundBank,
    request: Option<Sounds>,
}

#[cfg(target_arch = "wasm32")]
impl Unpacker {
    pub(crate) fn new(bank: SoundBank) -> Self {
        Self {
            bank,
            request: None,
        }
    }

    pub(crate) fn request(&mut self, sounds: Sounds) {
        self.request = Some(sounds);
    }

    pub(crate) fn result(&mut self) -> Option<Unpacked> {
        self.request
            .take()
            .map(|sounds| self.bank.unpack(&sounds).map(Arc::new))
    }
}

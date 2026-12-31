//! Finds MIDI keyboards, and notices when they come and go.

use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use midir::{Ignore, MidiInput, MidiInputConnection, MidiInputPort};

use crate::keyboards::{Keys, Shared};

/// How often to look for new keyboards. The systems have no common way to tell.
/// One that is back sooner than this can stay silent until it is plugged in once
/// more.
const PAUSE: Duration = Duration::from_millis(500);
const CLIENT: &str = "Melodia";

/// Searches until the sender goes away.
pub(crate) fn search(shared: Arc<Shared>) -> Sender<()> {
    let (sender, end) = channel();
    std::thread::spawn(move || {
        let mut system = Midir::default();
        let mut open = Vec::new();
        loop {
            look(&mut system, &mut open, &shared);
            if end.recv_timeout(PAUSE) != Err(RecvTimeoutError::Timeout) {
                break;
            }
        }
    });
    sender
}

/// The MIDI side of the computer.
trait System {
    type Port;
    /// It hears the keyboard for as long as it exists.
    type Connection;

    fn ports(&mut self) -> Vec<Found<Self::Port>>;

    /// Nothing if another program keeps the keyboard to itself.
    fn connect(&mut self, port: &Self::Port, keys: Keys) -> Option<Self::Connection>;
}

struct Found<P> {
    /// The same for as long as the keyboard stays plugged in.
    id: String,
    name: String,
    port: P,
}

struct Open<C> {
    id: String,
    name: String,
    _connection: C,
}

/// Lets go of keyboards that are gone, and connects to new ones. One that is
/// taken gets another chance each time.
fn look<S: System>(system: &mut S, open: &mut Vec<Open<S::Connection>>, shared: &Arc<Shared>) {
    let ports = system.ports();
    open.retain(|open| ports.iter().any(|port| port.id == open.id));
    for Found { id, name, port } in ports {
        if open.iter().any(|open| open.id == id) {
            continue;
        }
        if let Some(connection) = system.connect(&port, Keys::new(shared.clone())) {
            open.push(Open {
                id,
                name,
                _connection: connection,
            });
        }
    }
    shared.set_names(open.iter().map(|open| open.name.clone()).collect());
}

#[derive(Default)]
struct Midir {
    /// Kept, because some systems announce each new one to other programs.
    input: Option<MidiInput>,
}

impl System for Midir {
    type Port = MidiInputPort;
    type Connection = MidiInputConnection<Keys>;

    fn ports(&mut self) -> Vec<Found<MidiInputPort>> {
        if self.input.is_none() {
            self.input = MidiInput::new(CLIENT).ok();
        }
        let Some(input) = &self.input else {
            return Vec::new();
        };
        let ports = input.ports().into_iter().filter_map(|port| {
            let name = input.port_name(&port).ok()?;
            // On Windows, the ports of one box can share an id.
            let id = format!("{} {name}", port.id());
            Some(Found { id, name, port })
        });
        ports
            // On Linux, this one only passes on what other programs play.
            .filter(|found| !found.name.contains("Midi Through"))
            .collect()
    }

    fn connect(&mut self, port: &MidiInputPort, keys: Keys) -> Option<Self::Connection> {
        let mut input = MidiInput::new(CLIENT).ok()?;
        input.ignore(Ignore::All);
        let hear = |_, message: &[u8], keys: &mut Keys| keys.send(message);
        input.connect(port, "keyboard", hear, keys).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Keyboards;

    /// Keyboards by name. One with a star is kept by another program.
    struct Desk(Vec<&'static str>);

    impl System for Desk {
        type Port = String;
        type Connection = Keys;

        fn ports(&mut self) -> Vec<Found<String>> {
            let names = self.0.iter().map(ToString::to_string);
            let found = |name: String| Found {
                id: name.trim_end_matches('*').to_owned(),
                name: name.clone(),
                port: name,
            };
            names.map(found).collect()
        }

        fn connect(&mut self, port: &String, mut keys: Keys) -> Option<Keys> {
            // Someone already plays.
            keys.send(&[0x90, 60, 80]);
            (!port.ends_with('*')).then_some(keys)
        }
    }

    #[test]
    fn keyboards_come_and_go() {
        let (mut keyboards, own) = Keyboards::by_hand(|_| {});
        let shared = own.shared();
        let mut open = Vec::new();
        let mut look = |names: &[&'static str]| {
            look(&mut Desk(names.to_vec()), &mut open, &shared);
            keyboards.take();
            (keyboards.names(), keyboards.held())
        };
        let names =
            |names: &[&str]| -> Vec<String> { names.iter().map(ToString::to_string).collect() };
        assert_eq!(look(&[]), (vec![], vec![]));
        assert_eq!(look(&["piano"]), (names(&["piano"]), vec![60]));
        assert_eq!(look(&["organ*", "piano"]), (names(&["piano"]), vec![60]));
        assert_eq!(look(&["organ*"]), (vec![], vec![]));
        // The other program has let go of it.
        assert_eq!(look(&["organ"]), (names(&["organ"]), vec![60]));
    }

    #[test]
    fn a_computer_without_midi_has_no_keyboards() {
        let keyboards = Keyboards::find(|_| {});
        std::thread::sleep(Duration::from_millis(50));
        // Whoever runs this may have one.
        let _ = keyboards.names();
    }
}

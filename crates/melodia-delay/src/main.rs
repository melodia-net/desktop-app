//! Measures how long a computer takes from a key press to its sound.
//!
//! Each press is answered with a short sound. The microphone hears both the key
//! and the answer, so the time between them is the whole delay, whatever the
//! system says about itself.

mod find;
mod sound;

use std::error::Error;
use std::fmt::Write as _;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::sleep;
use std::time::{Duration, Instant};

use find::{Finding, find};
use midir::{MidiInput, MidiInputConnection, MidiInputPort};
use sound::{Loudspeaker, Microphone, Trigger};

/// How often a key is pressed for each setting.
const PRESSES: usize = 10;
/// How long to listen after a press.
const LISTEN: Duration = Duration::from_secs(1);
/// How long to wait for a press before giving up.
const PATIENCE: Duration = Duration::from_secs(60);
/// The settings to try: a name, and how many frames the sound card may keep.
/// Windows never goes below what its driver allows.
const SETTINGS: [(&str, Option<u32>); 2] =
    [("Usual setting", None), ("Smallest buffer", Some(128))];
const FILE: &str = "melodia-delay.txt";

fn main() {
    let trigger = Trigger::new();
    let console = Console::open(trigger.clone());
    let mut report = Report::default();
    if let Err(error) = measure(&mut report, &console, &trigger) {
        report.say(&format!("\nThis stopped early: {error}"));
    }
    match report.save() {
        Some(path) => println!("\nThe result is in this file:\n{}", path.display()),
        None => println!("\nThe result could not be saved. Please copy the text above."),
    }
    console.ask("Press Enter to close this window.");
}

/// Everything that belongs in the result is both shown and kept.
#[derive(Default)]
struct Report(String);

impl Report {
    fn say(&mut self, text: &str) {
        println!("{text}");
        let _ = writeln!(self.0, "{text}");
    }

    fn save(&self) -> Option<PathBuf> {
        let folders = [std::env::current_dir().ok(), Some(std::env::temp_dir())];
        let mut paths = folders.into_iter().flatten().map(|path| path.join(FILE));
        paths.find(|path| std::fs::write(path, &self.0).is_ok())
    }
}

/// The window with the text, and what is typed there.
struct Console(Receiver<Line>);

struct Line {
    text: String,
    /// Whether this was a press that gets an answer.
    counts: bool,
}

impl Console {
    /// Reads on its own thread, so that waiting for a line can end without one.
    fn open(trigger: Trigger) -> Self {
        let (sender, lines) = channel();
        std::thread::spawn(move || {
            for text in std::io::stdin().lock().lines() {
                let counts = trigger.press();
                let Ok(text) = text else {
                    return;
                };
                if sender.send(Line { text, counts }).is_err() {
                    return;
                }
            }
        });
        Self(lines)
    }

    /// Shows a text and waits for Enter. Returns what was typed.
    fn ask(&self, text: &str) -> String {
        while self.0.try_recv().is_ok() {}
        print!("{text} ");
        let _ = std::io::stdout().flush();
        let line = self.0.recv().map(|line| line.text).unwrap_or_default();
        line.trim().to_owned()
    }
}

fn measure(
    report: &mut Report,
    console: &Console,
    trigger: &Trigger,
) -> Result<(), Box<dyn Error>> {
    report.say(&format!(
        "Melodia delay test {} on {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    println!(
        "
This measures the time from pressing a key to hearing its sound. It takes about
two minutes. The sound of your microphone stays in this program and is never
saved or sent.

1. Use loudspeakers, not headphones, at a normal volume.
2. If you have a piano keyboard, connect it now and turn its own sound off.
3. Put the keyboard and the loudspeakers near the microphone.
"
    );
    console.ask("Press Enter when you are ready.");

    let mut keys = Keys::open(console, trigger)?;
    report.say(&format!("Keyboard: {}", keys.name()));
    let mut microphone = match Microphone::open() {
        Ok(microphone) => {
            report.say(&format!(
                "Microphone: {} ({} Hz)",
                microphone.name, microphone.rate
            ));
            Some(microphone)
        }
        Err(error) => {
            report.say(&format!(
                "Microphone: none ({error}). Only the computer's own numbers are shown."
            ));
            None
        }
    };
    for (name, frames) in SETTINGS {
        report.say(&format!("\n{name}"));
        match Loudspeaker::open(trigger.clone(), frames) {
            Ok(loudspeaker) => {
                if !try_setting(report, &mut keys, microphone.as_mut(), loudspeaker) {
                    break;
                }
            }
            Err(error) => report.say(&format!("  This does not work here: {error}")),
        }
    }
    if let Some(unevenness) = keys.unevenness() {
        report.say(&format!(
            "\nThe piano keyboard's messages arrived evenly to within {}.",
            show(unevenness)
        ));
    }
    Ok(())
}

/// Measures one setting. Returns false if nobody presses a key any more.
fn try_setting(
    report: &mut Report,
    keys: &mut Keys<'_>,
    mut microphone: Option<&mut Microphone>,
    mut loudspeaker: Loudspeaker,
) -> bool {
    // The first moments are not typical.
    sleep(Duration::from_millis(500));
    while loudspeaker.moments.pop().is_ok() {}
    sleep(Duration::from_secs(1));
    let mut own = Vec::new();
    let mut frames = Vec::new();
    while let Ok(moment) = loudspeaker.moments.pop() {
        own.push(moment.delay);
        frames.push(moment.frames);
    }
    frames.sort_unstable();
    report.say(&format!(
        "  Loudspeaker: {} ({} Hz), usually {} frames at a time",
        loudspeaker.name,
        loudspeaker.rate,
        frames.get(frames.len() / 2).copied().unwrap_or(0)
    ));
    report.say(&format!(
        "  Delay that the sound card reports: {}",
        summary(&mut own)
    ));

    println!("\n  {}\n", keys.request());
    let mut computed = Vec::new();
    let mut heard = Vec::new();
    let mut recording = Vec::new();
    let mut late = 0;
    let mut go_on = true;
    for press in 1..=PRESSES {
        go_on = keys.wait(|| {
            // Only the last moments before a press are needed.
            if let Some(microphone) = &mut microphone {
                microphone.read(&mut recording);
                let kept = microphone.rate as usize;
                recording.drain(..recording.len().saturating_sub(kept));
            }
            while let Ok(moment) = loudspeaker.moments.pop() {
                late += usize::from(moment.is_late);
                computed.extend(moment.waited.map(|waited| waited + moment.delay));
            }
        });
        if !go_on {
            report.say("  No key was pressed for a while.");
            break;
        }
        if let Some(microphone) = &mut microphone {
            microphone.read(&mut recording);
        }
        let pressed = recording.len();
        sleep(LISTEN);
        while let Ok(moment) = loudspeaker.moments.pop() {
            late += usize::from(moment.is_late);
            computed.extend(moment.waited.map(|waited| waited + moment.delay));
        }
        let failure = loudspeaker.failure();
        let failure = failure.or_else(|| microphone.as_ref()?.failure());
        if let Some(failure) = failure {
            report.say(&format!("  A sound device stopped working: {failure}"));
            break;
        }
        let Some(microphone) = &mut microphone else {
            println!("  {press} of {PRESSES}");
            continue;
        };
        microphone.read(&mut recording);
        // The key can be heard a little before its message arrives.
        let after = pressed.saturating_sub(microphone.rate as usize / 10);
        let finding = find(&recording, microphone.rate, after);
        let result = match finding {
            Finding::Delay(delay) => {
                heard.push(delay);
                show(delay)
            }
            Finding::NoPress => "the key was too quiet, press harder".to_owned(),
            Finding::NoAnswer => "the answer was not heard, turn the sound up".to_owned(),
        };
        println!("  {press} of {PRESSES}: {result}");
    }
    report.say(&format!(
        "  From the key's message to the sound, computed: {}",
        summary(&mut computed)
    ));
    if microphone.is_some() {
        report.say(&format!(
            "  From the key to the sound, heard by the microphone: {}",
            summary(&mut heard)
        ));
    }
    report.say(&format!("  Times that the sound came too late: {late}"));
    go_on
}

fn show(time: Duration) -> String {
    format!("{:.1} ms", time.as_secs_f64() * 1000.0)
}

/// The middle and the ends of some times.
fn summary(times: &mut [Duration]) -> String {
    times.sort_unstable();
    match &*times {
        [] => "not measured".to_owned(),
        [first, .., last] => format!(
            "{} (from {} to {}, {} times)",
            show(times[times.len() / 2]),
            show(*first),
            show(*last),
            times.len()
        ),
        [only] => format!("{} (once)", show(*only)),
    }
}

/// A press on a piano keyboard: the driver's time for it in microseconds, and
/// when it arrived.
type Press = (u64, Instant);

/// The keys to press: a piano keyboard, or Enter.
enum Keys<'a> {
    Piano {
        name: String,
        presses: Receiver<Press>,
        trigger: Trigger,
        all: Vec<Press>,
        _connection: MidiInputConnection<()>,
    },
    Enter(&'a Console, Trigger),
}

impl<'a> Keys<'a> {
    fn open(console: &'a Console, trigger: &Trigger) -> Result<Self, Box<dyn Error>> {
        let Ok(input) = MidiInput::new("Melodia delay test") else {
            return Ok(Self::Enter(console, trigger.clone()));
        };
        let ports: Vec<(String, MidiInputPort)> = input
            .ports()
            .into_iter()
            .filter_map(|port| Some((input.port_name(&port).ok()?, port)))
            // This one only passes on what other programs play.
            .filter(|(name, _)| !name.contains("Midi Through"))
            .collect();
        if ports.is_empty() {
            return Ok(Self::Enter(console, trigger.clone()));
        }
        println!("\nPiano keyboards:");
        for (number, (name, _)) in (1..).zip(&ports) {
            println!("  {number}. {name}");
        }
        println!("  0. None, use the computer's own keyboard");
        let chosen = console.ask("Type a number, then press Enter (usually 1):");
        let chosen: usize = chosen.parse().unwrap_or(1);
        let port = chosen.checked_sub(1).and_then(|index| ports.get(index));
        let Some((name, port)) = port else {
            return Ok(Self::Enter(console, trigger.clone()));
        };
        let (sender, presses) = channel();
        let own = trigger.clone();
        let connection = input.connect(
            port,
            "keys",
            move |time, message, ()| {
                // A press without force is a release.
                if let [0x90..=0x9F, _, force] = message
                    && *force > 0
                    && own.press()
                {
                    let _ = sender.send((time, Instant::now()));
                }
            },
            (),
        );
        Ok(Self::Piano {
            name: name.clone(),
            presses,
            trigger: trigger.clone(),
            all: Vec::new(),
            _connection: connection.map_err(|error| error.to_string())?,
        })
    }

    fn name(&self) -> &str {
        match self {
            Self::Piano { name, .. } => name,
            Self::Enter(..) => "the computer's own, because no piano keyboard was used",
        }
    }

    fn request(&self) -> String {
        let key = match self {
            Self::Piano { .. } => "a piano key",
            Self::Enter(..) => "Enter",
        };
        format!("Press {key} {PRESSES} times, firmly, about once every two seconds.")
    }

    /// Waits for a press, doing something meanwhile. Returns false if there is
    /// none.
    fn wait(&mut self, mut meanwhile: impl FnMut()) -> bool {
        let start = Instant::now();
        let pause = Duration::from_millis(100);
        match self {
            Self::Piano { trigger, .. } | Self::Enter(_, trigger) => trigger.arm(),
        }
        while start.elapsed() < PATIENCE {
            meanwhile();
            match self {
                Self::Piano { presses, all, .. } => {
                    if let Ok(press) = presses.recv_timeout(pause) {
                        all.push(press);
                        return true;
                    }
                }
                // Lines from while the last press was heard do not count.
                Self::Enter(console, _) => match console.0.recv_timeout(pause) {
                    Ok(line) if line.counts => return true,
                    Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return false,
                },
            }
        }
        false
    }

    /// How much longer the slowest message took than the fastest, between the
    /// driver and this program.
    fn unevenness(&self) -> Option<Duration> {
        let Self::Piano { all, .. } = self else {
            return None;
        };
        let (first, start) = all.first()?;
        let late = all.iter().map(|(time, arrived)| {
            let driver = i128::from(*time) - i128::from(*first);
            let here = i128::try_from(arrived.duration_since(*start).as_micros()).unwrap_or(0);
            here - driver
        });
        let (earliest, latest) = (late.clone().min()?, late.max()?);
        Some(Duration::from_micros(
            u64::try_from(latest - earliest).unwrap_or(0),
        ))
    }
}

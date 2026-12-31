//! Runs the helper program that reads Finale's data.
//!
//! The helper is C++ and works on files from anywhere. In a process of its own,
//! a damaged file can stop the helper but not Melodia. Its source is in
//! `crates/melodia-finale/reader`.

use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::{ImportError, container::Kind};

/// The result of the largest real score is a small part of this.
const MAX_OUTPUT: u64 = 1 << 30;
const MAX_ERROR: u64 = 1 << 12;
const TIMEOUT: Duration = Duration::from_secs(120);

/// The helper program that reads Finale's data.
#[derive(Clone, Debug)]
pub struct Reader {
    program: PathBuf,
    timeout: Duration,
}

impl Reader {
    /// The name of the program, without `.exe`.
    pub const NAME: &str = "melodia-finale-reader";

    /// The environment variable that names another program, for development.
    pub const VARIABLE: &str = "MELODIA_FINALE_READER";

    /// Uses the program at a path.
    #[must_use]
    pub fn at(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            timeout: TIMEOUT,
        }
    }

    /// Finds the program: the one that [`Reader::VARIABLE`] names, or else the
    /// one next to the running program.
    ///
    /// # Errors
    /// [`ImportError::ReaderMissing`] when it is not there.
    pub fn find() -> Result<Self, ImportError> {
        if let Some(program) = std::env::var_os(Self::VARIABLE) {
            return Ok(Self::at(program));
        }
        let name = format!("{}{}", Self::NAME, std::env::consts::EXE_SUFFIX);
        std::env::current_exe()
            .ok()
            .and_then(|running| Some(running.parent()?.join(name)))
            .filter(|program| program.is_file())
            .map(Self::at)
            .ok_or(ImportError::ReaderMissing)
    }

    /// Where the program is.
    #[must_use]
    pub fn program(&self) -> &Path {
        &self.program
    }

    pub(crate) fn read(&self, kind: Kind, input: Vec<u8>) -> Result<Vec<u8>, ImportError> {
        let mut command = Command::new(&self.program);
        command
            .arg(match kind {
                Kind::Mus => "mus",
                Kind::EnigmaXml => "enigmaxml",
            })
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let child = command.spawn().map_err(|error| match error.kind() {
            ErrorKind::NotFound => ImportError::ReaderMissing,
            _ => ImportError::ReaderFailed(error.to_string()),
        })?;
        self.talk(child, input)
    }

    fn talk(&self, mut child: Child, input: Vec<u8>) -> Result<Vec<u8>, ImportError> {
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(mut stdin), Some(stdout), Some(stderr)) = pipes else {
            return Err(ImportError::ReaderFailed("no pipes".to_owned()));
        };
        // All three at once, or one full pipe would hold up the others. A
        // helper that stops early closes its input, which is no error here.
        thread::spawn(move || stdin.write_all(&input));
        let errors = thread::spawn(move || {
            let mut text = Vec::new();
            let _ = stderr.take(MAX_ERROR).read_to_end(&mut text);
            String::from_utf8_lossy(&text).trim().to_owned()
        });
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut output = Vec::new();
            let read = stdout.take(MAX_OUTPUT + 1).read_to_end(&mut output);
            let _ = sender.send(read.map(|_| output));
        });

        let output = receiver.recv_timeout(self.timeout);
        let complete = matches!(&output, Ok(Ok(output)) if output.len() as u64 <= MAX_OUTPUT);
        if !complete {
            let _ = child.kill();
        }
        let status = child.wait();
        let Ok(output) = output else {
            return Err(ImportError::TimedOut);
        };
        let failed = |error: std::io::Error| ImportError::ReaderFailed(error.to_string());
        let (output, status) = (output.map_err(failed)?, status.map_err(failed)?);
        if !complete {
            return Err(ImportError::TooLarge);
        }
        match status.code() {
            Some(0) => Ok(output),
            // The helper looked at the file and gave up on it.
            Some(1) => Err(ImportError::Unreadable(errors.join().unwrap_or_default())),
            _ => Err(ImportError::ReaderFailed(status.to_string())),
        }
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    fn run(program: &str) -> Result<Vec<u8>, ImportError> {
        let child = Command::new("sh")
            .args(["-c", program])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = Reader::at("sh");
        reader.timeout = Duration::from_secs(1);
        reader.talk(child, vec![b'x'; 1 << 20])
    }

    #[test]
    fn a_large_answer_comes_back_whole() {
        assert_eq!(run("cat"), Ok(vec![b'x'; 1 << 20]));
    }

    #[test]
    fn a_reader_that_fails_is_reported() {
        let unreadable = ImportError::Unreadable("no staves".to_owned());
        assert_eq!(run("echo no staves >&2; exit 1"), Err(unreadable));
        assert!(matches!(
            run("kill -SEGV $$"),
            Err(ImportError::ReaderFailed(_))
        ));
    }

    #[test]
    fn a_reader_that_hangs_is_stopped() {
        assert_eq!(run("exec sleep 60"), Err(ImportError::TimedOut));
    }

    #[test]
    fn a_missing_reader_is_named() {
        let missing = Reader::at("/nowhere/reader").read(Kind::Mus, Vec::new());
        assert_eq!(missing, Err(ImportError::ReaderMissing));
    }
}

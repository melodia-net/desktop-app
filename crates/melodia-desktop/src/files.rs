//! Opens and saves scores on the disk, with the system's own dialogs. This
//! happens on other threads, so that the window never waits for the disk.

use std::{
    fs,
    io::{self, ErrorKind, Write as _},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    thread,
};

use eframe::egui;
use melodia_app::{Files, Inbox, Kind, Message, Write, Written};
use rfd::AsyncFileDialog;

/// Keeps a dialog in front of the window it belongs to.
type Attach = Box<dyn Fn(AsyncFileDialog) -> AsyncFileDialog>;

pub(crate) struct DesktopFiles(Attach);

impl DesktopFiles {
    pub(crate) fn new(creation: &eframe::CreationContext<'_>) -> Self {
        let window = creation.winit_window().cloned();
        Self(Box::new(move |dialog| match &window {
            Some(window) => dialog.set_parent(window),
            None => dialog,
        }))
    }
}

impl Files for DesktopFiles {
    fn choose(&self, kind: &str, extensions: &[&'static str], inbox: Inbox) {
        let dialog = (self.0)(AsyncFileDialog::new().add_filter(kind, extensions));
        // macOS only opens the dialog from the window's own thread.
        let chosen = dialog.pick_file();
        thread::spawn(move || {
            if let Some(file) = pollster::block_on(chosen) {
                deliver(file.path(), &inbox);
            }
        });
    }

    fn load(&self, path: &str, inbox: Inbox) {
        let path = path.to_owned();
        thread::spawn(move || deliver(Path::new(&path), &inbox));
    }

    fn take_dropped(&self, file: egui::DroppedFileHandle, inbox: Inbox) {
        thread::spawn(move || deliver(file.path(), &inbox));
    }

    fn save_as(&self, name: &str, kinds: Vec<Kind>, write: Write, inbox: Inbox) {
        let mut dialog = (self.0)(AsyncFileDialog::new());
        let endings: Vec<&str> = kinds.iter().map(|kind| kind.extension).collect();
        for kind in &kinds {
            dialog = dialog.add_filter(&kind.name, &[kind.extension]);
        }
        if let Some(first) = endings.first() {
            dialog = dialog.set_file_name(format!("{name}.{first}"));
        }
        let chosen = dialog.save_file();
        thread::spawn(move || {
            let Some(file) = pollster::block_on(chosen) else {
                return;
            };
            match with_ending(file.path(), &endings) {
                Ok(path) => {
                    inbox.saving(&self::name(&path));
                    save(&path, write, &inbox);
                }
                Err(reason) => inbox.saved(&file.file_name(), None, Err(reason)),
            }
        });
    }

    fn save(&self, path: &str, write: Write, inbox: Inbox) {
        let path = PathBuf::from(path);
        thread::spawn(move || save(&path, write, &inbox));
    }
}

fn deliver(path: &Path, inbox: &Inbox) {
    inbox.deliver(&name(path), full(path), fs::read(path));
}

fn save(path: &Path, write: Write, inbox: &Inbox) {
    let result = write(&ending(path)).and_then(|written| {
        let first = (path.to_owned(), written.contents.as_slice());
        let others = beside(path, &written)?;
        for (path, contents) in std::iter::once(first).chain(others) {
            replace(&path, contents).map_err(|error| reason(&error))?;
        }
        Ok(written.warnings)
    });
    inbox.saved(&name(path), full(path), result);
}

pub(crate) fn reason(error: &io::Error) -> Message {
    Message::new(match error.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => "save-denied",
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "save-full",
        _ => "save-unwritable",
    })
}

/// The files that belong beside the one that someone chose. Whoever agreed to
/// replace that one agreed to replace the whole set, but nobody was asked about
/// others that are in the way of a new set.
fn beside<'a>(path: &Path, written: &'a Written) -> Result<Vec<(PathBuf, &'a [u8])>, Message> {
    let Some(more) = &written.more else {
        return Ok(Vec::new());
    };
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let end = path.extension().unwrap_or_default().to_string_lossy();
    let files: Vec<_> = more
        .names(&stem)
        .into_iter()
        .map(|(name, contents)| (path.with_file_name(format!("{name}.{end}")), contents))
        .collect();
    if !path.exists() && files.iter().any(|(path, _)| path.exists()) {
        return Err(Message::new("save-pages-exist"));
    }
    Ok(files)
}

/// Replaces a file in one step. Whatever goes wrong before that, even a power
/// cut, leaves the old file as it was.
pub(crate) fn replace(path: &Path, contents: &[u8]) -> io::Result<()> {
    // Pressing Ctrl+S twice must not write one file from two threads.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    // A link stays a link.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let old = fs::metadata(&path).ok();
    if old.as_ref().is_some_and(|old| old.permissions().readonly()) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    let mut beside = path.clone().into_os_string();
    beside.push(format!(".{}.tmp", std::process::id()));
    let beside = PathBuf::from(beside);
    let written = (|| {
        let mut file = fs::File::create(&beside)?;
        file.write_all(contents)?;
        if let Some(old) = old {
            file.set_permissions(old.permissions())?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&beside, &path)
    })();
    if written.is_err() {
        // The first error says more than one from tidying up.
        let _ = fs::remove_file(&beside);
    }
    written
}

/// Adds the first ending to a name without a known one, as some dialogs leave
/// that to the program.
fn with_ending(path: &Path, endings: &[&str]) -> Result<PathBuf, Message> {
    let Some(first) = endings.first() else {
        return Ok(path.to_owned());
    };
    if endings.contains(&ending(path).as_str()) {
        return Ok(path.to_owned());
    }
    let mut longer = path.as_os_str().to_owned();
    longer.push(format!(".{first}"));
    let longer = PathBuf::from(longer);
    // The dialog only asked about replacing the name without an ending.
    if longer.exists() {
        return Err(Message::new("save-exists"));
    }
    Ok(longer)
}

fn ending(path: &Path) -> String {
    let ending = path.extension().unwrap_or_default();
    ending.to_string_lossy().to_lowercase()
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// The whole path, because a relative one would mean another file in the next
/// run.
fn full(path: &Path) -> Option<String> {
    let full = std::path::absolute(path).ok()?;
    full.to_str().map(str::to_owned)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) struct Folder(pub(crate) PathBuf);

    impl Folder {
        pub(crate) fn new(name: &str) -> Self {
            let folder = format!("melodia-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            fs::create_dir_all(&folder).expect("a folder for the test");
            Self(folder)
        }

        pub(crate) fn names(&self) -> Vec<String> {
            let files = fs::read_dir(&self.0).expect("the folder");
            files
                .map(|file| name(&file.expect("a file").path()))
                .collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn replaces_a_file_and_leaves_nothing_else() {
        let folder = Folder::new("replace");
        let path = folder.0.join("Été.melodia");
        replace(&path, b"old and longer").expect("a new file");
        replace(&path, b"new").expect("the file replaced");
        assert_eq!(fs::read(&path).expect("the file"), b"new");
        assert_eq!(folder.names(), ["Été.melodia"]);
    }

    #[test]
    fn a_failure_keeps_the_old_file() {
        let folder = Folder::new("failure");
        // A folder cannot be replaced by a file.
        let path = folder.0.join("taken.melodia");
        fs::create_dir(&path).expect("a folder in the way");
        fs::write(path.join("inside"), b"kept").expect("a file in it");
        assert!(replace(&path, b"new").is_err());
        assert_eq!(fs::read(path.join("inside")).expect("the file"), b"kept");
        assert_eq!(folder.names(), ["taken.melodia"]);
    }

    #[test]
    fn a_write_protected_file_stays() {
        let folder = Folder::new("protected");
        let path = folder.0.join("a.melodia");
        fs::write(&path, b"old").expect("a file");
        let before = fs::metadata(&path).expect("the file").permissions();
        let mut protected = before.clone();
        protected.set_readonly(true);
        fs::set_permissions(&path, protected).expect("protection");
        assert!(replace(&path, b"new").is_err());
        assert_eq!(fs::read(&path).expect("the file"), b"old");
        fs::set_permissions(&path, before).expect("no protection");
    }

    #[test]
    fn pages_go_beside_the_first_one() {
        let folder = Folder::new("pages");
        let written = Written {
            contents: b"2".to_vec(),
            warnings: Vec::new(),
            more: Some(melodia_app::More {
                first: "-2".to_owned(),
                files: vec![("-3".to_owned(), b"3".to_vec())],
            }),
        };
        let names = |name: &str| {
            let files = beside(&folder.0.join(name), &written);
            files.map(|files| files[0].0.clone())
        };
        assert_eq!(names("Song-2.png"), Ok(folder.0.join("Song-3.png")));
        // Someone typed another name.
        assert_eq!(names("Op. 5.png"), Ok(folder.0.join("Op. 5-3.png")));
        // Nobody was asked about page 3.
        fs::write(folder.0.join("Song-3.png"), b"old").expect("a file");
        assert_eq!(names("Song-2.png"), Err(Message::new("save-pages-exist")));
        fs::write(folder.0.join("Song-2.png"), b"old").expect("a file");
        assert!(names("Song-2.png").is_ok(), "the set is replaced");
    }

    #[test]
    fn a_missing_ending_never_replaces_another_file() {
        let folder = Folder::new("ending");
        let ending = |name: &str| with_ending(&folder.0.join(name), &["melodia"]);
        let named = |name: &str| Ok(folder.0.join(name));
        assert_eq!(ending("Song.Melodia"), named("Song.Melodia"));
        assert_eq!(ending("Op. 5"), named("Op. 5.melodia"));
        fs::write(folder.0.join("Op. 5.melodia"), b"old").expect("a file");
        assert_eq!(ending("Op. 5"), Err(Message::new("save-exists")));
    }
}

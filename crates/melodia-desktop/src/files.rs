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
use melodia_app::{Files, FolderJob, Inbox, Kind, Message, Write, Written};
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

    fn has_folders(&self) -> bool {
        true
    }

    fn convert_folder(&self, job: FolderJob) {
        let chosen = (self.0)(AsyncFileDialog::new()).pick_folder();
        thread::spawn(move || {
            if let Some(folder) = pollster::block_on(chosen) {
                convert_folder(folder.path(), &job);
            }
        });
    }
}

fn deliver(path: &Path, inbox: &Inbox) {
    inbox.deliver(&name(path), full(path), fs::read(path));
}

fn save(path: &Path, write: Write, inbox: &Inbox) {
    let result = write(&name(path)).and_then(|written| {
        let first = (path.to_owned(), written.contents.as_slice());
        let others = beside(path, &written)?;
        for (path, contents) in std::iter::once(first).chain(others) {
            replace(&path, contents).map_err(|error| reason(&error))?;
        }
        Ok(written.warnings)
    });
    inbox.saved(&name(path), full(path), result);
}

/// Converts the files of a folder into a new folder inside it. Nothing that
/// exists is changed.
fn convert_folder(folder: &Path, job: &FolderJob) {
    let mut files = Vec::new();
    find(folder, job, &mut files);
    job.starts(files.len());
    if files.is_empty() {
        return job.ends(Err(Message::new("folder-none")));
    }
    let results = free(folder, &job.folder, "");
    if let Err(error) = fs::create_dir(&results) {
        return job.ends(Err(reason(&error)));
    }
    for file in files {
        if job.is_stopped() {
            break;
        }
        // Files deeper down keep their place.
        let inside = file.strip_prefix(folder).unwrap_or(&file);
        let shown = inside.to_string_lossy();
        job.convert(&shown, fs::read(&file), |contents| {
            let place = inside
                .parent()
                .map_or(results.clone(), |at| results.join(at));
            fs::create_dir_all(&place).map_err(|error| reason(&error))?;
            // Song.mus and Song.musx can stand side by side.
            let new = PathBuf::from(job.new_name(&name(&file)));
            let stem = new.file_stem().unwrap_or_default().to_string_lossy();
            let end = format!(".{}", ending(&new));
            replace(&free(&place, &stem, &end), contents).map_err(|error| reason(&error))
        });
    }
    let results = full(&results).unwrap_or_else(|| results.to_string_lossy().into_owned());
    job.ends(Ok(results));
}

/// The files to convert, in the order of their names. What cannot be read, such
/// as a folder that belongs to someone else, is left out.
fn find(folder: &Path, job: &FolderJob, files: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut entries: Vec<_> = entries.collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        // Links to folders could lead round in circles.
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_folder && job.subfolders {
            find(&entry.path(), job, files);
        } else if !is_folder && job.takes(&entry.file_name().to_string_lossy()) {
            files.push(entry.path());
        }
    }
}

/// A path that nothing has yet, with a number if the plain name is taken.
fn free(folder: &Path, stem: &str, end: &str) -> PathBuf {
    let numbered = (2..).map(|number| format!("{stem} {number}{end}"));
    let mut names = std::iter::once(format!("{stem}{end}")).chain(numbered);
    let free = names.find_map(|name| {
        let path = folder.join(name);
        (!path.exists()).then_some(path)
    });
    free.expect("numbers do not run out")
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
    let files: Vec<_> = more
        .names(&name(path))
        .into_iter()
        .map(|(name, contents)| (path.with_file_name(name), contents))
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
                files: vec![("-3.png".to_owned(), b"3".to_vec())],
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

    /// Always "chooses" the same folder.
    struct Chosen(PathBuf);

    impl Files for Chosen {
        fn choose(&self, _: &str, _: &[&'static str], _: Inbox) {}
        fn load(&self, _: &str, _: Inbox) {}
        fn take_dropped(&self, _: egui::DroppedFileHandle, _: Inbox) {}
        fn save_as(&self, _: &str, _: Vec<Kind>, _: Write, _: Inbox) {}
        fn save(&self, _: &str, _: Write, _: Inbox) {}
        fn has_folders(&self) -> bool {
            true
        }
        fn convert_folder(&self, job: FolderJob) {
            convert_folder(&self.0, &job);
        }
    }

    /// Stands in for the reader of Finale files.
    fn read(contents: &[u8]) -> Result<melodia_app::Opened, Message> {
        assert_ne!(contents, b"trap", "a mistake in the reader");
        if contents == b"bad" {
            return Err(Message::new("open-damaged"));
        }
        Ok(melodia_app::Opened {
            document: Default::default(),
            warnings: Vec::new(),
        })
    }

    #[test]
    fn a_folder_is_converted_beside_what_is_there() {
        use egui_kittest::{Harness, kittest::Queryable as _};

        let folder = Folder::new("folder");
        let inside = folder.0.join("Études");
        fs::create_dir_all(&inside).expect("a folder");
        fs::create_dir(folder.0.join("Converted")).expect("a folder of an earlier run");
        for (file, contents) in [
            ("Song.mus", "good"),
            ("Song.MUSX", "good"),
            ("Broken.mus", "bad"),
            ("Trap.mus", "trap"),
            ("Letter.txt", "good"),
            ("Études/One.mus", "good"),
        ] {
            fs::write(folder.0.join(file), contents).expect("a file");
        }
        let mut setup = Some(melodia_app::Setup {
            languages: vec!["en".to_owned()],
            saved: None,
            files: Box::new(Chosen(folder.0.clone())),
            backups: None,
            printers: None,
            readers: vec![melodia_app::Reader {
                extensions: &["musx", "mus"],
                read: Box::new(read),
            }],
            sounds: None,
            keyboards: None,
            interface_proof: false,
            test_build: None,
        });
        let mut window = Harness::builder()
            .with_size([1200.0, 800.0])
            .build_ui_state(
                move |ui, app: &mut Option<melodia_app::App>| {
                    let app = app.get_or_insert_with(|| {
                        melodia_app::App::new(ui.ctx(), setup.take().expect("one app"))
                    });
                    app.ui(ui);
                },
                None,
            );
        window.run();
        for label in [
            "File",
            "Convert Finale Files…",
            "Also the folders inside it",
            "OK",
        ] {
            window.get_by_label(label).click();
            window.run();
        }
        window.get_by_label_contains("3 of 5 files are converted");
        window.get_by_label("Broken.mus");
        window.get_by_label("Trap.mus");

        let results = folder.0.join("Converted 2");
        let names = |folder: &Path| {
            let files = fs::read_dir(folder).expect("the results");
            let mut names: Vec<_> = files
                .map(|file| name(&file.expect("a file").path()))
                .collect();
            names.sort();
            names
        };
        assert_eq!(
            names(&results),
            ["Song 2.melodia", "Song.melodia", "Études"]
        );
        assert_eq!(names(&results.join("Études")), ["One.melodia"]);
        assert_eq!(names(&folder.0.join("Converted")), [""; 0]);
        let old = fs::read(folder.0.join("Song.mus")).expect("the old file");
        assert_eq!(old, b"good");
    }
}

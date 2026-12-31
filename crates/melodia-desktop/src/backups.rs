//! Keeps copies of unsaved work in a folder of its own, for after a crash.

use std::{
    fs::{self, File},
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};

use melodia_app::{Backup, Backups, Inbox, Message};

use crate::files::{reason, replace};

enum Job {
    Find(Inbox),
    Keep(Backup, Inbox),
    Discard,
}

/// Does everything on one thread, in the order it was asked for.
pub(crate) struct Folder {
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Folder {
    pub(crate) fn new(folder: PathBuf) -> Self {
        let (jobs, todo) = channel();
        let thread = thread::spawn(move || work(&folder, &todo));
        Self {
            jobs: Some(jobs),
            thread: Some(thread),
        }
    }

    fn ask(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            // The thread only ends with this value.
            let _ = jobs.send(job);
        }
    }
}

impl Drop for Folder {
    /// Finishes what was asked for before the program ends.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Backups for Folder {
    fn find(&self, inbox: Inbox) {
        self.ask(Job::Find(inbox));
    }

    fn keep(&self, backup: Backup, inbox: Inbox) {
        self.ask(Job::Keep(backup, inbox));
    }

    fn discard(&self) {
        self.ask(Job::Discard);
    }
}

fn work(folder: &Path, todo: &Receiver<Job>) {
    let mut own = None;
    while let Ok(job) = todo.recv() {
        match job {
            Job::Find(inbox) => {
                own = find(folder, |about, contents| {
                    // A score that Melodia stumbles over must not keep it from
                    // starting.
                    let read = || inbox.recover(about, contents);
                    catch_unwind(AssertUnwindSafe(read)).unwrap_or(false)
                });
                if own.is_none() {
                    inbox.nothing_to_recover();
                }
            }
            Job::Keep(backup, inbox) => {
                if let Err(reason) = keep(folder, &mut own, backup) {
                    inbox.not_kept(reason);
                }
            }
            Job::Discard => {
                if let Some(copy) = own.take() {
                    copy.remove();
                }
            }
        }
    }
}

fn keep(folder: &Path, own: &mut Option<Place>, backup: Backup) -> Result<(), Message> {
    let written = (backup.write)("melodia")?;
    let place = match own {
        Some(place) => place,
        None => own.insert(Place::new(folder).map_err(|error| reason(&error))?),
    };
    replace(&place.file("json"), backup.about.as_bytes())
        .and_then(|()| replace(&place.file("melodia"), &written.contents))
        .map_err(|error| reason(&error))
}

/// Goes through the copies of programs that no longer run, the newest first,
/// until one can be read. Others stay where they are.
fn find(folder: &Path, read: impl Fn(&str, &[u8]) -> bool) -> Option<Place> {
    let files = fs::read_dir(folder).ok()?;
    let mut copies: Vec<_> = files
        .filter_map(|file| {
            let path = file.ok()?.path();
            let is_copy = path.extension().is_some_and(|ending| ending == "melodia");
            let time = fs::metadata(&path).and_then(|about| about.modified());
            is_copy.then_some((time.unwrap_or(UNIX_EPOCH), path))
        })
        .collect();
    copies.sort();
    copies.into_iter().rev().find_map(|(_, path)| {
        let place = Place::lock(path.with_extension("")).ok()?;
        let contents = fs::read(&path).ok()?;
        let about = fs::read_to_string(place.file("json")).unwrap_or_default();
        read(&about, &contents).then_some(place)
    })
}

/// Where a copy is. While its program runs, it holds a lock that the system
/// takes away when the program ends, however that happens.
struct Place {
    /// The path without an ending.
    path: PathBuf,
    lock: File,
}

impl Place {
    fn new(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let time = SystemTime::now().duration_since(UNIX_EPOCH);
        let time = time.unwrap_or_default().as_millis();
        Self::lock(folder.join(format!("{time}-{}", std::process::id())))
    }

    fn lock(path: PathBuf) -> io::Result<Self> {
        let lock = File::create(path.with_extension("lock"))?;
        lock.try_lock()?;
        Ok(Self { path, lock })
    }

    fn file(&self, ending: &str) -> PathBuf {
        self.path.with_extension(ending)
    }

    fn remove(self) {
        // The score goes first, because only that is ever offered.
        let _ = fs::remove_file(self.file("melodia"));
        let _ = fs::remove_file(self.file("json"));
        let lock = self.file("lock");
        drop(self.lock);
        let _ = fs::remove_file(lock);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use melodia_app::Written;

    use super::*;
    use crate::files::tests::Folder as TestFolder;

    fn backup(contents: &'static [u8]) -> Backup {
        Backup {
            about: String::from_utf8_lossy(contents).into_owned(),
            write: Box::new(|_| Ok(Written::new(contents.to_vec()))),
        }
    }

    /// The copies that a new program would offer, if it could read none.
    fn offered(folder: &Path) -> Vec<Vec<u8>> {
        let seen = RefCell::new(Vec::new());
        let found = find(folder, |about, contents| {
            assert_eq!(about.as_bytes(), contents, "they belong together");
            seen.borrow_mut().push(contents.to_vec());
            false
        });
        assert!(found.is_none());
        seen.into_inner()
    }

    #[test]
    fn only_a_crash_leaves_a_copy() {
        let folder = TestFolder::new("backups");
        let mut own = None;
        keep(&folder.0, &mut own, backup(b"1")).expect("a copy");
        keep(&folder.0, &mut own, backup(b"2")).expect("a newer copy");
        assert!(offered(&folder.0).is_empty(), "its program still runs");

        // A crash takes the lock away and nothing else.
        drop(own);
        // A program that another test starts at this moment shares the lock until
        // it runs.
        let copies = (0..100).find_map(|_| {
            let copies = offered(&folder.0);
            if copies.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            (!copies.is_empty()).then_some(copies)
        });
        assert_eq!(copies.unwrap_or_default(), [b"2"]);

        // The next program takes it over, and removes it in the end.
        let found = find(&folder.0, |_, _| true).expect("the copy");
        assert!(offered(&folder.0).is_empty());
        found.remove();
        assert!(folder.names().is_empty(), "{:?}", folder.names());
    }

    #[test]
    fn an_unreadable_copy_hides_no_other() {
        let folder = TestFolder::new("unreadable");
        for contents in [b"old", b"new"] {
            keep(&folder.0, &mut None, backup(contents)).expect("a copy");
            // Two copies in the same millisecond would have the same name.
            thread::sleep(std::time::Duration::from_millis(30));
        }
        let found = find(&folder.0, |_, contents| contents == b"old");
        let found = found.expect("the older one");
        assert_eq!(fs::read(found.file("melodia")).expect("a copy"), b"old");
        drop(found);
        assert_eq!(offered(&folder.0), [b"new", b"old"]);
    }

    #[test]
    fn nothing_is_there_at_first() {
        let folder = TestFolder::new("none");
        assert!(find(&folder.0.join("missing"), |_, _| true).is_none());
    }
}

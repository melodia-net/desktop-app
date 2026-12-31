//! Reads the sample files of finale-mus-reader, which are MIT licensed. Most
//! come in two versions: as an old Finale saved it, and as Finale 27 converted
//! it. Both must give the same notes.
//!
//! It needs the helper program and the samples, which building the helper
//! downloads. See `reader/README.md`. Without them it does nothing.

#![expect(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use melodia_finale::{Import, Reader};
use melodia_model::{Fraction, Pitch, StaffId, timed};

/// Every note: its measure, staff, time and pitch.
type Notes = Vec<(usize, usize, Fraction, Pitch)>;

fn notes(Import { document, .. }: &Import) -> Notes {
    let piece = &document.pieces[0];
    let place = |id: StaffId| piece.staves.iter().position(|staff| staff.id == id);
    let mut notes = Notes::new();
    for (index, measure) in piece.measures.iter().enumerate() {
        for (&staff, music) in &measure.music {
            let passages = music.layers.iter().flat_map(|layer| layer.passages());
            for entry in passages.flat_map(|(at, entries)| timed(at, entries)) {
                let pitches = entry.entry.notes.iter().map(|note| note.pitch);
                notes.extend(pitches.map(|pitch| (index, place(staff).unwrap(), entry.at, pitch)));
            }
        }
    }
    notes
}

fn files(folder: &Path, found: &mut Vec<PathBuf>) {
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else if path
            .extension()
            .is_some_and(|kind| kind == "mus" || kind == "musx")
        {
            found.push(path);
        }
    }
}

#[test]
fn old_files_give_the_same_notes_as_finales_own_conversion() {
    let Some(folder) = std::env::var_os("MELODIA_FINALE_SAMPLES") else {
        eprintln!("skipped: MELODIA_FINALE_SAMPLES is not set");
        return;
    };
    let reader = Reader::find().unwrap();
    let mut paths = Vec::new();
    files(Path::new(&folder), &mut paths);
    assert!(paths.len() > 1000, "only {} samples", paths.len());

    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let read: BTreeMap<PathBuf, Notes> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|first| {
                let mine = paths.iter().skip(first).step_by(threads);
                let read = |path: &PathBuf| {
                    let file = std::fs::read(path).unwrap();
                    let import = melodia_finale::import(&file, &reader)
                        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    (path.clone(), notes(&import))
                };
                scope.spawn(move || mine.map(read).collect::<Vec<_>>())
            })
            .collect();
        let results = workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap());
        results.collect()
    });

    let mut compared = 0;
    let mut different = Vec::new();
    for (path, old) in &read {
        let name = path.with_extension("musx");
        let converted = path
            .with_file_name("-finale27")
            .join(name.file_name().unwrap());
        if path.extension().is_some_and(|kind| kind == "mus")
            && let Some(new) = read.get(&converted)
        {
            compared += 1;
            if old != new {
                different.push(path.file_name().unwrap().to_owned());
            }
        }
    }
    let notes: usize = read.values().map(Vec::len).sum();
    println!(
        "{compared} pairs compared, {} files with {notes} notes read",
        read.len()
    );
    assert!(compared > 500 && notes > 1000);
    assert!(different.is_empty(), "different: {different:?}");
}

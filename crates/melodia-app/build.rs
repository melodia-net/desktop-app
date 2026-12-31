//! Collects the interface texts. Each language has a file of its name in
//! `locales` and a folder with a file for each feature, so that new files need
//! no list to be entered in.

use std::{env, error::Error, fmt::Write, fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=locales");
    let locales = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("locales");
    let mut code = String::new();
    for language in ["en", "fr"] {
        let mut files = vec![locales.join(language).with_extension("ftl")];
        for entry in fs::read_dir(locales.join(language))? {
            files.push(entry?.path());
        }
        files.retain(|file| file.extension().is_some_and(|extension| extension == "ftl"));
        files.sort();
        let name = language.to_uppercase();
        writeln!(code, "const {name}: &[(&str, &str)] = &[")?;
        for file in files {
            let feature = file.file_stem().unwrap_or_default();
            writeln!(code, "    ({feature:?}, include_str!({file:?})),")?;
        }
        writeln!(code, "];")?;
    }
    fs::write(Path::new(&env::var("OUT_DIR")?).join("locales.rs"), code)?;
    Ok(())
}

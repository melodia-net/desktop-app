# Contributing to Melodia

Thank you for helping. Musicians are as welcome as programmers: a clear report of what you expected on the page is worth a lot.

## Before you start

- Look for the feature in [the milestones](docs/plan/FEATURES-BY-MILESTONE.md) and name its ID, such as `ENT-03`, in your issue or pull request.
- For anything large, open an issue first so we can agree on the approach.
- Read the [architecture](docs/plan/ARCHITECTURE.md). It says which crate each job belongs to.

## Whose work you may use

Your contribution is published under the [MIT licence](LICENSE), so it must be yours to give.

- **Do not copy or translate code from GPL or LGPL programs**, such as MuseScore, LilyPond or Verovio, even in small pieces. Studying how they behave is fine.
- **Do not copy anything of Finale's**: icons, help text, templates, worksheets or sounds. Matching how it works is fine.
- Only add scores and fonts whose licence allows it, and record the source and licence beside the file.
- This applies to work made with AI tools too.

## Making a change

You need [Rust](https://rustup.rs). The right version installs itself. On Linux you also need the ALSA headers, for sound: `sudo apt install libasound2-dev`.

```sh
cargo run                                        # open Melodia
cargo run -- score.musicxml                      # open it with a score
cargo run -- --interface-proof                   # try unfinished parts of the interface
cargo test --workspace                           # run the tests
cargo fmt --all                                  # format
cargo clippy --workspace --all-targets           # lint
cargo deny check                                 # licences and crate boundaries
cargo build -p melodia-web --target wasm32-unknown-unknown
```

Finale files need a helper program in C++. Its [README](crates/melodia-finale/reader/README.md) says how to build it. Without it, Melodia opens everything else.

To see the interface without opening it, `cargo test -p melodia-app --test pictures -- --ignored` saves pictures in `target/pictures`. To check that it still draws fast enough, run `cargo test --release -p melodia-app --test speed -- --ignored --nocapture`.

`cargo deny` is a separate tool: `cargo install cargo-deny --locked`.

When a feature starts to work, set its **State** in [the milestones](docs/plan/FEATURES-BY-MILESTONE.md) in the same pull request. Leave the counts at the top as they are, because everyone would change the same lines. They are brought up to date now and then.

Keep pull requests small, with tests. The **Ready to merge** check must pass. The macOS check runs too, but it does not hold up a merge.

If `main` moved after the checks of your pull request began, and there is no conflict, you don't have to run them all again. Merge `main` into your branch on your own computer and run `cargo clippy --workspace --all-targets` and the tests of the crates that both sides changed. If they pass, merge the pull request as it is. Two changes can each pass alone and still not fit together. Every merge is checked in full on `main`, and if that fails, repairing `main` comes first.

When several open pull requests change the same files, the one with the lowest number goes first, if its checks are running or have passed. A higher one waits for it, for up to 15 minutes. Drafts and pull requests with failed checks do not hold up others, and urgent repairs go before everything.

This repository uses Git's SHA-256 format. You need Git 2.30 or newer, and some graphical Git programs cannot open it yet.

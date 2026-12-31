# Instructions for coding agents

Read [CONTRIBUTING.md](CONTRIBUTING.md) first. It has the commands and the rules on whose work may be used. The GPL and Finale rules there are absolute.

## Where things go

- [docs/plan/ARCHITECTURE.md](docs/plan/ARCHITECTURE.md) says which crate each job belongs to and why each technology was chosen. Change the document in the same pull request when a decision changes.
- Dependencies between crates point downwards. `deny.toml` lists the allowed directions.
- Only `melodia-app` builds interface elements. `melodia-desktop` and `melodia-web` stay thin.
- A tool or window keeps everything about itself in its own file in `crates/melodia-app/src`, and tells the app about it in the lists in `feature.rs`. Its menu actions and shortcuts are `OwnAction`s in that file. `lib.rs` and `action.rs` do not have to know it, and `menu.rs` only says where in a menu an action stands. Its pictures have a file in `crates/melodia-app/tests/pictures`.
- `melodia-model`, `melodia-edit`, `melodia-engrave`, `melodia-text` and `melodia-play` never touch windows, disks, clocks or sound cards, and must build for the web.
- Shared dependency versions belong in the root `Cargo.toml`.

## Rules that are easy to break

- Layout uses `Length`, never floating point, so that every platform makes the same pages. Convert to floating point only to draw.
- Musical time uses exact fractions, never floating point.
- Every change to a score goes through a command in `melodia-edit`, so that it can be undone.
- `.melodia` files hold the types of `melodia-model` as they are. A new or changed field needs its place in the sample in `crates/melodia-formats/src/melodia/tests.rs`, which also says how to renew the saved file.
- Interface text goes in `crates/melodia-app/locales`, in every language, never in the code. A feature has a file of its own there, such as `en/document-options.ftl` and `fr/document-options.ftl`, which is found by itself. The big `en.ftl` and `fr.ftl` only get shorter. The product name is `melodia_app::NAME`.
- Every control has a name for screen readers. Interface tests find controls by that name.
- Shortcuts follow [Finale's](docs/finale-features/keyboard-shortcuts.md).

## Traps

- Cargo cannot use a SHA-256 repository, such as this one, as a Git dependency.
- `actions/checkout` older than 6.0.3 cannot check this repository out.

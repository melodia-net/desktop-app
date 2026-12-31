# Melodia

A free, open-source music notation program that feels familiar to people who know Finale. It is written in Rust for Windows first, then Linux, macOS and the web.

**Melodia is at its very beginning.** It opens a window with an empty staff. The [roadmap](docs/plan/ROADMAP.md) shows what comes next.

## Try it on Windows

Download the installer from the [test build](https://github.com/melodia-net/desktop-app/releases/tag/test-build). It is made anew from every change and is not for real work yet.

## Run it from the source

Install [Rust](https://rustup.rs), then:

```sh
cargo run
```

On Linux you also need `libxkbcommon-x11` and a Vulkan driver.

## Read more

- [Roadmap](docs/plan/ROADMAP.md) and [features by milestone](docs/plan/FEATURES-BY-MILESTONE.md)
- [Architecture](docs/plan/ARCHITECTURE.md) and [licences of what we use](docs/plan/LICENSES.md)
- [Finale's features](docs/finale-features/feature-list.md), [its keyboard shortcuts](docs/finale-features/keyboard-shortcuts.md) and [opening its files](docs/finale-features/opening-finale-files.md)
- [Contributing](CONTRIBUTING.md)

## Licence

[MIT](LICENSE). Melodia is an independent project. It is not made or endorsed by MakeMusic, the owner of the Finale trademark.

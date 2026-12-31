# Melodia: licences

Checked on 31 December 2026 on crates.io and in the projects' own licence files. This is a technical reading, not legal advice.

## Melodia's own licence

**MIT**, chosen on 31 December 2026. Everything below allows it. It is the shortest and best-known permissive licence, and it matches the wish to use and include work freely.

What it means: anyone may use, change and include Melodia, even in a closed product, as long as they keep the copyright notice. It also means that no GPL code, such as MuseScore's, can come in.

## What we plan to include

| Part | Version | Licence | Fits MIT? |
| --- | --- | --- | --- |
| egui, eframe | 0.38.1 | MIT or Apache-2.0 | Yes |
| Parley | 0.14.0 | Apache-2.0 or MIT | Yes |
| HarfRust | 0.16.2 | MIT | Yes |
| vello_cpu | 0.5.0 | Apache-2.0 or MIT | Yes |
| wgpu | 31.0.1 | MIT or Apache-2.0 | Yes |
| kurbo | 0.13.2 | Apache-2.0 or MIT | Yes |
| krilla (PDF) | 0.8.2 | MIT or Apache-2.0 | Yes. Two of its parts are BSD-2-Clause and BSD-3-Clause |
| skrifa (reads fonts) | 0.50.0 | MIT or Apache-2.0 | Yes |
| lyon_tessellation (shapes on screen) | 1.0.23 | MIT or Apache-2.0 | Yes |
| png | 0.18.1 | MIT or Apache-2.0 | Yes |
| arboard (clipboard) | 3.7.0 | MIT or Apache-2.0 | Yes. On Windows it uses clipboard-win, under the permissive BSL-1.0 |
| AccessKit | 0.25.2 | MIT or Apache-2.0 | Yes |
| rfd (file dialogs) | 0.18.0 | MIT | Yes |
| serde, serde_json (settings) | 1.0 | MIT or Apache-2.0 | Yes |
| cpal (sound) | 0.18.2 | Apache-2.0 | Yes, with its notice. ASIO stays off |
| midir (MIDI devices) | 0.11.2 | MIT | Yes |
| midly (MIDI files) | 0.5.3 | Unlicense | Yes. No release since January 2023, so we may replace it |
| lewton (unpacks compressed sounds) | 0.10.2 | MIT or Apache-2.0 | Yes. Its `ogg` part is BSD-3-Clause. No release since 2021 |
| rtrb (passes commands to the sound thread) | 0.4.1 | MIT or Apache-2.0 | Yes |
| vst3 (bindings) | 0.3.0 | MIT or Apache-2.0 | Yes. Low-level bindings only, so the host is our work |
| clack-host (CLAP) | 0.2.0 | MIT or Apache-2.0 | Yes |
| quick-xml, zip | 0.43.0, 9.10.1 | MIT | Yes |
| docx-rs (Word files) | 0.4.22 | MIT | Yes, if it can place SVG pictures. Otherwise we write the few parts we need |
| image, image-webp | 0.25.10, 0.2.5 | MIT or Apache-2.0 | Yes |
| hyphenation | 0.8.4 | Apache-2.0/MIT | Yes. Last released in 2021. Check the licence of each language's patterns |
| fluent-bundle (translations) | 0.16.0 | Apache-2.0 or MIT | Yes |
| velopack (installer, updates) | 1.2.161 | MIT | Yes, but not used yet: it depends on a vulnerable `zip` |
| Inno Setup (Windows installer) | 6.7 | Inno Setup License | Yes. Free for this use; its author asks commercial users to buy a licence |
| musxdom, finale-mus-reader, smufl-mapping | pinned commits | MIT | Yes. They are in the Finale helper program |
| pugixml, zlib, blast | 1.15, pinned, 1.3 | MIT, zlib, zlib | Yes. In the same helper |
| flate2, serde, serde_json | 1.2, 1.0, 1.0 | MIT or Apache-2.0 | Yes |

A test project with a dozen of the core libraries type-checked for the web target. A few of the indirect dependencies there are MPL-2.0, which is fine to include unmodified. cargo-deny will block any new dependency whose licence is not on the approved list.

## Fonts

| Font | Licence | Note |
| --- | --- | --- |
| Bravura | OFL 1.1 | Reserved name: a modified copy needs another name |
| Leland | OFL 1.1 | Reserved name |
| Libertinus Serif | OFL 1.1 | Its own name is not reserved. "Linux Libertine", "Biolinum" and "STIX Fonts" are |
| Inter | OFL 1.1 | The interface's own text. In `crates/melodia-app/fonts` |
| Finale Maestro, Jazz, Broadway, Engraver, Ash, Legacy | OFL 1.1 | Reserved names for most. Source: Fedora's licence review |

The OFL allows bundling with any program, and scores or books made with the fonts have no restrictions. The fonts keep their own licence and cannot be sold by themselves. A display name such as "Finale Maestro" describes the font. Melodia must not suggest that MakeMusic endorses it.

## Sounds

| Source | Licence | Note |
| --- | --- | --- |
| MuseScore General 0.2.1, compact version | MIT, with CC0 and public-domain parts | In `crates/melodia-audio/sounds`, unchanged, with its licence and credits beside it. Ship that text with every installer |
| MuseScore General 0.2.1, full version | The same, with CC0 strings from VSCO 2 | 86 MB. Not included yet |
| VSCO 2 Community Edition | CC0 | A better free orchestra. Needs SFZ support |

## Allowed with care

| Item | Why |
| --- | --- |
| VST3 SDK | MIT since 3.8. Using the VST name or logo means following Steinberg's guidelines |
| VST2 | Not covered by that licence. Not supported |
| ASIO SDK | GPLv3 or Steinberg's own agreement. Not in our downloads |
| symphonia (audio decoding) | MPL-2.0. Fine unmodified |

## Not usable in an MIT Melodia

| Project | Licence |
| --- | --- |
| GeneralUser GS (sounds) | Free to use, but its author is not sure where every sample came from |
| MuseScore Studio | GPL |
| Partita, a young Rust notation editor | GPL-3.0-or-later |
| LilyPond | GPL |
| Verovio, and oxisynth | LGPL. Possible as separate libraries, but not needed |
| Denigma Online's default data for old `.mus` files | Taken from an installed Finale 27, and outside its MIT licence by its own notice. Melodia does not use it |
| The Finale 27 settings inside finale-mus-reader | To settle before the first release. It is an empty document that Finale 27 made ("New Document Without Libraries"), used for settings that old files leave out. The project publishes it under MIT. It holds settings and no music, artwork or libraries, but it does come out of Finale. We can replace it with settings of our own |
| ScoreTail | Not stated to be open source. Ideas only |
| Finale's code, icons, help text, templates and sounds | Property of MakeMusic or its suppliers |

Learning from how these programs behave is fine. Copying or translating their code, text or artwork is not.

# Opening Finale files

Companion to [feature-list.md](feature-list.md), features `IO-01` to `IO-06`. Checked 2026-12-31.

## Short answer

**Yes, Melodia can realistically open Finale files, new and old, and it can be an early feature.** The free `openmusx` project publishes MIT-licensed code for it, so the Finale version matters little.

## Which file comes from which Finale

| File | Made by | What is inside |
|---|---|---|
| `.musx` | Finale 2014, 2014.5, 25, 26, 27 | A zip package. The music is in `score.dat`, in an XML form called EnigmaXML |
| `.mus` | Finale 2012 and older | Closed binary format that changed several times |
| `.etf` | Older Finale, as an exchange file | Plain text form of the same data |
| `.ftmx` / `.lib` | Templates and libraries | Templates and libraries for the versions above |
| `.bak`, `.asv` | Backup and autosave copies (from general knowledge, not checked) | Usually the same format as the original |

The extension alone answers "2014 or later" or "2012 or earlier". The start of the file narrows an old one down further.

## The code we can use

| Project | Licence | Reads | Notes |
|---|---|---|---|
| [openmusx/musxdom](https://github.com/openmusx/musxdom) | MIT | `.musx` content | C++17 library by Robert G. Patterson, a well-known Finale plug-in author. Reads only, by design |
| [openmusx/finale-mus-reader](https://github.com/openmusx/finale-mus-reader) | MIT | **`.mus` from Finale 1.x to 2012** | C++20. Says it reads everything except ossias. Very new, so expect mistakes |
| [openmusx/denigma](https://github.com/openmusx/denigma) | MIT | Both | Converts to MusicXML and MNX. Also runs in the browser as [Denigma Online](https://github.com/openmusx/denigma-online) |
| [musx2mxl](https://github.com/joris-vaneyghen/musx2mxl) | MIT | `.musx` | Python converter to MusicXML |
| [finale-file-parser](https://github.com/jsawruk/finale-file-parser) | MIT | `.mus`, `.musx` | Python. Its page could not be opened; the licence is from GitHub's listing |
| [enigmaxml-documentation](https://github.com/Project-Attacca/enigmaxml-documentation) | MIT | n/a | Unofficial description of the format, unfinished |
| [fretnoyz/musx2musicxml](https://github.com/fretnoyz/musx2musicxml) | **None stated** | `.musx` | Written in Rust, but **do not use its code** without a licence |

**One trap:** Denigma Online uses extra data taken from an installed copy of Finale 27 to fill in defaults for old `.mus` files. Its own notice says that data is *outside* the MIT licence. Do not copy it into Melodia. The reader works without it, less exactly.

## Two ways to build it

1. **Through MusicXML:** Finale file, then denigma, then MusicXML, then Melodia. Quick, but MusicXML loses layout and many hand adjustments.
2. **Directly:** read the Finale data model and fill Melodia's own. More work, but keeps breaks, sizes, staff styles, linked parts and hand-placed items. This matters most for books.

**Recommendation:** use the first to have something working early, and aim for the second. The [architecture plan](../plan/ARCHITECTURE.md) wraps the C++ library in its own process. The MIT licence allows either, if the copyright notice is kept.

## Free Finale files for testing

Looked for files whose licence clearly allows use in an open-source project.

| Source | Files | Licence | Use it for |
|---|---|---|---|
| **[finale-mus-reader test files](https://github.com/openmusx/finale-mus-reader)**, folder `tests/evidence/` | Small `.mus`, `.etf` and `.musx` files from each supported Finale release, many with the same file converted by Finale 27, plus notes on origin | MIT. The project says they were made for it and released under its licence | **Best source.** Safe to include in Melodia's tests with the notice kept |
| [musxdom](https://github.com/openmusx/musxdom) test files | `.musx` fixtures | MIT, by the repository's licence; check for notes on single files | Reading `.musx` |
| [ChoralWiki (CPDL)](https://cpdl.org/wiki/index.php/ChoralWiki:Copyright) | Choral editions; some offer the Finale file too | Differs per edition. The CPDL licence is modelled on the GPL: free to copy and change, but changed versions must keep the same licence. Others are Creative Commons | Real music by many people. **Download and test locally; do not put in the repository** unless that edition's licence is permissive and is recorded beside it |

Looked at and **not cleared**:

- [Fontegara: A Working Kit 1](https://vicenteparrilla.itch.io/fontegara-musx) by Vicente Parrilla: six `.musx` files at a price you choose, including zero. The page states no licence, so ask the author first.
- PraiseCharts and similar shops: commercial.
- GitHub's code search showed only a handful of stray `.musx` files, inside file-identification tools, and no music collection.

The gap is large, real, permissively licensed scores. Files from volunteers, with permission, will fill it best.

## Also free to use: the Finale music fonts

The Finale fonts (Finale Maestro, Broadway, Jazz, Engraver, Ash) are under the **SIL Open Font License 1.1**, according to [Fedora's licence review](https://bugzilla.redhat.com/show_bug.cgi?id=2152347). Melodia can include them, so imported scores can keep their familiar look. Most have reserved names, so a modified version must be renamed.

## Sources

[Library of Congress on MUS](https://loc.gov/preservation/digital/formats/fdd/fdd000632.shtml) and [MUSX](https://loc.gov/preservation/digital/formats/fdd/fdd000631.shtml), [MuseScore's guide for Finale users](https://musescore.org/en/finale-to-musescore), [Scoring Notes' 2026 review](https://www.scoringnotes.com/meta/2026-a-year-in-review/), and the project pages above.

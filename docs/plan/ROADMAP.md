# Melodia: roadmap

Milestones have an order and an exit test but no dates, because milestone 0 is what will show the real pace. Each one from milestone 1 ends with something musicians can install and try.

| | Milestone | What musicians get | Features |
| --- | --- | --- | --- |
| 0 | Proofs | Nothing yet; the risky questions are answered | |
| 1 | Open and look | **First try: open your own Finale files, look, listen, print** | 60 |
| 2 | Write a piece | A song or piano piece from start to finish | 43 |
| 3 | Everyday work | Lyrics, chords, linked parts and page layout | 38 |
| 4 | Book | Music that goes neatly into Word, and separate pieces that become one book | 28 |
| 5 | Windows 1.0 | A stable public release and the website | 34 |
| 6 | Linux | | |
| 7 | macOS | | |
| 8 | Web edition | | |
| | After 1.0 | Specialist Finale features: VST3, HyperScribe, tablature, percussion | 50 |

A further 14 features come later still, and one, saving Finale's own files, is not planned. [FEATURES-BY-MILESTONE.md](FEATURES-BY-MILESTONE.md) places all 268 features from the [Finale feature list](../finale-features/feature-list.md). Windows 1.0 contains every feature that the list marks as needed for real work (T1) or for leaving Finale (T2). Those marks are our estimate until real scores correct them.

Linux, macOS and web builds compile from milestone 0, so they cannot drift. They are only released in this order.

## 0. Proofs

- Repository setup: workspace, AGENTS.md, licence, CI, contribution guide.
- Publish a test page from a SHA-256 repository to GitHub Pages.
- Read five or more real scores, old and new, from freely licensed sources and from volunteers, with the open Finale libraries. List what is missing.
- Draw one page of piano music with our own layout and compare it with Finale's PDF.
- Build the interface test: palette, dense dialog, 100-page scrolling.
- Measure MIDI and sound delay on a real Windows computer.
- Host one VST3 instrument in a separate process. Not needed for 1.0, but it shapes the audio design.

**Done when** each question has a yes, or a chosen fallback.

## 1. Open and look

The largest milestone, because it contains the engraving engine. It has three steps, each worth showing:

- **1a. One page.** A simple piano piece from MusicXML, drawn well and exported to PDF (ENG-01, ENG-05 to ENG-08, IO-08).
- **1b. Finale files.** `.mus` and `.musx` with their page breaks, sizes and hand-placed items, and a report of what needs checking (IO-01 to IO-03, ENG-11).
- **1c. A real program.** Scroll View, Page View, printing, playback with a moving cursor, saving as `.melodia` and MusicXML, and a Windows installer (UI-10, UI-11, PAG-12, PLY-01 to PLY-03, IO-06, IO-16).

The document model is designed for the whole list here, even where the tools come later: several pieces in one document (BOOK-01), linked parts (PRT-01), four layers (ENT-13), staff styles by region (SCO-06), and hand-made offsets that survive a new layout (ENG-11).

**Done when** ten real scores open without a crash, read correctly beside Finale's own PDFs, and print well.

## 2. Write a piece

- Setup Wizard and ScoreManager (APP-02, SCO-01, SCO-02).
- Finale's tool palette, menus that follow the tool, and handles on every object (UI-01, UI-04, UI-08).
- Simple Entry and Speedy Entry by mouse, keyboard and MIDI (ENT-01 to ENT-06), with Finale's shortcuts and metatools as the default (KEY-02 to KEY-09).
- Selecting, copying and transposing (EDT-01, EDT-02, EDT-07).
- Articulations and expressions (MRK-01, MRK-04). Slurs and hairpins are drawn from milestone 1 and become editable here.
- Undo history, autosave and crash recovery (APP-08, APP-09).

**Done when** a Finale user writes and prints a complete two-page piece without needing Finale.

## 3. Everyday work

- Lyrics and chord symbols (TXT-07 to TXT-09, TXT-13).
- Linked parts with their own layout (PRT-01 to PRT-04).
- Staff attributes and staff styles (SCO-05, SCO-06).
- Page layout by hand, Special Tools and Document Options (PAG-04 to PAG-09, ENG-10, OPT-01 to OPT-06).
- Articulation and expression designers (MRK-02, MRK-05, MRK-06).
- Graphic export of a page or a selection (IO-09), which already helps with books.

**Done when** a Finale user works in Melodia for a month and we have fixed what sent them back to Finale.

## 4. Book

Many books are made as one file per piece, then put together in Word. Melodia makes that way of working smooth first, and then offers to make the whole book itself.

- **4a. Into Word.** Export pages or short excerpts to a Word document as sharp pictures at their true size (IO-17, BOOK-09). After a correction, one command exports everything again under the same names, ready to replace (BOOK-10). Markdown with linked pictures (IO-18). PDF, SVG, PNG, WebP, TIFF and JPEG arrive before this, in milestones 1 and 3 (IO-08, IO-09).
- **4b. Separate files, one look.** Shared page setup, fonts and styles that can be changed in one place, facing-page margins, and any starting page number (BOOK-03, BOOK-04, BOOK-07, APP-04, APP-05, OPT-08, OPT-09). A whole folder of Finale files can be converted at once (IO-04).
- **4c. From files to a book, without Word.** An ordered list of files with page numbers that run on, exported or printed as one book, while each file keeps its own layout (BOOK-14). Title pages, running heads, and an automatic contents page and index (BOOK-02, BOOK-05, BOOK-06, BOOK-12). Print-ready PDF and a proofreading check (BOOK-11, BOOK-13).
- **4d. One document.** Several pieces in one document, and joining existing files (BOOK-01, MRG-01).

In Word and Markdown the music is a picture. It prints sharply, but notes are changed in Melodia and exported again.

**Done when** a real chapter of a music book is made with Melodia, with or without Word, and accepted by whoever prints it.

## 5. Windows 1.0

- The remaining T2 features, such as the mixer, swing, MIDI and audio export, cross-staff beaming, and bulk changes.
- Translations, screen-reader and keyboard-only use (APP-14, APP-15).
- Speed targets met on an ordinary laptop.
- Signed installer, automatic updates and a stable file format promise.
- User guide with a "Coming from Finale" chapter (APP-17).
- Website with downloads, on GitHub Pages.

**Done when** a public beta runs for a period with no lost work and no open serious bugs.

## 6 to 8. Linux, macOS, web

- **Linux:** Flatpak and AppImage, PipeWire and JACK, printing.
- **macOS:** menu bar, signing and notarisation, Core Audio. Needs an Apple developer account and a real Mac for testing.
- **Web:** installable, works offline, files stay on the user's device. A read-only viewer could appear much sooner, because the same code runs in a browser from milestone 1.

## After 1.0

The 50 T3 features complete Finale parity for specialist work: VST3 instruments, Human Playback, HyperScribe, tablature, percussion maps, ossias, figured bass, Studio View and scripting. They can move ahead of 1.0 when enough users need one of them. Live recording stays after 1.0.

## How we work

- The Finale feature list is the master checklist. Every feature has a milestone and a state in [FEATURES-BY-MILESTONE.md](FEATURES-BY-MILESTONE.md): planned, started, working, polished or deliberately left out.
- One issue and one small pull request per piece of work, each with tests.
- Engraving, editing, interface, sound and formats can progress in parallel after milestone 0, because they meet only at agreed boundaries.
- Feedback from musicians decides the order inside a milestone.

## How you can help

- Finale scores, old or new, that you wrote and are willing to share for testing. Say whether they may be published. Private scores never go into a public repository.
- For each, a PDF exported from Finale, so we can compare our pages with the original.
- The ten things you do most in Finale.

Tests only use scores whose licence allows it. Each file's source and licence is recorded beside it.

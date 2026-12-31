# Melodia: architecture plan

Checked on 31 December 2026. Items marked **(to prove)** are decisions that a short experiment in milestone 0 must confirm. Licences are in [LICENSES.md](LICENSES.md), and the order of work is in [ROADMAP.md](ROADMAP.md).

## The plan in short

- One Rust core holds the music, the editing, the page layout, the playback and the files. Windows, Linux, macOS and the web all use it.
- We build our own engraving engine, because the way music is placed on the page, and how a person can nudge every part of it, is what makes Finale feel like Finale.
- We depend on others for text shaping, PDF, graphics, sound devices, synthesis and reading Finale's files.
- The interface uses egui, kept in one replaceable layer.
- Existing Finale files, both `.musx` and the older `.mus`, are read early through MIT-licensed open-source libraries.

## Principles

1. **One picture.** Layout produces a list of drawing instructions. Screen, print, PDF, SVG and images all draw that same list, so the paper matches the screen.
2. **The same score gives the same pages everywhere.** Layout is calculated in whole-number units, so Windows and a browser cannot round differently.
3. **Every change is a command.** Menus, tools, MIDI input, scripts and tests all use the same commands, which gives unlimited undo and crash recovery.
4. **The core never knows about windows, disks or sound cards.** Those are added around it.
5. **Files outlive software.** The format is documented, versioned and readable without Melodia.

## Structure

One Cargo workspace, in the `desktop-app` repository:

| Crate | Job |
| --- | --- |
| `melodia-model` | The score: measures, entries, layers, voices, staves, groups, expressions, lyrics, linked parts, document options |
| `melodia-edit` | Commands, undo and redo, selection, clipboard, filters, transposition |
| `melodia-engrave` | Spacing, beams, stems, slurs, collisions, systems and pages. Produces drawing instructions. `Layouter` lays out only the systems that an edit changed |
| `melodia-text` | Fonts, shaping and lyric hyphenation (Parley, HarfRust) |
| `melodia-render` | Draws to PDF (krilla), SVG, PNG, WebP, TIFF, JPEG, Word files and printers. The app draws the same instructions on screen, as triangles that egui can show |
| `melodia-play` | Turns a score into a performance: tempo, dynamics, swing, repeats, human feel |
| `melodia-audio` | Sound output, synthesizer, mixer, plug-in host connection |
| `melodia-midi` | MIDI devices, recording and quantising, MIDI files |
| `melodia-formats` | `.melodia`, MusicXML, MNX and Markdown |
| `melodia-finale` | Reads `.musx` and `.mus`. The only place with C++ |
| `melodia-app` | Tools, palettes, dialogs, shortcuts and settings, shared by desktop and web |
| `melodia-desktop`, `melodia-web` | Thin programs for each platform |
| `melodia-cli` | Batch convert, print, check and play into sound files. Also used by the tests |
| `melodia-delay` | A separate small program that measures the delay from a key to its sound on a real computer |

The model must support these from its first version, because they are the hardest to add later: several pieces in one document, styles shared between separate files, linked parts, four layers with two voices each, staff styles by region, and hand-made offsets that survive a new layout.

Dependencies only point downwards. `deny.toml` lists which crate may use which, and CI checks it.

## Decisions

### Engraving: our own engine

| Option | Verdict |
| --- | --- |
| **Our own, in Rust** | **Chosen.** The largest and most important part of the project |
| Verovio | Mature, but LGPL, written in C++, and made to render finished files rather than to be edited by hand |
| MuseScore's engine | GPL. Its code cannot go into an MIT project |
| LilyPond | GPL, and compiles text rather than responding to a mouse |

We can study published engraving practice and compare our pages with what those programs print. We do not copy or translate their code, and AI sessions must not either. This rule goes into AGENTS.md.

Internal positions use 1/64 EVPU, the same unit that Finale uses for its finest measurements (an EVPU is 1/288 inch). Imported positions therefore keep their exact values, and the familiar units can appear in the dialogs. Musical time uses exact fractions, so tuplets never drift.

### Music fonts

Everything uses SMuFL, the standard layout for music fonts. We bundle Bravura, Leland and **Finale Maestro**. MakeMusic released its Finale fonts under the Open Font License, so scores can keep the look Finale users know. The handwritten Finale Jazz and Broadway are available under the same licence. Titles, tempo marks and other words are in Libertinus Serif until a score names its own text font.

### Interface: egui

| Toolkit | Version | Licence | For | Against |
| --- | --- | --- | --- | --- |
| **egui** | 0.38.1 | MIT/Apache | Desktop and web from the same code; screen-reader support on desktop by default; quick to build dense palettes and dialogs; used in demanding products | Not native-looking until we style it; breaking releases; weak accessibility on the web |
| Slint | 1.19.1 | GPL, royalty-free or paid | Stable 1.x; polished | Not a plain permissive licence; not recommended for general web apps |
| Tauri | 2.13.1 | MIT/Apache | Real web interface, strong accessibility | Most of the interface would not be Rust; no browser target of its own; depends on the system web view |
| Iced | 0.14.0 | MIT | Clean design | No screen-reader support in the stable release |
| GPUI | 0.3.0 | Apache | Very fast; powers the Zed editor | Young outside Zed; accessibility was unreleased when last surveyed |
| Xilem | 0.5.0 | Apache | Promising | Still experimental |

The score area is our own renderer in every case, so the toolkit only draws what surrounds it. If egui ever stops being good enough, Tauri is the fallback and the core does not change.

We tried egui before committing to it, with real tool palettes, a dialog as dense as Finale's Document Options and a 100-page orchestral score. `cargo run -- --interface-proof` opens it.

| Question | Result |
| --- | --- |
| Is scrolling smooth? | Yes. With a quartet of 51,200 notes, 99 of 100 frames need less than 3 ms of the 16.7 ms that a frame may take, and less than 7 ms while zooming on a 4K screen. Pages are only stretched while the zoom moves, and get sharp once it stops. The graphics card's time is not measured |
| Do screen readers get enough? | Yes, as far as a program can check. On Windows, every change finds, reads and presses controls through UI Automation, as Narrator does. Nobody has listened to Narrator itself yet |
| Do accented letters arrive? | Yes. Every change types é and ê on a French Windows keyboard, and switches keyboards. Ctrl+Alt with a letter needed a fix of ours, in `melodia-desktop` |
| Does it work without a mouse? | Yes, palettes and dialogs included |
| Does it fit small and large screens? | Yes in tests at different sizes and scales. Real Windows scaling and a second monitor of another scale still need a person to look |

The look is new: our own name, icons and artwork. What stays familiar is how it works: the tool palettes, Simple Entry and Speedy Entry, the keyboard shortcuts, the names of menus and dialogs, Scroll View, Page View and Studio View.

### Editing

- An `Editor` holds the open score. A command either does all of its work or refuses and changes nothing.
- Undo keeps the measures and lines that a step replaced, not copies of the whole score. That makes it exact for every command, old and new, and small enough to have no limit.
- Each step names the measures that changed, so that only those need to be laid out and drawn again.
- To change entries, a voice is read as a tree in which a tuplet holds its notes. A tuplet is therefore always full, and time inside it stays exact.
- What typing a key means in Simple Entry and Speedy Entry is decided in `melodia-edit` too, so that it is tested without a window and is the same on the web.

### Playback

- WASAPI output on Windows through cpal.
- Our own SoundFont synthesizer, in `melodia-audio`, which also runs in the browser. We tried rustysynth, but it leaves out modulators, the part of a SoundFont that says what striking a key harder does. MuseScore General depends on them: without them, its loud piano notes come out softer than its quiet ones. Ours follows the published SoundFont 2.04 specification and unpacks only the notes that a score uses.
- The cursor follows what is heard: the sound card reports its delay, and the position takes it into account.
- Default sounds are the compact version of the MuseScore General SoundFont (40 MB), whose parts are MIT, CC0 or public domain. The full version (86 MB) has better string sections, and can be offered as a download.
- VST3 instruments on desktop, after 1.0. Steinberg moved VST3 to the MIT licence in version 3.8, so this is now open to us. Plug-ins run in a separate process, so a crashing instrument cannot take the score with it.
- CLAP plug-ins can follow through the same host.
- ASIO is off in our downloads, because its SDK is GPL or proprietary. WASAPI covers normal use. We can revisit this if real audio interfaces need it.

### MIDI input

midir supports MIDI devices on all three systems. The target is under 10 ms from the key press to our code and under 20 ms to the sound, measured on Windows hardware **(to prove)**. MIDI has its own thread, never the interface's. Windows 11's new MIDI service gives existing apps its improvements without changes.

Melodia listens to every keyboard that is plugged in, so there is nothing to choose before playing. The systems have no common way to tell when one comes or goes, so `melodia-midi` looks twice a second. On macOS, whether it finds keyboards that are plugged in after the start still has to be tried on a real Mac. A keyboard that is unplugged lets go of its keys.

Played keys go from the MIDI thread straight to the sound thread, with the instrument of the staff that someone writes on. The interface only opens the sound card with the first key, and closes it after a minute without any, because some cards serve only one program at a time. Keys are silent while another window is in front.

### Files

| Format | Plan |
| --- | --- |
| `.melodia` | Our own: a ZIP with readable, versioned JSON plus images. Safe saves, automatic backups and crash recovery |
| `.musx`, `.mus` | Read only. See below |
| MusicXML 4 | Read and write, from milestone 1. The bridge to Dorico, MuseScore and Sibelius |
| MNX | Read and write once it settles. The W3C group is still changing it, so it is not our own format |
| MIDI files | Read and write |
| PDF, SVG, PNG, WebP, JPEG, TIFF, EPS | Write. Needed for the book work |
| Word (`.docx`) | Write. Each page of music goes in as an SVG drawing with a PNG copy for older versions of Word, at its true size and without the white around it. The paper and margins of the Word page follow the score, so both look alike. The drawing uses only plain shapes, because Word knows less of SVG than browsers do. It is not editable as notes there. Checked against the published schema and in LibreOffice; how Word itself shows and prints it is still **(to prove)** |
| Markdown | Write. Titles and lyrics as text, with links to pictures of the music beside it |

The app remembers which files it made from a score, and how, so that one command makes them all again after a correction. That list is in the settings of this computer and not in the score, because it holds paths, and exporting must not count as a change to the score. It works for Finale files too, which are never written.

A whole folder of Finale files is converted by the program around the app, one file after the other on another thread. The results go into a new folder inside, so nothing that exists can be lost, and a file that fails is listed and does not stop the others.

Work that is not saved is copied to the user's own data folder ten seconds after a change, by the program around the app. Each running program locks its copy, so a copy without a lock was left by a crash, and the next start offers it.

**Sharing with other programs.** MusicXML is the open format that other notation programs, on the desktop and the web, read today, so any score can be saved as MusicXML. What it cannot hold is counted, as with Finale files. `.melodia` exists because MusicXML cannot hold everything, such as shared styles and all the layout choices. Its JSON is the score model itself, under the same names and with a version number, so nothing is lost and other programs can read it. A test compares it with a saved file, so the format cannot change unnoticed.

**Finale files.** [finale-mus-reader](https://github.com/openmusx/finale-mus-reader) (MIT) says it reads `.mus` files from Finale 1 to 2012, with ossias the only score content it does not yet read. [musxdom](https://github.com/openmusx/musxdom) and [denigma](https://github.com/openmusx/denigma) (both MIT) cover `.musx` and already run in browsers. We read their document model directly rather than converting through MusicXML, because that keeps manual positions, page layout and staff styles.

The C++ is a small helper program, `melodia-finale-reader`, in `crates/melodia-finale/reader`. It gets a file on its standard input and answers with JSON on its standard output. It has a memory limit and a time limit, and it opens no files itself, so a damaged file can stop the helper but not Melodia. Rust unpacks `.musx`, runs the helper and turns the answer into the model. What does not fit the model is counted in a report.

Every one of about 1,100 sample files in finale-mus-reader can be read, from Finale 1 to 27. In the 547 that exist both as `.mus` and as Finale 27's own conversion, all pitches and times are the same. Those files are tiny, so 55 scores and 7 blank templates by one composer were tried too, from solo parts to an orchestral score of 37,000 notes. All of them open, no note is missing, and every note starts when it does in Finale. How they look on the page is still **(to prove)**. Known gaps: curves made by hand for slurs over two systems become automatic, ossias and older page layouts are not read from `.mus`, and fretboards are not brought over yet, and of the changes made only in a linked part, only moved or hidden marks and moved lines and slurs are.

### Print and PDF

PDFs have embedded fonts and true black for staves and notes. Printing on Windows draws the same instructions at the printer's full resolution, through GDI: every printer driver takes it, and it needs no extra library. The app shows the dialog, and `melodia-desktop` hands the pages to `melodia-render`, which owns everything that talks to the printer. Browsers print the PDF. Book work needs exact page sizes, facing pages, and single excerpts exported with tight margins and transparent backgrounds for Word or a page-layout program.

### Accessibility and languages

- Full keyboard use, visible focus, high contrast and scalable interface text.
- The score is described to screen readers in musical words, such as "measure 5, beat 2, C sharp quarter note".
- Text lives in translation files from the first day. English and French come first.

### The web version

It shares everything except the outer shell. Browsers impose limits that we cannot remove:

- VST instruments cannot run in a browser. The built-in sounds are used.
- Safari has no Web MIDI, so MIDI keyboards work in Chrome, Edge and Firefox only.
- Saving straight back to a file works in Chrome and Edge. Firefox and Safari download a copy instead.
- egui draws to a canvas, so screen readers get little. If the web version becomes someone's main tool, it should get a proper HTML shell over the same core.

## Repositories and SHA-256

A note on the name: this is SHA-256, and it is a fingerprint for detecting changed history rather than encryption. Public repositories remain readable by everyone.

All four repositories really are SHA-256; checked by the format of their commit IDs. GitHub opened this as a **public preview on 3 December 2026**, so details may still change.

| Part | State |
| --- | --- |
| Clone, fetch, push | **Works.** Tested with Git 2.43. Needs 2.30 or newer |
| GitHub Actions | **Works.** Tested with `actions/checkout` 7.0.1 on Windows and Linux. Versions before 6.0.3 stop with an error |
| VS Code | Version 1.150 or newer |
| GitHub Desktop | Incomplete |
| Building with Cargo inside the repository | **Works.** Tested with Cargo 1.100.1 |
| Cargo Git dependency *on* a SHA-256 repository | **Fails.** Tested with Cargo 1.100.1: `unknown object format 'sha256'`. Using the Git command line instead also fails |
| GitHub Pages | **Works** when a workflow builds and deploys the site. Tested on 31 December 2026 with `website-homepage`. Publishing straight from a branch was not tested |
| Dependabot | **Unknown.** I found no statement either way. To be tested |
| Changing later | A repository can never switch. It would have to be recreated with new commit IDs |

**Recommendation: keep SHA-256.** The cost is that one Melodia repository cannot pull Rust code from another through Git. The layout avoids it:

- `desktop-app` holds all the Rust code, including the web program. No separate library repositories.
- `website-app` holds the web deployment. Its workflow checks out a tagged version of `desktop-app` beside it, builds it and publishes it.
- `website-homepage` holds the presentation site.
- `.github` holds the organisation profile and shared templates.
- If others want our crates later, we publish them on crates.io, which does not use Git.

Pages accepts SHA-256 repositories, so the website is published straight from `website-homepage`: <https://melodia-net.github.io/website-homepage/>.

## Quality

**Tests.** Unit and property tests for the model and for undo; page-image comparisons for engraving; round trips for every format; damaged-file tests for every importer; interface tests by accessible name; and a set of real scores whose licence allows it.

**Speed targets** on an ordinary Windows laptop, to be confirmed in milestone 0:

| Action | Target |
| --- | --- |
| Start to usable window | Under 1 second |
| Note entered to shown | Under 16 ms |
| Open a 100-page orchestral score | Under 2 seconds |
| Scrolling | 60 frames per second |

**CI.** Required before merging: formatting, Clippy, tests on Windows and Linux, the web build, and licence checks with cargo-deny. macOS builds and tests run on every change in a separate, non-required workflow. A failure on `main` opens or updates one issue, which we fix afterwards. Standard GitHub runners are free for public repositories.

**Windows test build.** Code on `main` that passed CI becomes an unsigned installer, tried on a Windows machine and published as the `test-build` pre-release, always at the same address. It is made with Inno Setup from `packaging/windows`, which needs nothing inside the program.

**Automatic updates (APP-16).** Not before the installer is signed, because a program that replaces itself must know that the new one is genuine. How depends on where 1.0 is published:

- **Microsoft Store:** it updates programs itself, so nothing is needed in Melodia.
- **Signed installer of our own:** Velopack downloads and installs updates. Its stable version 1.2.161 depends on a `zip` release with published vulnerabilities. A preview of 1.3 uses a newer one, so wait for 1.3.

Until then, a newer test build is installed by hand over the older one.

**Installers.** A signed Windows installer with automatic updates. Unsigned apps get a strong Windows warning. The options are the Microsoft Store (free, no warning) and SignPath Foundation (free for open-source projects, by application). Microsoft's own signing service accepts individuals only in the USA and Canada. New signatures outside the Store still see warnings until they build a reputation. macOS will need a paid Apple developer account.

**AGENTS.md** covers the structure, commands, quality rules, the clean-code rule on GPL projects, and the rule against copying Finale's artwork or text.

## What is not realistic, and what to do instead

| Wish | Reality | Instead |
| --- | --- | --- |
| Everything in Finale 27.4.1 | It grew over more than 30 years. Full parity is a long road | Put everyday work first, then widen. Each release is useful by itself |
| Pages identical to Finale's | Its spacing and slur rules are not published | Keep every manual position on import, use the same font, and compare with PDFs exported from Finale |
| Saving `.musx` | The format is private, and the open libraries only read it | Export MusicXML |
| Finale's bundled Garritan sounds | Commercial, and not ours to share | Free sounds, plus the user's own VST3 instruments |
| Finale plug-ins | They need Finale itself | Rebuild the useful ones, then add scripting |
| SmartMusic and scanning printed music | Separate products or research problems | Leave out of 1.0 |

## Risks

| Risk | Answer |
| --- | --- |
| Engraving takes longer than anything else | It starts first and has its own tests. The viewer in milestone 1 proves it on real scores |
| The Finale readers miss something | Try real files in milestone 0, and report or fix problems upstream |
| egui does not feel good enough on real computers | The interface proof passed its tests. Someone still has to try Narrator, screen scaling and two monitors on Windows. Tauri is the fallback |
| GitHub changes the SHA-256 preview | Regular mirror backup |

## Finale itself

MakeMusic stopped developing and selling Finale on 26 August 2024 and ended support a year later. Activation still works "for the foreseeable future", without a fixed end. Finale users should do three things now, whatever happens with Melodia:

1. Keep a copy of the Finale installer and their licence details.
2. Export every important score to MusicXML and to PDF.
3. Back up the original files.

## Sources

[GitHub: SHA-256 preview](https://github.blog/changelog/2026-12-03-sha-256-git-repositories-are-now-in-public-preview/) · [GitHub Docs: repositories](https://docs.github.com/en/repositories/creating-and-managing-repositories/about-repositories) · [Tool support for SHA-256](https://thelazybyte.com/blog/git-tools-that-support-sha-256-repositories/) · [Mergify's SHA-256 test](https://mergify.com/blog/github-sha-256-repositories) · [Rust GUI survey data](https://github.com/GoldStrikeArch/rust-gui-desktop-ecosystem-state/blob/main/report/data/stack-rows.md) · [Rust GUI versions, December 2026](https://gpui-starter.freeoxide.com/blog/rust-gui-frameworks-comparison-2026/) · [Finale Sunset FAQ](https://makemusic.zendesk.com/hc/en-us/articles/25843888130839) · [VST3 licence](https://steinbergmedia.github.io/vst3_dev_portal/pages/VST+3+Licensing/VST3+License) · [ASIO licence](https://librearts.org/2025/11/steinberg-relicenses-vst3-and-asio/) · [Windows 11 MIDI](https://blogs.windows.com/windowsexperience/2026/02/17/making-music-with-midi-just-got-a-real-boost-in-windows-11/) · [MNX meeting, September 2026](https://www.w3.org/community/music-notation/2026/09/08/mnx-specification-working-group-meeting-september-8-2026/) · [Web MIDI support](https://caniuse.com/midi) · [File access support](https://caniuse.com/native-filesystem-api) · [Windows signing options](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options) · [SignPath terms](https://signpath.org/terms) · [Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)

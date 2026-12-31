# Finale v27.4 feature list for Melodia

A checklist of what Finale does, so Melodia can match it. Written 2026-12-31. Companion files: [keyboard-shortcuts.md](keyboard-shortcuts.md) and [opening-finale-files.md](opening-finale-files.md).

## How to read it

Every feature has a **stable ID** (for example `ENT-03`). IDs are never reused or renumbered; new features take the next free number in their group.

**Tier: how much it matters.** Tiers assume musicians who write and print their own scores, and some who make music books. Real scores should correct this.

| Tier | Meaning |
|---|---|
| **T1** | Needed before anyone can do real work in Melodia |
| **T2** | Needed before a Finale user can stop using Finale, including for books |
| **T3** | Completes Finale parity for demanding or specialist use |
| **T4** | Rarely used, or better done later |
| **X** | Not realistic, or not worth copying. See [What we should not copy](#what-we-should-not-copy) |

**Size: rough difficulty.** S = days, M = a week or two, L = several weeks, XL = months or never quite finished. These are estimates to order work, not commitments.

**Source:** `27` = Finale v27 manual. `12` = Finale 2012 manual, where the matching v27 page was not read. `*` = general knowledge of Finale, not checked in a manual page; confirm it before building. Sources are listed at the end.

## Five things that shape everything

1. **Opening existing files comes first** (`IO-01`, `IO-02`). There is now permissively licensed code that reads Finale files from version 1 to 27, so this is realistic early.
2. **The document model is the hardest thing to change later.** Finale keeps linked parts, four layers, per-region staff styles, measure-, note- and page-attached objects, and manual offsets on nearly everything. Design for all of them from the start, even where the interface comes later.
3. **Engraving quality is the real product.** Spacing, beams, slurs, ties, accidentals and collisions decide whether a musician trusts the page.
4. **Muscle memory is a feature.** The tool palettes, number-key lengths, metatools and handles are what make it feel like Finale.
5. **Books are where Melodia can beat Finale.** Finale has no real notion of a book with many pieces. See `BOOK`.

---

## APP: application, documents and setup

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| APP-01 | Launch window: new, open, recent, templates | T2 | S | 27 |
| APP-02 | Setup Wizard: ensemble or template and document style, instruments and order, title and composer details, key, time, tempo, pickup | T1 | M | 27 |
| APP-03 | New default document, and new blank document without libraries | T1 | S | 27 |
| APP-04 | Templates for common ensembles, and saving your own | T2 | M | 27 |
| APP-05 | Document styles: a reusable look (fonts, spacing, libraries) applied to any new piece | T2 | M | 27 |
| APP-06 | Several documents open at once, and several windows on one document | T2 | M | 27 |
| APP-07 | Save, Save As, Save All, Revert, recent files | T1 | S | 27 |
| APP-08 | Autosave, backup copies and recovery after a crash | T1 | M | 27, 12 |
| APP-09 | Deep undo and redo with a visible history list | T1 | M | 27 |
| APP-10 | File info: title, subtitle, composer, arranger, lyricist, copyright, description, dates | T1 | S | 27 |
| APP-11 | Preferences: new, open, save, view, edit, folders, display colours, palettes and backgrounds, playback | T2 | M | 27 |
| APP-12 | Measurement units (inches, centimetres, points, picas, spaces, EVPUs) typed into any field | T1 | S | 27 |
| APP-13 | Light and dark interface, scaling for high-resolution screens | T1 | M | beyond Finale |
| APP-14 | Interface in several languages, English and French first | T2 | M | beyond Finale |
| APP-15 | Screen-reader, keyboard-only and high-contrast use | T2 | L | beyond Finale |
| APP-16 | Automatic updates | T2 | S | 27 |
| APP-17 | Manual, quick reference and tutorials, with a "coming from Finale" guide | T2 | M | 27 |
| APP-18 | Data checks: file integrity, deleted items, font repair, file statistics | T3 | M | 27, 12 |

## UI: palettes, views and navigation

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| UI-01 | **Main Tool palette**, same tools, names and order of ideas as Finale: Selection, Staff, Key Signature, Time Signature, Clef, Measure, Simple Entry, Speedy Entry, HyperScribe, Tuplet, Smart Shape, Articulation, Expression, Repeat, Lyrics, Chord, Text, Resize, Page Layout | T1 | M | 27 |
| UI-02 | Advanced Tools palette: Special Tools, Note Mover, Graphics, MIDI, Ossia | T2 | S | 27 |
| UI-03 | Navigation palette: Hand Grabber and Zoom | T1 | S | 27 |
| UI-04 | A menu that changes with the chosen tool | T1 | M | 27 |
| UI-05 | Simple Entry, rests, Smart Shape, Special Tools, file, edit, view and layout palettes | T1 | M | 27 |
| UI-06 | Palettes that float, dock, hide and can be customised, with saved arrangements | T2 | M | 27 |
| UI-07 | Status bar that tells you what the current tool expects | T1 | S | 27 |
| UI-08 | Handles on every object for selecting, dragging, nudging and double-clicking to edit | T1 | L | 27 |
| UI-09 | Right-click menus suited to the object | T1 | M | 27 |
| UI-10 | **Scroll View:** one endless system for entry | T1 | M | 27 |
| UI-11 | **Page View:** real pages, singly, side by side or in rows | T1 | M | 27 |
| UI-12 | Studio View: scroll view with mixer controls beside each staff | T3 | M | 27 |
| UI-13 | Zoom presets, fit width, fit page, custom levels | T1 | S | 27 |
| UI-14 | Go to measure, bookmarks | T2 | S | 27 |
| UI-15 | Staff sets: show only chosen staves while working | T3 | S | 27 |
| UI-16 | Colours per layer and object type, on screen only | T1 | S | 27 |
| UI-17 | Show or hide hidden notes, margins, rulers, layout icons and the measure-number bar | T1 | S | 27 |
| UI-18 | Grids and guides, with snapping | T3 | M | 27 |
| UI-19 | Flag notes outside an instrument's range, by player level | T2 | S | 27 |
| UI-20 | Page background and manuscript textures | T4 | S | 27 |
| UI-21 | Side panel with the selected object's properties, editable directly. *Better in MuseScore than Finale's nested dialogs* | T2 | L | beyond Finale |
| UI-22 | Command search: type a name, run it, learn its shortcut | T2 | M | beyond Finale |

## KEY: keyboard and mouse

Full tables are in [keyboard-shortcuts.md](keyboard-shortcuts.md).

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| KEY-01 | File, edit and view shortcuts | T1 | S | 27 |
| KEY-02 | Document, window and layout shortcuts; F-keys programmable to tools | T1 | S | 27 |
| KEY-03 | Selection tool keys and drag modifiers | T1 | M | 27 |
| KEY-04 | **Metatools:** user-programmable single keys that place a marking | T1 | M | 27, 12 |
| KEY-05 | Simple Entry keys: standard, laptop and tablature sets | T1 | M | 27 |
| KEY-06 | Speedy Entry keys | T1 | M | 27 |
| KEY-07 | Lyrics, chord, expression, tuplet and Smart Shape keys | T2 | M | 27, 12 |
| KEY-08 | Shortcut editor with sets you can copy, reset and share | T1 | M | 27 |
| KEY-09 | Correct behaviour on non-US keyboards, and on laptops without a keypad | T1 | M | beyond Finale |

## ENT: entering music

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| ENT-01 | **Simple Entry by mouse:** pick a length, click on the staff | T1 | M | 27 |
| ENT-02 | **Simple Entry by keyboard:** a caret that shows the next pitch and length | T1 | L | 27 |
| ENT-03 | **Simple Entry with a MIDI keyboard:** choose lengths, play pitches | T1 | M | 27 |
| ENT-04 | **Speedy Entry:** editing frame over one measure, crossbar, numbers for lengths | T1 | L | 27 |
| ENT-05 | Speedy with MIDI: hold notes and press a number; Caps Lock for a fixed length | T1 | M | 27 |
| ENT-06 | Speedy options: jump to next measure, create measures, check beaming, check extra notes, insert mode | T1 | S | 27 |
| ENT-07 | **HyperScribe:** play in real time to a click or existing music, to one staff or split across two | T3 | XL | 27 |
| ENT-08 | HyperScribe multitrack recording by MIDI channel | T4 | L | 27 |
| ENT-09 | Quantisation settings: smallest note, tuplets, grace notes, and re-transcribing a region | T3 | L | 27 |
| ENT-10 | Transcription mode: record freely, tap beats afterwards | T4 | L | 12 |
| ENT-11 | Repitch: keep the rhythm, enter new pitches | T2 | S | 27 |
| ENT-12 | Notes, rests, chords from double whole (and longer) to 128th and shorter, with several dots | T1 | M | 27 |
| ENT-13 | **Four layers** per staff, each with two voices | T1 | L | 27 |
| ENT-14 | Layer rules: stem and tie direction, rest position, hide when inactive, playback, effect on spacing | T1 | M | 12 |
| ENT-15 | Move or copy music between layers | T1 | S | 12 |
| ENT-16 | Ties, including ties across repeats and endings, and flipping them | T1 | M | 27 |
| ENT-17 | Grace notes, slashed or not, single or grouped | T1 | M | 27 |
| ENT-18 | Accidentals with courtesy, parenthesised, and hidden forms | T1 | M | 27 |
| ENT-19 | Tuplets of any ratio, nested, with bracket and number styles and placement | T1 | L | 27, 12 |
| ENT-20 | Hide or show any note or rest | T1 | S | 27 |
| ENT-21 | Fill measures with rests; warn about too many or too few beats | T1 | S | 27 |
| ENT-22 | Play notes as they are entered, and send MIDI through to a sound | T1 | M | 27 |
| ENT-23 | MIDI device setup, input filter, and note or pedal mappings | T2 | M | 27, 12 |
| ENT-24 | Tablature entry by fret number | T3 | M | 27 |
| ENT-25 | Percussion entry by key, mouse or MIDI pad | T3 | M | 27 |
| ENT-26 | Exercise Wizard: build technique exercise sheets for an ensemble | T4 | L | 27, 12 |

## EDT: selecting, copying and transforming

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| EDT-01 | Selection tool: any object or region, partial or full measures, across staves and pages | T1 | L | 27 |
| EDT-02 | Copy, cut, paste (replace), insert, clear, delete measures | T1 | M | 27 |
| EDT-03 | Paste multiple times, across and down | T2 | S | 27 |
| EDT-04 | **Edit Filter:** choose exactly which kinds of item are copied or cleared | T1 | M | 27 |
| EDT-05 | Copy between documents, and clip files | T1 | M | 27 |
| EDT-06 | SmartFind and Paint: find a repeated rhythm and copy its markings | T3 | M | 27 |
| EDT-07 | Transpose: chromatic, diatonic, by interval, by octave, up or down, keeping the original if wanted | T1 | M | 27 |
| EDT-08 | Respell notes, with spelling preferences | T1 | M | 27 |
| EDT-09 | Explode: chords to separate staves. Implode: many staves to one | T2 | M | 27 |
| EDT-10 | Rebar and rebeam a region, including beaming to lyrics or a time signature | T2 | M | 27, 12 |
| EDT-11 | Change in bulk: articulations, chords, expressions, lowest fret, durations, note size, noteheads, ties, tuplets | T2 | M | 27 |
| EDT-12 | Apply an articulation to all notes, or notes of one length | T2 | S | 27 |
| EDT-13 | Stem direction for a region: up, down, automatic | T1 | S | 27 |
| EDT-14 | Check ties, elapsed time, slurs and groups | T2 | S | 27 |
| EDT-15 | Mirrors: measures that follow a source measure. v27 only offers converting old mirrors | T4 | M | 27 |
| EDT-16 | Search and replace pitches or text | T3 | M | 12 |
| EDT-17 | Note Mover: move or copy single notes across staves; cross-staff notes | T2 | M | 27 |
| EDT-18 | Canonic tools: inversion, retrograde, transposition by pattern | T3 | S | 27 |

## SCO: staves, instruments and score structure

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| SCO-01 | **ScoreManager:** add, delete, reorder and rename instruments, with sound, transposition, clef and notation style in one window | T1 | L | 27 |
| SCO-02 | Instrument library with names, clefs, ranges, transpositions and sounds | T1 | M | 27 |
| SCO-03 | Transposing instruments, and Display in Concert Pitch with an octave option | T1 | M | 27 |
| SCO-04 | Change instrument mid-piece, with automatic transposition and sound | T2 | M | 27 |
| SCO-05 | Staff attributes: line count, notehead styles, stems, and what each staff shows or hides | T1 | L | 27, 12 |
| SCO-06 | **Staff styles:** the same settings applied to any region, saved and named, by metatool | T2 | L | 27 |
| SCO-07 | Alternate notation: slash, rhythmic, blank, one- and two-bar repeats | T2 | M | 12 |
| SCO-08 | Groups with brackets, braces, group names and shared barlines | T1 | M | 27 |
| SCO-09 | Full and short staff names, positions and automatic numbering | T1 | S | 27 |
| SCO-10 | Hide empty staves; hide or show staves per system | T1 | M | 27 |
| SCO-11 | Cutaway scores and cue notes | T3 | M | 27, 12 |
| SCO-12 | Ossias, attached to a measure or free on the page. *A real extra staff above is better than Finale's floating bars* | T3 | M | 27 |
| SCO-13 | Respace, reorder and drag staves, for all systems or one | T1 | M | 27 |
| SCO-14 | Staff size, per staff or per system | T1 | M | 27 |
| SCO-15 | Different key or time signatures on different staves | T3 | L | 12 |
| SCO-16 | Condensing players on one staff automatically. *Dorico does this; Finale cannot* | T4 | XL | beyond Finale |

## MEA: measures, clefs, keys, times, repeats

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| MEA-01 | Add, insert, delete measures | T1 | S | 27 |
| MEA-02 | Measure attributes: barline styles, width, hidden key or time, begins a new section, allow split | T1 | M | 27 |
| MEA-03 | Pickup measures, at the start and mid-piece | T1 | M | 27 |
| MEA-04 | **Measure-number regions:** several schemes, restarts, position, frequency, enclosures, separate settings for parts | T1 | M | 27 |
| MEA-05 | Time signatures: simple, compound, composite, common and cut, large, hidden, "display as" another | T1 | M | 27, 12 |
| MEA-06 | Key signatures: major, minor, courtesy, cancellation rules | T1 | S | 27, 12 |
| MEA-07 | Keyless scores, key signature hidden with accidentals shown | T2 | S | 27 |
| MEA-08 | Nonstandard keys and microtones (quarter tones, other temperaments) | T4 | L | 27, 12 |
| MEA-09 | Clefs: 18 standard, mid-measure changes, size and position, custom clef designer | T1 | M | 27 |
| MEA-10 | Repeats: barlines, first and second endings, D.C., D.S., Coda, Fine, custom text, multiple passes, playing correctly | T1 | L | 27 |
| MEA-11 | Check repeats and copy them between staves | T3 | S | 12 |
| MEA-12 | Multimeasure rests: style, numbering, threshold, automatic in parts | T1 | M | 12 |
| MEA-13 | Coda system with a gap on the same line, mid-measure repeats, split and merged measures | T2 | M | 27 |
| MEA-14 | Number repeated measures | T3 | S | 27 |

## MRK: articulations, expressions, Smart Shapes

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| MRK-01 | Articulations placed by click, by metatool, or on a region | T1 | M | 27 |
| MRK-02 | Articulation designer: symbol or shape, side, distance, slur and staff behaviour, playback effect | T2 | M | 12 |
| MRK-03 | Automatic stacking of articulations and avoidance of slurs | T2 | M | 27 |
| MRK-04 | **Expressions by category:** dynamics, tempo marks, tempo alterations, expressive text, technique text, rehearsal marks, miscellaneous | T1 | L | 27, 12 |
| MRK-05 | Category designer: shared font, position and staff list per category | T2 | M | 27 |
| MRK-06 | Expression designer: text with music symbols, enclosure, position and playback effect | T2 | M | 12 |
| MRK-07 | Assign an expression to one staff, many staves or a saved staff list | T1 | S | 27 |
| MRK-08 | Rehearsal marks that number themselves | T1 | S | 27 |
| MRK-09 | **Slurs:** automatic shape and collision avoidance, plus full manual shaping | T1 | L | 27 |
| MRK-10 | Hairpins that align with dynamics and break across systems | T1 | M | 27 |
| MRK-11 | Trills with extensions, 8va and 15ma, brackets, plain and dashed lines, glissandi | T1 | M | 27 |
| MRK-12 | Guitar bends, bend hats, tab slides | T3 | M | 27 |
| MRK-13 | Custom line designer: text, arrows and hooks at start, continuation and end | T2 | M | 27 |
| MRK-14 | Shape Designer: draw your own shapes for expressions, articulations and frames | T3 | L | 27 |
| MRK-15 | Shapes attached to beats or notes | T2 | M | 27 |
| MRK-16 | Rolled chords, pedal lines, fingerings, breath marks, caesuras, tremolos, harmonics | T1 | M | 12, 27 |
| MRK-17 | Figured bass and harp pedal diagrams | T3 | S | 27 |

## TXT: text, lyrics and chords

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| TXT-01 | Text blocks attached to a page or a measure | T1 | M | 27 |
| TXT-02 | Rich text: font, size, style, superscript, baseline, tracking, line spacing, justification, music symbols inside text | T1 | L | 27 |
| TXT-03 | Page ranges for a text block: one page, all, or from–to, with left/right mirroring | T1 | M | 27 |
| TXT-04 | **Inserts** that update: title, composer, copyright, page number with offset, total pages, date, time, file and part name | T1 | M | 27 |
| TXT-05 | Frames: standard and custom shapes, borders, word wrap | T2 | M | 27 |
| TXT-06 | Hyperlinks | T3 | S | 27 |
| TXT-07 | Lyrics typed directly into the score, with hyphens and extensions | T1 | L | 27 |
| TXT-08 | Lyrics window with verses, choruses and sections; click-assign to notes | T2 | M | 27 |
| TXT-09 | Automatic verse numbers, elisions, clone, shift, baselines, alignment | T2 | M | 27 |
| TXT-10 | Smart word extensions and hyphens | T1 | M | 27 |
| TXT-11 | Export lyrics as text | T2 | S | 27 |
| TXT-12 | Find and replace text, change fonts everywhere | T2 | S | 12, 27 |
| TXT-13 | **Chord symbols** typed or played, any suffix, alternate bass, that transpose and play | T1 | L | 27 |
| TXT-14 | Chord suffix editor and learned chords; Nashville, Roman and solfège styles | T3 | M | 27, * |
| TXT-15 | Chord analysis from one, two or all staves | T3 | M | 27 |
| TXT-16 | Capo chords | T3 | S | 27 |
| TXT-17 | Fretboard diagrams, with an editor | T3 | M | 27, 12 |
| TXT-18 | Quick and reliable right-to-left, accented and non-Latin text | T2 | M | beyond Finale |

## ENG: engraving quality

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| ENG-01 | **Music spacing** from an adjustable width table or ratio, updating as you type | T1 | XL | 12 |
| ENG-02 | Spacing avoids: accidentals, articulations, chords, lyrics, expressions, clefs, unisons, seconds, ledger lines, stems | T1 | L | 12, 27 |
| ENG-03 | Note, beat and time-signature spacing, for the score, a part or a region | T2 | M | 27 |
| ENG-04 | Beat chart: hand-place beats across all staves | T3 | M | 27 |
| ENG-05 | Beam slope and height rules, maximum slope, flat beams, beams over rests, half-stems. *Patterson Beams set the quality bar* | T1 | L | 12, 27 |
| ENG-06 | Accidental placement across notes, voices and layers | T1 | L | 12 |
| ENG-07 | Tie placement rules, contours, chords and system breaks | T1 | L | 12 |
| ENG-08 | Stem lengths, line thickness, connections per notehead | T1 | M | 12 |
| ENG-09 | Vertical collision removal between staves and systems, without needing a plug-in | T1 | XL | 27 |
| ENG-10 | **Special Tools:** 18 ways to adjust notes, noteheads, accidentals, stems, beams, ties and dots by hand | T2 | L | 27 |
| ENG-11 | Every manual move can be reset, and survives re-layout | T1 | L | 27 |
| ENG-12 | **SMuFL music fonts**, choosing one per document or element. Finale's own fonts are under the SIL Open Font License, so we can include them | T1 | M | 27 |
| ENG-13 | Handwritten and jazz look | T2 | S | 27 |
| ENG-14 | Noteheads by pitch, shape, percussion or colour; shape notes; note names in noteheads | T3 | M | 27, 12 |
| ENG-15 | Cross-staff beaming and three-staff piano writing | T2 | L | 12 |
| ENG-16 | Feathered beams, broken secondary beams, stemlets | T3 | M | 27 |
| ENG-17 | Screen and print from one renderer, so they always match | T1 | L | beyond Finale |

## OPT: Document Options and libraries

Finale keeps a look in the document, not the program. Each category needs a settings page with a live preview, which Finale lacks.

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| OPT-01 | Accidentals, augmentation dots, stems, flags, notes and rests | T1 | M | 12 |
| OPT-02 | Beams, ties, tuplets, grace notes, lines and curves | T1 | M | 12 |
| OPT-03 | Barlines, clefs, key signatures, time signatures, repeats, multimeasure rests | T1 | M | 12 |
| OPT-04 | Music spacing, layers, alternate notation, piano braces and brackets | T1 | M | 12 |
| OPT-05 | Fonts for every kind of element | T1 | M | 12 |
| OPT-06 | Text, lyrics, chords | T1 | S | 12 |
| OPT-07 | Grids and guides | T3 | S | 12 |
| OPT-08 | **Libraries:** save and load articulations, expressions, chords, clefs, staff styles, shapes, page formats, spacing, percussion layouts and options between documents | T2 | L | 27 |
| OPT-09 | Save a whole look as a style and apply it to an existing document. *Clearer than Finale's library files* | T2 | M | beyond Finale |

## PAG: page layout and printing

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| PAG-01 | Page size, portrait and landscape, custom sizes | T1 | S | 27 |
| PAG-02 | Page margins: all pages, one page, **different left and right pages**, first page | T1 | M | 27 |
| PAG-03 | System margins, distances, indents, for the first and later systems | T1 | M | 27 |
| PAG-04 | Reduce or enlarge a page, system, staff or note | T1 | M | 27 |
| PAG-05 | Page Format for score and for parts, and Redefine Pages | T1 | M | 27 |
| PAG-06 | Fit measures: a set number per line | T1 | S | 27 |
| PAG-07 | Move measures between systems; lock and unlock systems | T1 | M | 27 |
| PAG-08 | Page breaks, space systems evenly, avoid margin collisions | T1 | M | 27 |
| PAG-09 | Insert blank pages; insert or delete systems | T1 | S | 27 |
| PAG-10 | Automatic layout, or update only when asked | T1 | M | 27 |
| PAG-11 | System dividers | T3 | S | 27 |
| PAG-12 | Print: ranges, odd and even pages, score and parts in chosen numbers, reverse order, fit to paper | T1 | M | 27 |
| PAG-13 | Two or four pages per sheet, tiled large scores, crop and registration marks | T3 | M | 27 |
| PAG-14 | Booklet printing in fold order, done by the program. *Finale leaves this to the printer or manual page lists* | T2 | S | 12, * |

## PRT: linked parts

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| PRT-01 | **Linked parts** in the same file: notes and definitions always follow the score | T2 | XL | 27 |
| PRT-02 | Positions can differ in a part, shown in another colour, and can be relinked | T2 | L | 27 |
| PRT-03 | Each part has its own page format, breaks and spacing | T2 | M | 27 |
| PRT-04 | Manage Parts: generate, combine staves, name, order | T2 | M | 27 |
| PRT-05 | Voiced parts: take one player from a shared staff | T3 | L | 12 |
| PRT-06 | Switch between score and parts by shortcut | T2 | S | 27 |
| PRT-07 | Extract parts to separate files, copy a part's layout to others | T3 | M | 27 |
| PRT-08 | Cue notes, suggested automatically | T3 | M | 27 |

## PLY: playback and sound

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| PLY-01 | Play, pause, stop, from any measure, for chosen staves, with a moving cursor | T1 | L | 27 |
| PLY-02 | A free built-in sound set, so it plays straight after install | T1 | M | 27 |
| PLY-03 | Tempo marks, dynamics, hairpins, articulations and repeats heard as written | T1 | L | 27 |
| PLY-04 | Mixer: volume, pan, mute, solo, reverb | T2 | M | 27 |
| PLY-05 | **Human Playback:** phrasing by style, ornaments, tremolos, ritardandi, fermatas | T3 | XL | 27 |
| PLY-06 | Swing | T2 | S | 27 |
| PLY-07 | Metronome click and count-in | T2 | S | 27 |
| PLY-08 | Load third-party instruments and effects (VST3 first, CLAP next), with sound maps | T3 | XL | 27 |
| PLY-09 | Play to external MIDI devices | T3 | M | 27 |
| PLY-10 | MIDI tool: edit velocities, timing, controllers and tempo on a graph | T3 | L | 27 |
| PLY-11 | Tap or edit tempo; fit music to an exact duration | T3 | M | 27, 12 |
| PLY-12 | One audio track alongside the score | T4 | L | 27 |
| PLY-13 | Video window and SMPTE timecode | T4 | L | 27, 12 |
| PLY-14 | Scrubbing: hear music as the mouse passes over it | T3 | S | * |

## IO: opening, importing and exporting

Details, sources and test files are in [opening-finale-files.md](opening-finale-files.md).

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| IO-01 | **Open `.musx`** (Finale 2014 to 27) | T1 | XL | 27 |
| IO-02 | **Open `.mus`** (Finale 2012 and older) | T1 | L | 27 |
| IO-03 | A report after opening: what came across, what needs checking | T1 | M | beyond Finale |
| IO-04 | Convert a whole folder of Finale files | T2 | S | 27 |
| IO-05 | Finale templates (`.ftmx`) and libraries (`.lib`) | T3 | M | 27 |
| IO-06 | **MusicXML 4.0 import and export**, plain and compressed, whole folders and linked parts | T1 | L | 27 |
| IO-07 | MIDI file import and export with options | T2 | L | 27 |
| IO-08 | **PDF export**, vector, fonts embedded, titled automatically, score and each part | T1 | M | 27 |
| IO-09 | **Graphic export** of pages or a selection: SVG, PNG, WebP, PDF, TIFF, JPEG, chosen resolution, transparent background | T1 | M | 27 |
| IO-10 | Place graphics: PNG, JPEG, PDF, TIFF, EPS and others, on pages or measures, with missing-file check | T2 | M | 27 |
| IO-11 | Audio export: WAV and MP3. Add FLAC or Opus | T2 | M | 27 |
| IO-12 | EPUB export | T3 | M | 27 |
| IO-13 | Saving back to Finale `.mus` or `.musx` | X | XL | 27 |
| IO-14 | Read MuseScore, ABC and Guitar Pro files | T3 | L | beyond Finale |
| IO-15 | Export to MNX, the W3C's successor format, once stable | T4 | M | beyond Finale |
| IO-16 | A documented, open Melodia file format that works well with version control | T1 | L | beyond Finale |
| IO-17 | **Word export (`.docx`):** whole pages or chosen excerpts, placed as sharp pictures at their true size. The music is a picture in Word, not editable notes | T2 | M | beyond Finale |
| IO-18 | Markdown export: a text file with the titles and lyrics, and the music as linked SVG or PNG pictures | T2 | S | beyond Finale |

## MRG and BOOK: many pieces and the music book

**How a book is made in Finale today.** There are three usual ways. Features above and below support all of them:

- **All in one Finale file.** Pieces are joined end to end with ScoreMerger. Each starts a new section, page and measure-number region. Titles are page-attached text because each file has only one Title field. Page numbers, running heads and left/right margins cover the whole file. One late edit can disturb every page after it.
- **Music placed into a book in Word, InDesign or Publisher.** Each example is exported as a graphic, then re-exported and replaced after every correction.
- **One Finale file per piece.** Page layout is easier to manage, because a change in one piece cannot disturb the others. The cost is that page numbers, styles and the contents page are kept in step by hand. The pages are often put together in Word afterwards, so the second way applies too.

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| MRG-01 | ScoreMerger: join files end to end as movements, keeping their measure numbers and left/right pages | T2 | L | 27 |
| MRG-02 | ScoreMerger: stack part files into a full score, matching instruments | T3 | L | 27 |
| BOOK-01 | **Several pieces in one document**, each with its own title, composer, instruments, keys, numbering and layout. *Dorico calls these flows* | T2 | XL | beyond Finale |
| BOOK-02 | Title page, blank pages, text pages between pieces | T2 | M | 27, 12 |
| BOOK-03 | Mirrored inside and outside margins, binding margin | T2 | S | 27 |
| BOOK-04 | Page numbers: outside edge, hidden on chosen pages, roman for front matter, any start number | T2 | M | 27, * |
| BOOK-05 | Running heads that show the current piece or chapter automatically | T2 | M | 27, 12 |
| BOOK-06 | **Table of contents and index of titles or composers, always up to date.** *Finale has none that we found* | T2 | M | beyond Finale |
| BOOK-07 | One look for the whole book, changed in one place | T2 | M | beyond Finale |
| BOOK-08 | Text and music flowing together: paragraphs, headings, short examples in the text | T3 | XL | beyond Finale |
| BOOK-09 | Short excerpts: hidden time signature, no closing barline, cropped tightly to the music | T2 | M | 27 |
| BOOK-10 | Linked export: re-export every excerpt into the same files in one command, so Word or InDesign updates | T2 | M | beyond Finale |
| BOOK-11 | Print-ready PDF: PDF/X, bleed, crop marks, true black, CMYK or greyscale images | T2 | L | 27, * |
| BOOK-12 | Good page turns, and pieces that start on a left or right page | T2 | M | 12 |
| BOOK-13 | Proofreading check before printing: collisions, missing fonts, low-resolution pictures, unbalanced slurs, odd measure lengths. *Dorico 6 has a proofreading panel; Finale has none* | T2 | L | beyond Finale |
| BOOK-14 | **A book made of separate score files:** an ordered list of files that share one look, with page numbers that run on from file to file, exported or printed as one book. Each file keeps its own page layout | T2 | L | beyond Finale |

**Suggested first book milestone:** open existing Finale files, export pages and excerpts at print quality (`IO-01`, `IO-02`, `IO-08`, `IO-09`), then make Word work well (`IO-17`, `BOOK-09`, `BOOK-10`). After that comes `BOOK-14` with one shared look (`BOOK-07`), then `BOOK-02` to `BOOK-06`. `BOOK-01` follows for anyone who prefers a single document.

## PLG: plug-ins

Finale ships these as plug-ins. In Melodia most should be ordinary commands, plus a scripting system.

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| PLG-01 | Scripting for users, in a sandbox, able to add commands. Replaces FinaleScript and plug-ins | T3 | L | 27 |
| PLG-02 | **Scoring and arranging:** check range, find range, piano reduction, global staff attributes, space systems, split point | T2 | M | 27 |
| PLG-03 | Drum groove and Latin percussion generators | T4 | M | 27 |
| PLG-04 | **Notes, beams and rests:** cautionary accidentals, flat beams, move rests, hide ledger lines, resize noteheads, rhythmic subdivisions, single pitch, slash grace notes, default or real whole rests, voice 2 to layer, note-name noteheads | T2 | M | 27 |
| PLG-05 | **Lyrics:** slur melismas automatically, clear positioning | T2 | S | 27 |
| PLG-06 | Dynamics placed from recorded velocities | T4 | S | 27 |
| PLG-07 | **TGTools:** align dynamics, cross-staff, easy harmonics, easy tremolos, modify rests, process extracted parts, handbells chart, smart split point | T3 | M | 27 |
| PLG-08 | **JW Tools:** accidentals, change, copy part layout, note spacing, pattern, rhythm copy and paste, space empty rests, staff polyphony | T3 | L | 27 |
| PLG-09 | **Patterson Plug-Ins Lite**, including beam quality (see `ENG-05`) | T2 | M | 27 |
| PLG-10 | Favourites menu | T3 | S | 27 |

## INS: guitar, percussion and teaching

| ID | Feature | Tier | Size | Src |
|---|---|---|---|---|
| INS-01 | Tablature for guitar, bass, lute and custom tunings, linked to standard notation | T3 | L | 27 |
| INS-02 | Percussion maps: noteheads, positions and sounds per drum, with a layout editor | T3 | L | 27 |
| INS-03 | Chant, handbell and other special notations | T4 | M | 27 |
| INS-04 | Free original worksheets and flash cards | T4 | M | 27 |

---

## What we should not copy

Some things aren't realistic, or belong to others.

| Finale feature | Why not | What to do instead |
|---|---|---|
| **Garritan, Tapspace and other bundled sounds** | Commercial recordings that belong to their makers | Ship a free sound set with a clear licence, and load sounds the user already owns through VST3 (`PLY-02`, `PLY-08`) |
| **SmartMusic sharing and assessment** | A closed MakeMusic service. Finale's classic SmartMusic export stopped working in 2020 | Share by file, by PDF, and later by a link to the web version |
| **Existing Finale plug-ins** | Compiled for Finale's private interface | Build the popular ones in, offer scripting (`PLG-01`) |
| **Saving `.musx` or `.mus`** | Undocumented; a small mistake could damage a score. A newer app, Maestro, does save `.musx`, but a reviewer found damaged spacing and text on the way back | Read Finale files, keep the original untouched, save in our own open format plus MusicXML |
| **ReWire** | Its maker has discontinued it | Audio and MIDI export |
| **Scanning paper scores** | A licensed product (SmartScore Lite) in older versions, and a research problem of its own | Import from Audiveris, an open-source scanner, through MusicXML |
| **Finale's worksheets, templates, manual text, icons and name** | Copyrighted or trademarked | Write and draw our own. Matching behaviour and layout ideas is fine; copying their files or words is not |
| **An exact copy of every page** | Finale's layout calculations are private. Line breaks and hand-placed items can be kept; tiny spacing differences will remain | Keep breaks, sizes and manual offsets on import, compare against a PDF from Finale, and list differences (`IO-03`) |
| **HyperScribe that "just works"** | Turning free playing into clean notation is hard for every program | Do step entry superbly first, then simple recording to a click |

"As close as possible to Finale" is therefore reachable for **how it works and what it can produce**, but it is years of work in full. T1 plus T2 is the honest goal for the first stable Windows release.

## Where other programs do better

| Program | Worth learning from | Licence |
|---|---|---|
| **MuseScore Studio** (4.7, 2026; 4.8 expected February 2027) | Free and complete out of the box, properties panel, chord brackets and arrowheads on lines, one key to halve or double lengths, mixer search, dark mode | GPL v3. **Ideas only.** Copying or translating its code would force Melodia to be GPL |
| **Dorico** (6.2) | Many pieces in one document, automatic condensing, cutaways, proofreading panel, layout options per part | Commercial. Ideas only |
| **Sibelius** (2026.11) | Fast keypad entry, automatic collision avoidance, steady cross-staff improvements | Commercial. Ideas only |
| **ScoreTail** | Runs in the browser, live collaboration, share by link, embeds. A good reference for the web version | Its own licence isn't stated |
| **Maestro** | The nearest thing to Melodia's goal: a free beta for Windows 10/11 and macOS that opens and re-saves Finale files, with Simple and Speedy Entry closely modelled on Finale's. Reviewed in October 2026 at version 0.9.77 as not yet good enough for printed parts: staff and system positions are often off. Worth comparing | We found no statement that it is open source. Ideas only |

## Facts checked

- MakeMusic ended Finale on **26 August 2024**. It stopped selling it at once, and said there would be no more updates. Existing copies still run, and MakeMusic later said activation would stay available "for the foreseeable future". Support was due to end about a year later.
- **27.4.1 is the last release we found**, dated **12 December 2023**, a small fix to 27.4 of 29 November 2023. The manual's newest entry is also 27.4.1.
- A computer that breaks or gets a major Windows update could lose Finale. **It is sensible to export every score to MusicXML and PDF now**, while Finale still runs. Finale 25 and later can do whole folders to MusicXML.

## Limits of this list

- Finale has several hundred dialogs. This list covers each area and names what the dialogs do; it does not list every checkbox. Detail those when each feature is built.
- Many settings come from the 2012 manual, whose pages could be read more fully. Small differences in v27 are possible.
- Staff attributes, articulation, expression, measure and tuplet dialogs were identified by name but not read page by page.
- Rows marked `*` need confirming.

## Sources

Finale v27 Windows manual: [what's new](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/What_s_new.htm), [fixes](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/Fixes_in_Finale.htm), [main tools](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/Main_Tool_Palette.htm), [advanced tools](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/pal-advanced-tools.htm), [Special Tools](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/Special_Tools_Palette.htm), [Smart Shapes](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/Smart_Shape_Palette.htm), [File](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-file.htm), [Utilities](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-utilities.htm), [View](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-view.htm), [Document](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-document.htm), [MIDI/Audio](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-midi-audio.htm), [Window](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-window.htm), [Staff](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-staff.htm), [Page Layout](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-page-layout.htm), [Text](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-text.htm), [Lyrics](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-lyrics.htm), [Chord](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-chord.htm), [Graphics](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/menu-graphics.htm), [export](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/sub-export.htm), [ScoreManager](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/Score_Manager.htm), [ScoreMerger](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/Score_Merger.htm), [libraries](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/ht-libraries.htm), [linked parts](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/Linked_Parts.htm), [preferences](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/Preferences_dialog_box.htm), [printing](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/PRNTSCOR.htm). Plug-in lists: [TGTools](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/sub-tg-tools.htm), [JW Tools](https://usermanuals.finalemusic.com/FinaleWin/Content/Finale/sub-jw-tools.htm), and the matching pages of the Mac manual.

Finale 2012 Windows manual: [Document Options](https://usermanuals.finalemusic.com/Finale2012Win/Content/Finale/Document_Options_dialog_box.htm) and its pages, [all dialogs](https://usermanuals.finalemusic.com/Finale2012Win/Content/Finale/Dialog_boxes.htm), [encyclopedia of topics](https://usermanuals.finalemusic.com/Finale2012Win/Content/Finale/Encyclopedia.htm), [metatools](https://usermanuals.finalemusic.com/Finale2012Win/Content/Finale/Metatools.htm).

News and other programs, all from Scoring Notes: [end of Finale](https://www.scoringnotes.com/news/makemusic-ends-development-and-availability-of-finale/), [27.4 and 27.4.1](https://www.scoringnotes.com/news/finale-version-27-4/), [ScoreTail](https://www.scoringnotes.com/news/scoretail-joins-the-browser-based-notation-field/), [MuseScore Studio 4.7](https://www.scoringnotes.com/news/musescore-studio-4-7/), [Dorico 6](https://www.scoringnotes.com/reviews/dorico-6/), [2026 in review](https://www.scoringnotes.com/meta/2026-a-year-in-review/). Maestro: [summary of the Scoring Notes review](https://www.groovesheet.net/blog/maestro-finale-import-review-engraving-limits), because the review itself could not be opened.

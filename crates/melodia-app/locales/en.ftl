menu-file = File
menu-edit = Edit
menu-utilities = Utilities
menu-document = Document
menu-view = View
menu-window = Window
menu-help = Help

file-new = New
file-open = Open…
file-recent = Open recent
file-save = Save
file-save-as = Save As…
file-export = Export
file-export-pdf = PDF…
file-export-all-pdfs = PDF of score and parts…
file-export-word = Word…
file-export-pictures = Pictures…
file-export-musicxml = MusicXML…
file-info = File Info…
file-print = Print…
file-exit = Exit

edit-undo = Undo
edit-redo = Redo
edit-cut = Cut
edit-copy = Copy
edit-paste = Paste
edit-insert = Insert
edit-clear = Clear All Items
edit-delete-measures = Delete Measures
edit-select-all = Select All
edit-preferences = Preferences…

view-scroll = Scroll View
view-pages-single = Single pages
view-pages-facing = Facing pages
view-pages-rows = Pages in rows
view-zoom-in = Zoom in
view-zoom-out = Zoom out
view-zoom-preset = { $percent }%
view-zoom-to = Other zoom…
view-fit-page = Fit in window
view-fit-width = Fit width
view-next-screen = Next screen
view-previous-screen = Previous screen
view-screen-left = One screen to the left
view-screen-right = One screen to the right
view-next-page = Next page
view-previous-page = Previous page
view-first-page = First page
view-last-page = Last page
view-go-to-page = Go to page…

help-about = About { $app }

file-info-title = File Info
info-title = Title
info-subtitle = Subtitle
info-composer = Composer
info-arranger = Arranger
info-lyricist = Lyricist
info-copyright = Copyright
info-description = Description
info-measures = Measures
info-file = File

about-title = { $app }
about-version = Version { $version }
test-build = Test build { $number }
about-licence = Free and open source, under the MIT licence.

page-label = Page { $number } of { $count }
score-label = Score

key-page-up = Page Up
key-page-down = Page Down
key-arrow-up = Up
key-arrow-down = Down
key-home = Home
key-end = End
key-backspace = Backspace
key-delete = Delete

status-layer = Layer { $number }
status-voice = Voice { $number }
status-tuplet = Next: tuplet of { $count }
status-inserts = Insert
status-page = { $number } of { $count }
status-zoom = { $percent }%
status-opening = Opening { $name }…
status-exporting = Exporting { $name }…
status-exported = { $name } is exported.
status-printing = Printing { $name }…
status-printed = { $name } went to the printer.

hint-selection = Selection: click a measure or drag over notes, then copy, paste or delete them
hint-simple-entry = Simple Entry: A to G write notes, 0 a rest, the number keypad picks the length. Or click on a staff.
hint-speedy-entry = Speedy Entry: the arrows move, 1 to 8 write a note, Enter adds to a chord, 0 leaves
hint-clef = Clef: double-click a measure or a selected region. Or hold T, B or A and click between notes.
hint-key-signature = Key Signature: double-click a measure or a selected region
hint-time-signature = Time Signature: double-click a measure or a selected region. Or hold 2 to 6 or 9 and click.
hint-hand-grabber = Hand Grabber: drag to move the page
hint-zoom = Zoom: click to zoom in, Ctrl+click to zoom out

ask-zoom-title = Zoom
ask-zoom = Percent:
ask-page-title = Go to page
ask-page = Page:

refusal-gone = This is no longer in the score.
refusal-too-long = There is no room for this in the measure.
refusal-out-of-range = This note is too high or too low.
refusal-not-possible = That does not work here.

ask-save-title = Save changes?
ask-save = The changes to “{ $name }” are not saved yet. Without saving, they are lost.
ask-save-new = This new score is not saved yet. Without saving, it is lost.

open-scores = Scores
open-failed-title = This file did not open
open-missing = The file is no longer there.
open-unreadable = The file could not be read from the disk.
open-unknown = This kind of file cannot be opened yet.
open-damaged = The file is damaged.
open-too-large = The file is too large to be a score.
open-not-a-score = The file holds no score in a form that can be read.
open-newer = A newer version of { $app } saved this file.
open-report-title = Please check this score
open-report = The score is open, but not everything came across:
open-left-out = { $count ->
    [one] One item was left out.
   *[other] { $count } items were left out.
}

save-own = { $app } scores
save-mxl = Compressed MusicXML
save-musicxml = MusicXML
save-failed-title = This file was not saved
save-denied = { $app } may not write here. Choose another folder.
save-full = The disk is full.
save-unwritable = The file could not be written to the disk.
save-exists = A file with this name is there already. Choose another name.
save-pages-exist = Some of these pages are there already. Choose another name.
export-pdf = PDF
export-pictures-title = Export pictures
export-format = Format
export-png = PNG picture
export-webp = WebP picture (smaller files)
export-svg = SVG drawing (sharp at any size)
export-svg-hint = Recent versions of Word can insert SVG drawings.
export-sharpness = Sharpness
export-transparent = Transparent paper
export-too-large = The picture would be too large. Choose a lower sharpness.
export-failed = The file could not be put together.
part-pages = Pages, as in the score
part-lines = Every line of music by itself
part-measures = The selected measures
part-measures-hint = First select measures with the Selection tool.
part-time = With time signature
part-barline = With barline at the end
part-names = With instrument names
part-numbers = With measure number
part-page = page
part-line = line
export-word = Word document
export-word-title = Export to Word
export-word-hint = The music goes in as sharp pictures at their true size. To change notes, change them here and export again.
pages-all = All pages
pages-current = This page
pages-some = Pages
pages-example = 1-3, 5
pages-wrong = Type pages between 1 and { $count }, such as 1-3, 5.

print-title = Print
print-printer = Printer
print-set-up = Properties…
print-no-printer = This computer has no printer. Add one in the system settings, or export a PDF.
print-only = What is open: { $name }
print-all = Score and parts
print-each = Copies of each (0 leaves it out):
print-no-copies = Nothing would be printed. Give one of them a copy.
print-sides = Odd or even
print-both = All pages
print-odd = Odd pages only
print-even = Even pages only
print-nothing = None of the chosen pages is of this kind.
print-copies = Copies
print-reverse = Last page first
print-fit = Fit to the paper
print-failed-title = This score was not printed
print-unreachable = The printer cannot be reached.
print-gave-up = The printer reported a problem.
save-nothing = The score holds no music.
save-report-title = Please check the exported file
save-report = The file is saved, but MusicXML could not hold everything:
untitled = Untitled
left-out-line = { $count ->
    [one] One line with unclear ends was left out.
   *[other] { $count } lines with unclear ends were left out.
}
left-out-note = { $count ->
    [one] One note without a length was left out.
   *[other] { $count } notes without a length were left out.
}
left-out-hidden-mark = { $count ->
    [one] One hidden playback mark was left out.
   *[other] { $count } hidden playback marks were left out.
}
left-out-mix = { $count ->
    [one] The reverb, mute or solo of one instrument was left out.
   *[other] The reverb, mute or solo of { $count } instruments was left out.
}
left-out-symbol = { $count ->
    [one] One special symbol on a note was left out.
   *[other] { $count } special symbols on notes were left out.
}
left-out-text-symbol = { $count ->
    [one] One music symbol in a text was left out.
   *[other] { $count } music symbols in texts were left out.
}
left-out-staff-style = { $count ->
    [one] One staff style was left out.
   *[other] { $count } staff styles were left out.
}
finale-timed-out = Reading this Finale file took too long, so it was stopped.
finale-reader-missing = The part of the program that reads Finale files is missing. Installing it again should help.
finale-reader-failed = This Finale file could not be read.
finale-key = Special keys, now C major: { $count }
finale-time-signature = Special time signatures, now ordinary ones: { $count }
finale-barline = Specially drawn barlines, now ordinary ones: { $count }
finale-jump = Repeat instructions that are printed but not played: { $count }
finale-measure-numbers = Measure numbers with a special form, now plain numbers: { $count }
finale-hidden-ending = Hidden ending brackets that now show: { $count }
finale-clef = Unknown clefs, now treble clefs: { $count }
finale-staff-lines = Staves with special line spacing, now evenly spaced: { $count }
finale-staff-setting = Staff settings that were left out: { $count }
finale-name-change = Staff names that change partway, now the same throughout: { $count }
finale-duration = Unusual note values, printed as the nearest one: { $count }
finale-tuplet = Tuplets that made no sense and were removed: { $count }
finale-timing = Places where notes start at another time than in Finale: { $count }
finale-notehead = Special noteheads, now ordinary ones: { $count }
finale-cross-staff = Notes shown on their own staff instead of another instrument’s: { $count }
finale-articulation = Drawn or unknown articulations that were left out: { $count }
finale-shape-expression = Drawn expressions that were left out: { $count }
finale-enclosure = Frames around text that were left out: { $count }
finale-only-some-layouts = Marks for only the score or only the parts, now in both: { $count }
finale-slur-shape = Slurs over two systems that were shaped by hand, now with an automatic curve: { $count }
finale-line = Lines that could not be drawn as they were: { $count }
finale-chord-symbol = Chord symbols that are incomplete: { $count }
finale-fretboard = Fretboard diagrams that were left out: { $count }
finale-text-symbol = Symbols or automatic values, such as the date, left out of texts: { $count }
finale-problem = Problems found in the file itself: { $count }

preferences-title = Preferences
preferences-language = Language
language-system = Same as the computer
preferences-theme = Colours
theme-system = Same as the computer
theme-light = Light
theme-dark = Dark
preferences-scale = Size of the interface
preferences-zoom = Zoom on Ctrl+{ $key }

palette-main = Main Tools
palette-simple-entry = Simple Entry palette
palette-move = Move { $palette }
palette-left = Dock at the left
palette-right = Dock at the right
palette-top = Dock at the top
palette-bottom = Dock at the bottom
palette-float = Float over the score

tool-selection = Selection
tool-staff = Staff
tool-key-signature = Key Signature
tool-time-signature = Time Signature
tool-clef = Clef
tool-measure = Measure
tool-simple-entry = Simple Entry
tool-speedy-entry = Speedy Entry
tool-hyperscribe = HyperScribe
tool-tuplet = Tuplet
tool-smart-shape = Smart Shape
tool-articulation = Articulation
tool-expression = Expression
tool-repeat = Repeat
tool-lyrics = Lyrics
tool-chord = Chord
tool-text = Text
tool-resize = Resize
tool-page-layout = Page Layout
tool-hand-grabber = Hand Grabber
tool-zoom = Zoom

note-double-whole = Double whole note
note-whole = Whole note
note-half = Half note
note-quarter = Quarter note
note-eighth = Eighth note
note-sixteenth = 16th note
note-thirty-second = 32nd note
note-sixty-fourth = 64th note
note-dot = Dot
note-rest = Rest
note-sharp = Sharp
note-flat = Flat
note-natural = Natural
note-tie = Tie
note-tuplet = Tuplet note
note-grace = Grace note
note-eraser = Eraser

dialog-ok = OK
dialog-save = Save
dialog-discard = Don’t save
dialog-cancel = Cancel
dialog-apply = Apply
dialog-close = Close
dialog-open = Open the copy
dialog-delete = Delete the copy

part-open = Edit Part
part-next = Next Part
part-previous = Previous Part
part-last = Last Viewed Part
part-score = Score
part-unnamed = Unnamed part
parts-manage = Manage Parts…
parts-title = Manage Parts
parts-list = Parts
parts-none = There are no parts yet. Generate Parts makes one for each instrument.
parts-generate = Generate Parts
parts-new = New Part
parts-delete = Delete
parts-up = Move up
parts-down = Move down
parts-name = Part name
parts-staves = Staves in this part
parts-piece = Piece { $number }
parts-staff = Staff { $number }
parts-staff-of = { $name } (staff { $number })
parts-without-staves = Each part needs at least one staff.

layout-fit = Fit Measures…
layout-lock = Lock Systems
layout-unlock = Unlock Systems
layout-up = Move measures to the previous system
layout-down = Move measures to the next system
layout-renew = Update and Unlock Layout
layout-page-break = Start a new page here
layout-blank-pages = Blank Pages…
layout-space = Space Systems Evenly
hint-page-layout = Page Layout: drag systems up, down or by their ends, or double-click one for numbers
hint-resize = Resize: click a system to make it, or all music, larger or smaller
resize-title = Resize
system-title = System
system-distance = Distance from the music above
system-left = Indent on the left
system-right = Indent on the right
system-size = Size of the system
system-for = Use for
system-only = This system
system-page = All systems on this page
system-rest = This system and all after it
system-all = All systems
system-wrong = This leaves no room for the music.
ask-measures-title = Fit Measures
ask-measures = Measures on each line:
ask-measures-chosen-title = Fit Selected Measures
ask-measures-chosen = Measures on each line:
ask-blank-before-title = Blank Pages
ask-blank-before = Before the selected measure:
ask-blank-after-title = Blank Pages
ask-blank-after = After the music:
status-locked = These systems keep their measures now. U unlocks them.
status-unlocked = Measures flow freely between these systems again.
status-renewed = All systems are laid out anew.
page-format = Page Format…
page-format-title = Page Format
page-paper = Paper
page-custom = Custom
page-portrait = Portrait
page-landscape = Landscape
page-width = Width
page-height = Height
page-size = Size of the music
page-indent = Indent of the first system
page-format-for = Use for
page-format-open = What is open
page-format-parts = All parts
page-format-all = Score and all parts
page-format-wrong = With these margins, there is no room for music on the page.
margins = Margins
margins-right-pages = Margins of right pages
margins-left-pages = Margins of left pages
margins-differ = Left pages have other margins
margins-first = Other top margin on the first page
margin-top = Top
margin-bottom = Bottom
margin-left = Left
margin-right = Right

document-options = Document Options…
document-options-title = Document Options
options-categories = Categories
options-units = Units:
options-reset = Reset all
options-beams = Beams
options-fonts = Fonts
options-spacing = Music Spacing

unit-evpu = EVPUs
unit-inches = Inches
unit-centimetres = Centimetres
unit-points = Points
unit-picas = Picas
unit-spaces = Spaces

beams-style = Slope follows
beams-style-end = End notes
beams-style-standard = Standard note
beams-style-extreme = Highest or lowest note
beams-style-flat = Always flat
beams-sizes = Sizes
beams-thickness = Beam thickness
beams-separation = Distance between beams
beams-slope = Maximum slope
beams-broken = Broken beam length
beams-middle-distance = Distance from middle line
beams-stem-extension = Extra stem length
beams-rules = Rules
beams-eighths-four-four = Beam four eighth notes together in common time
beams-rests = Include rests when beaming
beams-over-rests = Extend beams over rests
beams-half-stems = Show half-stems for beamed rests
beams-within-space = Allow beams inside a staff space
beams-grace-notes = Beam grace notes
beams-split-secondary = Break secondary beams at beats
beams-across-barlines = Beam across barlines

fonts-elements = Font for each element
fonts-family = { $element }: font
fonts-size = { $element }: size
fonts-music = Notes
fonts-key = Key signatures
fonts-clef = Clefs
fonts-time = Time signatures
fonts-chord = Chord symbols
fonts-lyrics = Lyrics
fonts-staff-names = Staff names
fonts-measure-numbers = Measure numbers
fonts-tuplet = Tuplets
fonts-text = Text blocks

spacing-lengths = Distances
spacing-min-measure = Minimum measure width
spacing-max-measure = Maximum measure width
spacing-min-notes = Minimum between notes
spacing-min-ties = Minimum with ties
spacing-before = Space before music
spacing-after = Space after music
spacing-ratio = Spacing ratio
spacing-avoid = Avoid collisions with
spacing-accidentals = Accidentals
spacing-articulations = Articulations
spacing-chords = Chord symbols
spacing-clefs = Clefs
spacing-expressions = Expressions
spacing-hidden = Hidden notes
spacing-ledger-lines = Ledger lines
spacing-lyrics = Lyrics
spacing-notes = Notes and rests
spacing-seconds = Seconds
spacing-stems = Stems
spacing-unisons = Unisons
spacing-manual = Notes moved by hand
spacing-manual-clear = Clear
spacing-manual-ignore = Ignore
spacing-manual-keep = Take into account

play-start = Play
play-pause = Pause
play-rewind = Back to the start
play-measure = Measure
play-beat = Beat { $beat }
play-instrument = Instrument { $number }
play-metronome = Metronome
play-clicks = Click along with the music
play-count-in = Count in one measure before playing
play-swing = Swing
swing-written = As the score says
swing-straight = None
swing-light = Light
swing-standard = Standard
swing-hard = Hard
mixer = Mixer
mixer-mute = Mute
mixer-solo = Solo
mixer-volume = Volume
mixer-pan = Left and right
mixer-reverb = Reverb
mixer-mute-short = M
mixer-solo-short = S
mixer-mute-name = Mute { $name }
mixer-solo-name = Hear { $name } alone
mixer-volume-name = Volume of { $name }
mixer-pan-name = Left or right for { $name }
mixer-reverb-name = Reverb of { $name }
mixer-reset = Reset the mixer
play-failed-title = There is no sound
play-no-output = { $app } could not open the sound card. Check that loudspeakers or headphones are connected, and that no other program keeps them to itself.
play-output-lost = The loudspeakers or headphones were disconnected. Press Play to go on.
play-damaged-sounds = The instrument sounds are damaged. Installing { $app } again repairs them.

change-clef-title = Change Clef
clef-treble = Treble clef
clef-alto = Alto clef
clef-tenor = Tenor clef
clef-bass = Bass clef
clef-percussion = Percussion clef
clef-treble-low = Treble clef, an octave lower
clef-bass-low = Bass clef, an octave lower
clef-baritone = Baritone clef (F clef on the third line)
clef-mezzo-soprano = Mezzo-soprano clef
clef-soprano = Soprano clef
clef-baritone-c = Baritone clef (C clef on the fifth line)
clef-french-violin = French violin clef
clef-sub-bass = Sub-bass clef
clef-treble-high = Treble clef, an octave higher
clef-bass-high = Bass clef, an octave higher
clef-treble-higher = Treble clef, two octaves higher
clef-bass-lower = Bass clef, two octaves lower
clef-tablature = Tablature clef

key-signature-title = Key Signature
key-choice = Key
key-more-sharps = One sharp more, or one flat fewer
key-more-flats = One flat more, or one sharp fewer
key-mode-major = Major
key-mode-minor = Minor
key-major = { $note } major
key-minor = { $note } minor
key-transpose = Transpose notes
key-direction = Direction
key-up = Up
key-down = Down
key-keep = Hold notes to original pitches
key-spelling = Spelling
key-chromatically = Chromatically
key-enharmonically = Enharmonically
key-keep-lines = Hold notes to same staff lines (modally)
pitch-c = C
pitch-d = D
pitch-e = E
pitch-f = F
pitch-g = G
pitch-a = A
pitch-b = B
pitch-sharp = { $note } sharp
pitch-flat = { $note } flat

time-signature-title = Time Signature
time-beats = Number of beats
time-beats-help = Such as 3, or 3+2+2
time-unit = Beat duration
time-abbreviate = Abbreviate, as C or a crossed C
time-rebar = Rebar music

region = Measure region
region-through = Measure { $number } through
region-last = Last measure
region-end = Measure { $number } through end of piece
region-next = Measure { $number } to next change

signature-assign = To write this, hold { $key } and click a measure.

recover-title = Unsaved work from last time
recover-question = { $app } ended before this score was saved. It kept a copy, with all but perhaps the last few seconds of your changes.
backup-failed-title = No safety copy of your work
backup-advice = Save often, because a crash would lose what you did since you last saved.

# Finale keyboard shortcuts to keep (Windows)

Source: the "Keyboard Shortcuts and Special Mouse Clicks" page of Finale's Windows manual (v27 edition, with the 2012 edition used to fill gaps), read 2026-12-31. Descriptions are ours. IDs starting with `KEY` are referenced from [feature-list.md](feature-list.md).

**Not covered:** the page is very long and the copy we could read was cut in places. Shortcuts for the Page Layout, Note Mover, Special Tools, Staff, Text and Time Signature tools are not transcribed, and one Smart Shape row is missing. Fill these in before calling shortcut parity complete.

## Why this matters

Finale users type with numbers for note lengths, and the number means the same length everywhere: **1** = 64th, **2** = 32nd, **3** = 16th, **4** = eighth, **5** = quarter, **6** = half, **7** = whole, **8** = double whole. How the numbers are *applied* differs by method, and that is what must be copied: in Simple Entry the keypad digits choose the length while the digit row adds an interval to the chord, and in Speedy Entry the digit itself enters the note. This should be Melodia's default.

Design rules that follow:

1. Ship a **"Finale" keymap as the default**, with every shortcut editable, plus the laptop set (no numeric keypad).
2. Bind by *typed character* for letters and by *physical key* for digits and the keypad. Shortcuts such as `/ \ [ ] = ' ;` and the digit row sit elsewhere, or need Shift, on French, Belgian, German and other keyboards. Test with those layouts.
3. On the **web version**, browsers keep some keys for themselves, for example Ctrl+N, Ctrl+W and Ctrl+Tab. These need a second binding there.
4. Some keys mean something unusual compared with other programs, such as Ctrl+F (SmartFind) and Ctrl+1 to 3 (zoom). Keep them in the Finale keymap and offer a "modern" keymap beside it.

## KEY-01 Files, editing and view

| Keys | Action |
|---|---|
| Ctrl+Shift+N | Launch window |
| Ctrl+N | New (Setup Wizard by default) |
| Ctrl+O / Ctrl+W / Ctrl+S / Ctrl+P | Open / close / save / print |
| Alt+F4 | Exit |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+Shift+Z | Undo and redo list |
| Ctrl+X / Ctrl+C / Ctrl+V | Cut / copy / paste (paste replaces) |
| Ctrl+I | Insert (paste and push existing music later) |
| Ctrl+Shift+V / Ctrl+Shift+I | Paste / insert through a filter |
| Ctrl+Alt+V | Paste multiple |
| Ctrl+Alt+click target | Paste multiple in one step |
| Ctrl while choosing Cut, Copy, Insert or Paste | Use a clip file instead of the clipboard |
| Ctrl+Alt+F / Ctrl+Alt+Shift+F | Use filter / edit filter |
| Ctrl+A | Select all |
| Backspace | Clear all items in the selection |
| Delete (measure stack selected) | Delete the measures themselves |
| Ctrl+F / Ctrl+Shift+F | Set SmartFind source / apply SmartFind and Paint |
| Ctrl+E | Switch Scroll View and Page View |
| Ctrl+Shift+E | Studio View |
| Ctrl+= / Ctrl+- | Zoom in / out |
| Ctrl+1, 2, 3 | Three custom zoom levels |
| Ctrl+0 | Zoom to a typed percentage |
| Ctrl+] / Ctrl+[ | Fit width / fit in window |
| Double right-click | Go back to the last zoom |
| Ctrl+B | Add bookmark |
| Ctrl+Shift+G | Go to measure |
| Alt+Shift+1 to 4 | Choose layer 1 to 4 |
| Shift+Alt+S | Show active layer only |
| Ctrl+D | Redraw |
| Ctrl+R | Rulers (outside Simple Entry) |
| Page Up / Page Down | Move one screen |
| Ctrl+Page Up / Page Down | Previous / next page in Page View, one screenful in Scroll View |
| Home / End | Left / right one screen (Page View), start / end (Scroll View) |
| Ctrl+Home / Ctrl+End | Beginning / end (Page View) |

## KEY-02 Document, windows and layout

| Keys | Action |
|---|---|
| Ctrl+Alt+A | Document Options |
| Ctrl+K | ScoreManager |
| Ctrl+Shift+M | Mixer |
| Ctrl+Tab | Next window |
| Ctrl+Alt+. / Ctrl+Alt+, / Ctrl+Alt+/ | Next part / previous part / last viewed part |
| Ctrl+U | Update layout |
| Ctrl+Shift+U | Update layout and unlock systems |
| Ctrl+L | Lock systems |
| Ctrl+M | Fit measures |
| Ctrl+4 / Ctrl+5 | Note spacing / beat spacing |
| Ctrl+6 to 9 | Apply a programmed transposition |
| Ctrl+Shift+6 to 9 | Program that transposition |
| Ctrl+click OK or Cancel | OK or cancel every open nested dialog |
| F2 to F12 | Go to a tool you assigned |
| Shift+F2 to F12 | Assign the current tool to that key |

## KEY-03 Selection tool

| Keys | Action |
|---|---|
| Esc, or Ctrl+Shift+A | Switch to the Selection tool from anywhere |
| Double-click or Enter on an item | Open the tool that owns the item |
| + / - | Cycle through overlapping items |
| Click / drag | Whole measure / partial region (Shift+drag forces full measures) |
| Double-click a region | Extend to full measures, then to the whole measure stack |
| Click left of a staff | Select the whole staff |
| Shift+arrows | Extend by note or by staff |
| Ctrl+Shift+Left / Right | Extend by measure |
| Shift+Home / End | Extend to the start / end of the score |
| Shift+Page Up / Page Down | Extend to the top / bottom staff |
| Drag onto a target | Copy there |
| Alt+drag | Copy there and insert |
| Ctrl+click / Ctrl+Shift+click target | Copy to a distant target / copy chosen items only |
| Up / Down (measures selected) | Move measures to the previous / next system |
| 1 / 2 | Implode / explode |
| I / E while dragging | Implode / explode while copying |
| 3 | Elapsed time |
| 4 / 5 | Note spacing / beat spacing |
| 6 to 9 | Programmed transpositions |
| L / U | Lock / unlock systems |

## KEY-04 Metatools (the feature power users miss most)

A metatool is one key that places one marking. Hold the key and click a note.

| Keys | Action |
|---|---|
| Letter or digit + click | Place the marking assigned to that key |
| Shift + letter or digit | Assign a marking to that key |
| Hyphen + click | Repeat the last marking |

They exist for the Articulation, Expression, Tuplet, Time Signature, Clef, Chord, Key Signature, Staff Style and Repeat tools. The user can program all of them. The 2012 page lists built-in assignments only for the Selection tool; whether Finale's stock documents come with preset articulation and expression keys needs checking in the family's own files.

## KEY-05 Simple Entry (caret)

| Keys | Action |
|---|---|
| A to G | Enter that pitch at the caret |
| Enter | Enter the caret's pitch |
| 0, keypad 0, Tab, Shift+Enter, Alt+Enter | Enter a rest |
| Keypad 1 to 8, or Ctrl+Alt+Shift+1 to 8 | Choose the length: 64th to double whole |
| Ctrl+Alt+Shift+0 | Choose 128th |
| Ctrl+keypad 1 to 8 | Choose a rest length |
| Alt+1 to 8 (Alt+0 for 128th) | Change the length of the note just entered or selected |
| . | Add a dot |
| 1 to 8 (digit row) | Add a note that interval above: unison to octave |
| Shift+2 to 9 | Add a note that interval below: second to ninth |
| Ctrl+Shift+9 | Add a ninth above |
| Shift+A to G | Add that pitch to the chord |
| = / - / N | Sharp / flat / natural |
| Shift+= / Shift+- | Double sharp / double flat |
| Keypad + / - | Raise / lower a half step |
| Ctrl+Shift+- | Show or hide a courtesy accidental |
| \ or Alt+E | Change enharmonic spelling |
| Up / Down | Move the caret by a step, or by an octave with Shift |
| Alt+Up / Alt+Down | Move the note just entered |
| Left / Right (Ctrl: by measure) | Select the previous / next entry |
| T or keypad / | Tie to the next note |
| Shift+T | Tie to the previous note |
| Ctrl+F / Ctrl+Shift+F | Flip tie / automatic tie |
| 9 / Alt+9 | Default tuplet / define a tuplet |
| Alt+G | Grace note |
| R | Turn note into rest and back |
| L / Shift+L | Flip stem / default stem |
| / , Shift+/ , Alt+/ | Break or join beam / default beam / flat beam |
| H | Hide or show |
| S | Combine or split a rest with other layers |
| Alt+A or keypad * | Then a metatool key: add an articulation |
| Ctrl+Alt+Shift+A | Keep adding that articulation to following notes |
| X or Alt+X | Then a metatool key: add an expression |
| Alt+C / Alt+K / Alt+T | Change clef / key / time signature |
| Shift+` or Ctrl+R | Repitch: new pitches on the existing rhythm |
| Delete | Delete the note |
| Backspace | Remove the caret or selection |

**Laptop set:** Alt+0 to 8 for lengths, 9 for a tuplet, Shift+A to G to add a pitch, and Alt+Shift+Up or Down for octaves. The other keys mostly match.

**Tablature:** keypad 0 to 9 or A to K for frets 0 to 9; Ctrl+keypad or L to Q for frets 10 to 19; Up and Down change string; + and - change the fret; Ctrl+Alt+1 to 8 set the length.

## KEY-06 Speedy Entry

The loved feature here is **"hold a chord on the MIDI keyboard, press a number, done"**.

| Keys | Action |
|---|---|
| Hold MIDI note(s) + 1 to 8 | Enter the note or chord with that length |
| 1 to 8 with nothing held | Enter a rest (MIDI), or enter at the crossbar (no MIDI), or change a length |
| Ctrl+0 | 128th |
| Caps Lock, then 1 to 8 | Lock a length and just play pitches |
| Caps Lock with Q to U, A to J, Z to M | High, middle and low octave of C to B from the computer keyboard |
| , / I / K (Caps Lock) | Shift those octaves up / down / reset |
| Left / Right | Previous / next entry |
| Ctrl+Left / Right | First entry / just after the last entry |
| [ or Shift+Left / ] or Shift+Right | Previous / next measure |
| Shift+Up / Down | Frame to the staff above / below |
| Up / Down | Move the crossbar |
| ' / Shift+' | Voice 1 or 2 / next layer |
| Insert | Insert mode |
| . | Dot |
| Ctrl+2 to 8 / Ctrl+1 | Start a tuplet of 2 to 8 / define one |
| ; or G, and ` | Grace note, and slashed grace note |
| S / F / N / X / V | Sharp / flat / natural / double sharp / double flat |
| + / - | Raise / lower a half step |
| * / P | Show or hide accidental / parentheses |
| 9 / Ctrl+9 | Enharmonic spelling for one note / for the measure |
| = or T / Shift+T | Tie forward / tie back |
| Ctrl+F / Ctrl+Shift+F | Flip tie / automatic tie |
| / or B, Shift+B, \ | Break or join beam / default beam / flat beam |
| L / Ctrl+L | Flip stem / automatic stem |
| Enter / Backspace | Add / remove a chord note |
| R | Turn into a rest |
| O or H | Hide or show |
| Delete | Delete the entry |
| 0 | Leave the measure and return |

## KEY-07 Lyrics, chords, expressions and Smart Shapes

| Keys | Action |
|---|---|
| Up / Down (typing lyrics into the score) | Previous / next verse |
| Ctrl+[ / ' / ] | Justify a syllable left / centre / right |
| Ctrl+Shift+[ / ' / ] | Align syllables left / centre / right |
| Ctrl+click (Click Assignment) | Place all remaining syllables |
| `:0` typed after a chord root | Pick a chord suffix from a list |
| Ctrl+Up / Down (expression) | Copy to the staff above / below |
| Ctrl+Home / End (expression) | Copy to all staves above / below |
| Ctrl+Alt+Enter (expression) | Copy to all staves |
| Alt+drag (expression) | Move without changing what it is attached to |
| Hold a letter + drag (Smart Shape) | Draw that shape: S slur, T trill, 8 octave line, H hammer-on, P pull-off, B bend |
| F / Ctrl+F / Alt+Shift+F | Flip a slur / flip with reversed linking / automatic |
| Tab / Esc | Next handle / hide the extra handles |
| Shift+drag the middle handle | Change height and angle together |
| Backspace (tuplet) | Reset manual bracket and number moves |

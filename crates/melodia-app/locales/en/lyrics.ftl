menu-chord = Chord
menu-lyrics = Lyrics
lyric-line = { $kind ->
   *[verse] Verse { $number }
    [chorus] Chorus { $number }
    [section] Section { $number }
}
lyric-line-previous = Previous verse, chorus or section
lyric-line-next = Next verse, chorus or section
typing-lyric = { $kind ->
   *[verse] Syllable, verse { $number }
    [chorus] Syllable, chorus { $number }
    [section] Syllable, section { $number }
}
typing-chord = Chord symbol
chords-play = Play Chord Symbols
lyrics-window = Lyrics Window
lyrics-text = { $kind ->
   *[verse] Words of verse { $number }
    [chorus] Words of chorus { $number }
    [section] Words of section { $number }
}
lyrics-click = Click Assignment
lyrics-click-help = Click a note to give it the next word. Ctrl+click goes on until no word is left.
lyrics-waiting = { $count ->
    [0] { "" }
    [one] 1 syllable without a note
   *[other] { $count } syllables without a note
}
lyrics-lower = Lower the lyrics by (staff spaces):
lyrics-lower-all = Everywhere
lyrics-lower-staff = On this staff
lyrics-lower-system = In this system
lyrics-later = Move Words Right from Here
lyrics-later-gap = Move Words Right up to the Next Free Note
lyrics-earlier = Move Words Left to Here
lyrics-earlier-gap = Move Words Left up to the Next Free Note
lyrics-number = Include Lyric Number
lyrics-auto-number = Auto-Number
lyrics-number-verses = Verses
lyrics-number-choruses = Choruses
lyrics-number-sections = Sections
lyrics-text-side = Justification
lyrics-text-left = Left Edge of the Syllable
lyrics-text-centre = Middle of the Syllable
lyrics-text-right = Right Edge of the Syllable
lyrics-note-side = Alignment
lyrics-note-left = Left of the Note
lyrics-note-centre = Middle of the Note
lyrics-note-right = Right of the Note
lyrics-usual-place = Usual Place
lyrics-clone = { $kind ->
   *[verse] Clone Verse { $number } to
    [chorus] Clone Chorus { $number } to
    [section] Clone Section { $number } to
}
lyrics-staff = { $name } (staff { $number })

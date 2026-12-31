menu-chord = Accord
menu-lyrics = Paroles
lyric-line = { $kind ->
   *[verse] Couplet { $number }
    [chorus] Refrain { $number }
    [section] Section { $number }
}
lyric-line-previous = Couplet, refrain ou section d’avant
lyric-line-next = Couplet, refrain ou section d’après
typing-lyric = { $kind ->
   *[verse] Syllabe, couplet { $number }
    [chorus] Syllabe, refrain { $number }
    [section] Syllabe, section { $number }
}
typing-chord = Accord
chords-play = Jouer les accords chiffrés
lyrics-window = Fenêtre des paroles
lyrics-text = { $kind ->
   *[verse] Paroles du couplet { $number }
    [chorus] Paroles du refrain { $number }
    [section] Paroles de la section { $number }
}
lyrics-click = Placer par clic
lyrics-click-help = Cliquer sur une note lui donne la syllabe suivante. Ctrl+clic continue tant qu’il en reste.
lyrics-waiting = { $count ->
    [0] { "" }
    [one] 1 syllabe sans note
   *[other] { $count } syllabes sans note
}
lyrics-lower = Abaisser les paroles de (interlignes) :
lyrics-lower-all = Partout
lyrics-lower-staff = Sur cette portée
lyrics-lower-system = Dans ce système
lyrics-later = Décaler les paroles à droite depuis cette note
lyrics-later-gap = Décaler à droite jusqu’à la prochaine note libre
lyrics-earlier = Décaler les paroles à gauche vers cette note
lyrics-earlier-gap = Décaler à gauche jusqu’à la prochaine note libre
lyrics-number = Mettre le numéro devant cette syllabe
lyrics-auto-number = Numéroter automatiquement
lyrics-number-verses = Couplets
lyrics-number-choruses = Refrains
lyrics-number-sections = Sections
lyrics-text-side = Justification
lyrics-text-left = Bord gauche de la syllabe
lyrics-text-centre = Milieu de la syllabe
lyrics-text-right = Bord droit de la syllabe
lyrics-note-side = Alignement
lyrics-note-left = À gauche de la note
lyrics-note-centre = Au milieu de la note
lyrics-note-right = À droite de la note
lyrics-usual-place = Place habituelle
lyrics-clone = { $kind ->
   *[verse] Copier le couplet { $number } vers
    [chorus] Copier le refrain { $number } vers
    [section] Copier la section { $number } vers
}
lyrics-staff = { $name } (portée { $number })

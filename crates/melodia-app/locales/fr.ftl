menu-file = Fichier
menu-edit = Édition
menu-document = Document
menu-view = Affichage
menu-window = Fenêtre
menu-help = Aide

file-new = Nouveau
file-open = Ouvrir…
file-recent = Ouvrir un fichier récent
file-save = Enregistrer
file-save-as = Enregistrer sous…
file-export = Exporter
file-export-pdf = PDF…
file-export-all-pdfs = PDF du conducteur et des parties…
file-export-word = Word…
file-export-pictures = Images…
file-export-musicxml = MusicXML…
file-info = Informations sur le fichier…
file-print = Imprimer…
file-exit = Quitter

edit-undo = Annuler
edit-redo = Rétablir
edit-cut = Couper
edit-copy = Copier
edit-paste = Coller
edit-insert = Insérer
edit-clear = Effacer tout
edit-delete-measures = Supprimer les mesures
edit-select-all = Tout sélectionner
edit-preferences = Préférences…

view-scroll = Vue déroulante
view-pages-single = Pages seules
view-pages-facing = Pages en vis-à-vis
view-pages-rows = Pages en rangées
view-zoom-in = Zoom avant
view-zoom-out = Zoom arrière
view-zoom-preset = { $percent } %
view-zoom-to = Autre zoom…
view-fit-page = Ajuster à la fenêtre
view-fit-width = Ajuster à la largeur
view-next-screen = Écran suivant
view-previous-screen = Écran précédent
view-screen-left = Un écran à gauche
view-screen-right = Un écran à droite
view-next-page = Page suivante
view-previous-page = Page précédente
view-first-page = Première page
view-last-page = Dernière page
view-go-to-page = Aller à la page…

help-about = À propos

file-info-title = Informations sur le fichier
info-title = Titre
info-subtitle = Sous-titre
info-composer = Compositeur
info-arranger = Arrangeur
info-lyricist = Parolier
info-copyright = Copyright
info-description = Description
info-measures = Mesures
info-file = Fichier

about-title = { $app }
about-version = Version { $version }
test-build = Version de test { $number }
about-licence = Libre et open source, sous licence MIT.

page-label = Page { $number } sur { $count }
score-label = Partition

key-page-up = Pg préc.
key-page-down = Pg suiv.
key-home = Début
key-end = Fin
key-backspace = Retour arrière
key-delete = Suppr

status-layer = Calque { $number }
status-voice = Voix { $number }
status-tuplet = Ensuite : groupe de { $count }
status-inserts = Insertion
status-page = { $number } sur { $count }
status-zoom = { $percent } %
status-opening = Ouverture de { $name }…
status-exporting = Exportation de { $name }…
status-exported = { $name } est exporté.
status-printing = Impression de { $name }…
status-printed = { $name } a été envoyé à l’imprimante.

hint-selection = Sélection : cliquer sur une mesure ou glisser sur des notes, puis les copier, coller ou supprimer
hint-simple-entry = Saisie simple : A à G écrivent les notes, 0 un silence, le pavé numérique choisit la durée. Ou cliquer sur une portée.
hint-speedy-entry = Saisie rapide : les flèches déplacent, 1 à 8 écrivent, Entrée complète un accord, 0 quitte
hint-clef = Clé : double-cliquer sur une mesure ou une sélection. Ou maintenir 1, 2, 3 ou 4 et cliquer entre les notes.
hint-key-signature = Armure : double-cliquer sur une mesure ou une sélection. Ou maintenir une touche et cliquer : 8 donne do majeur, 1 à 7 donnent les dièses.
hint-time-signature = Chiffrage de mesure : double-cliquer sur une mesure ou une sélection. Ou maintenir 2 à 9 et cliquer.
hint-expression = Expression : double-cliquer à l’endroit voulu. Ou maintenir une touche et cliquer : 4 donne f, 7 donne p, R rit., M un repère.
hint-articulation = Articulation : cliquer sur une note, ou faire glisser sur plusieurs. Ou maintenir une touche et cliquer : S staccato, A accent, E tenuto, F point d’orgue.
hint-waits = Maintenant une touche de cet outil : S staccato, 4 forte, 3 pour 3/4, etc. Entrée ouvre la liste, Échap revient.
hint-hand-grabber = Main : glisser pour déplacer la page
hint-zoom = Zoom : cliquer pour agrandir, Ctrl+clic pour réduire

ask-zoom-title = Zoom
ask-zoom = Pourcentage :
ask-page-title = Aller à la page
ask-page = Page :

refusal-gone = Cet élément n’est plus dans la partition.
refusal-too-long = Il n’y a plus de place pour cela dans la mesure.
refusal-out-of-range = Cette note est trop haute ou trop basse.
refusal-not-possible = Cela n’est pas possible ici.

ask-save-title = Enregistrer les modifications ?
ask-save = Les modifications de « { $name } » ne sont pas encore enregistrées. Sans enregistrement, elles seront perdues.
ask-save-new = Cette nouvelle partition n’est pas encore enregistrée. Sans enregistrement, elle sera perdue.

open-scores = Partitions
open-failed-title = Ce fichier ne s’est pas ouvert
open-missing = Le fichier n’est plus là.
open-unreadable = Le fichier n’a pas pu être lu sur le disque.
open-unknown = Ce type de fichier ne peut pas encore être ouvert.
open-damaged = Le fichier est endommagé.
open-too-large = Le fichier est trop grand pour être une partition.
open-not-a-score = Le fichier ne contient pas de partition lisible.
open-newer = Une version plus récente de { $app } a enregistré ce fichier.
open-report-title = Partition à vérifier
open-report = La partition est ouverte, mais tout n’a pas été repris :
open-left-out = { $count ->
    [one] { $count } élément a été laissé de côté.
   *[other] { $count } éléments ont été laissés de côté.
}

save-own = Partitions { $app }
save-mxl = MusicXML compressé
save-musicxml = MusicXML
save-failed-title = Ce fichier n’a pas été enregistré
save-denied = { $app } n’a pas le droit d’écrire ici. Choisissez un autre dossier.
save-full = Le disque est plein.
save-unwritable = Le fichier n’a pas pu être écrit sur le disque.
save-exists = Un fichier porte déjà ce nom. Choisissez un autre nom.
save-pages-exist = Certaines de ces pages existent déjà. Choisissez un autre nom.
export-pdf = PDF
export-pictures-title = Exporter des images
export-format = Format
export-png = Image PNG
export-webp = Image WebP (fichiers plus petits)
export-svg = Dessin SVG (net à toute taille)
export-svg-hint = Les versions récentes de Word peuvent insérer des dessins SVG.
export-sharpness = Netteté
export-transparent = Papier transparent
export-too-large = L’image serait trop grande. Choisissez une netteté plus faible.
export-failed = Le fichier n’a pas pu être créé.
part-pages = Des pages, comme dans la partition
part-lines = Chaque système séparément
part-measures = Les mesures sélectionnées
part-measures-hint = Sélectionnez d’abord des mesures avec l’outil Sélection.
part-time = Avec le chiffrage de mesure
part-barline = Avec la barre de mesure à la fin
part-names = Avec les noms des instruments
part-numbers = Avec le numéro de mesure
part-page = page
part-line = système
export-word = Document Word
export-word-title = Exporter vers Word
export-word-hint = La musique est insérée en images nettes, à leur taille réelle. Pour changer des notes, modifiez-les ici et exportez à nouveau.
pages-all = Toutes les pages
pages-current = Cette page
pages-some = Pages
pages-example = 1-3, 5
pages-wrong = Indiquez des pages entre 1 et { $count }, par exemple 1-3, 5.

print-title = Imprimer
print-printer = Imprimante
print-set-up = Propriétés…
print-no-printer = Cet ordinateur n’a pas d’imprimante. Ajoutez-en une dans les réglages du système, ou exportez un PDF.
print-only = Ce qui est ouvert : { $name }
print-all = Conducteur et parties
print-each = Copies de chacun (0 pour l’omettre) :
print-no-copies = Rien ne serait imprimé. Demandez au moins une copie.
print-sides = Paires ou impaires
print-both = Toutes les pages
print-odd = Pages impaires seulement
print-even = Pages paires seulement
print-nothing = Aucune des pages choisies n’est de ce genre.
print-copies = Copies
print-reverse = Dernière page en premier
print-fit = Adapter au papier
print-failed-title = Cette partition n’a pas été imprimée
print-unreachable = L’imprimante est injoignable.
print-gave-up = L’imprimante a signalé un problème.
save-nothing = La partition ne contient pas de musique.
save-report-title = Vérifiez le fichier exporté
save-report = Le fichier est enregistré, mais MusicXML ne peut pas tout contenir :
untitled = Sans titre
left-out-line = { $count ->
    [one] { $count } ligne aux extrémités incertaines a été laissée de côté.
   *[other] { $count } lignes aux extrémités incertaines ont été laissées de côté.
}
left-out-note = { $count ->
    [one] { $count } note sans durée a été laissée de côté.
   *[other] { $count } notes sans durée ont été laissées de côté.
}
left-out-hidden-mark = { $count ->
    [one] { $count } indication de lecture cachée a été laissée de côté.
   *[other] { $count } indications de lecture cachées ont été laissées de côté.
}
left-out-mix = { $count ->
    [one] La réverbération, le muet ou le solo de { $count } instrument a été laissé de côté.
   *[other] La réverbération, le muet ou le solo de { $count } instruments a été laissé de côté.
}
left-out-symbol = { $count ->
    [one] { $count } symbole spécial sur une note a été laissé de côté.
   *[other] { $count } symboles spéciaux sur des notes ont été laissés de côté.
}
left-out-text-symbol = { $count ->
    [one] { $count } symbole musical dans un texte a été laissé de côté.
   *[other] { $count } symboles musicaux dans des textes ont été laissés de côté.
}
left-out-staff-style = { $count ->
    [one] { $count } style de portée a été laissé de côté.
   *[other] { $count } styles de portée ont été laissés de côté.
}
finale-timed-out = La lecture de ce fichier Finale prenait trop de temps et a été arrêtée.
finale-reader-missing = La partie du programme qui lit les fichiers Finale est absente. Une réinstallation devrait suffire.
finale-reader-failed = Ce fichier Finale n’a pas pu être lu.
finale-key = Tonalités spéciales, remplacées par do majeur : { $count }
finale-time-signature = Chiffrages de mesure spéciaux, remplacés par des chiffrages ordinaires : { $count }
finale-barline = Barres de mesure dessinées, remplacées par des barres ordinaires : { $count }
finale-jump = Indications de reprise affichées mais non jouées : { $count }
finale-measure-numbers = Numéros de mesure de forme spéciale, remplacés par de simples numéros : { $count }
finale-hidden-ending = Crochets de fin de reprise masqués, maintenant visibles : { $count }
finale-clef = Clés inconnues, remplacées par des clés de sol : { $count }
finale-staff-lines = Portées à l’interligne spécial, maintenant régulier : { $count }
finale-staff-setting = Réglages de portée laissés de côté : { $count }
finale-name-change = Noms de portée qui changent en cours de route, maintenant fixes : { $count }
finale-duration = Valeurs de note inhabituelles, affichées avec la valeur la plus proche : { $count }
finale-tuplet = N-olets incohérents, supprimés : { $count }
finale-timing = Endroits où des notes commencent à un autre moment que dans Finale : { $count }
finale-notehead = Têtes de note spéciales, remplacées par des têtes ordinaires : { $count }
finale-cross-staff = Notes affichées sur leur propre portée au lieu de celle d’un autre instrument : { $count }
finale-articulation = Articulations dessinées ou inconnues, laissées de côté : { $count }
finale-shape-expression = Expressions dessinées, laissées de côté : { $count }
finale-enclosure = Cadres autour de textes, laissés de côté : { $count }
finale-only-some-layouts = Indications réservées à la partition ou aux parties, maintenant dans les deux : { $count }
finale-slur-shape = Liaisons sur deux systèmes ajustées à la main, maintenant avec une courbe automatique : { $count }
finale-line = Lignes qui n’ont pas pu être reprises telles quelles : { $count }
finale-chord-symbol = Chiffrages d’accord incomplets : { $count }
finale-fretboard = Diagrammes de guitare laissés de côté : { $count }
finale-text-symbol = Symboles ou valeurs automatiques, comme la date, absents des textes : { $count }
finale-problem = Problèmes trouvés dans le fichier lui-même : { $count }

preferences-title = Préférences
preferences-language = Langue
language-system = Celle de l’ordinateur
preferences-theme = Couleurs
theme-system = Celles de l’ordinateur
theme-light = Clair
theme-dark = Sombre
preferences-scale = Taille de l’interface
preferences-zoom = Zoom de Ctrl+{ $key }

palette-main = Outils principaux
palette-simple-entry = Palette de saisie simple
palette-move = Déplacer { $palette }
palette-left = Ancrer à gauche
palette-right = Ancrer à droite
palette-top = Ancrer en haut
palette-bottom = Ancrer en bas
palette-float = Flotter sur la partition

tool-selection = Sélection
tool-staff = Portée
tool-key-signature = Armure
tool-time-signature = Chiffrage de mesure
tool-clef = Clé
tool-measure = Mesure
tool-simple-entry = Saisie simple
tool-speedy-entry = Saisie rapide
tool-hyperscribe = HyperScribe
tool-tuplet = N-olet
tool-smart-shape = Formes intelligentes
tool-articulation = Articulation
tool-expression = Expression
tool-repeat = Reprise
tool-lyrics = Paroles
tool-chord = Accord
tool-text = Texte
tool-resize = Taille
tool-page-layout = Mise en page
tool-hand-grabber = Main
tool-zoom = Zoom

note-double-whole = Carrée
note-whole = Ronde
note-half = Blanche
note-quarter = Noire
note-eighth = Croche
note-sixteenth = Double croche
note-thirty-second = Triple croche
note-sixty-fourth = Quadruple croche
note-dot = Point
note-rest = Silence
note-sharp = Dièse
note-flat = Bémol
note-natural = Bécarre
note-tie = Liaison de prolongation
note-tuplet = Note de n-olet
note-grace = Appoggiature
note-eraser = Gomme

dialog-ok = OK
dialog-save = Enregistrer
dialog-discard = Ne pas enregistrer
dialog-cancel = Annuler
dialog-apply = Appliquer
dialog-close = Fermer
dialog-open = Ouvrir la copie
dialog-delete = Supprimer la copie

part-open = Ouvrir une partie
part-next = Partie suivante
part-previous = Partie précédente
part-last = Dernière partie affichée
part-score = Conducteur
part-unnamed = Partie sans nom
parts-manage = Gérer les parties…
parts-title = Gérer les parties
parts-list = Parties
parts-none = Il n’y a pas encore de parties. « Générer les parties » en crée une pour chaque instrument.
parts-generate = Générer les parties
parts-new = Nouvelle partie
parts-delete = Supprimer
parts-up = Monter
parts-down = Descendre
parts-name = Nom de la partie
parts-staves = Portées de cette partie
parts-piece = Pièce { $number }
parts-staff = Portée { $number }
parts-staff-of = { $name } (portée { $number })
parts-without-staves = Chaque partie a besoin d’au moins une portée.

document-options = Options du document…
document-options-title = Options du document
options-categories = Catégories
options-units = Unités :
options-reset = Tout réinitialiser
options-beams = Ligatures
options-fonts = Polices
options-spacing = Espacement musical

unit-evpu = EVPU
unit-inches = Pouces
unit-centimetres = Centimètres
unit-points = Points
unit-picas = Picas
unit-spaces = Interlignes

beams-style = La pente suit
beams-style-end = Les notes extrêmes
beams-style-standard = La note standard
beams-style-extreme = La note la plus haute ou basse
beams-style-flat = Toujours horizontale
beams-sizes = Dimensions
beams-thickness = Épaisseur
beams-separation = Distance entre ligatures
beams-slope = Pente maximale
beams-broken = Longueur des tronçons
beams-middle-distance = Distance de la ligne médiane
beams-stem-extension = Allongement des hampes
beams-rules = Règles
beams-eighths-four-four = Grouper quatre croches en mesure à 4/4
beams-rests = Inclure les silences
beams-over-rests = Prolonger au-dessus des silences
beams-half-stems = Demi-hampes sur les silences
beams-within-space = Autoriser dans un interligne
beams-grace-notes = Ligaturer les appoggiatures
beams-split-secondary = Couper les ligatures secondaires aux temps
beams-across-barlines = Ligaturer par-dessus les barres

fonts-elements = Police de chaque élément
fonts-family = { $element } : police
fonts-size = { $element } : taille
fonts-music = Notes
fonts-key = Armures
fonts-clef = Clés
fonts-time = Chiffrages
fonts-chord = Accords
fonts-lyrics = Paroles
fonts-staff-names = Noms de portées
fonts-measure-numbers = Numéros de mesure
fonts-tuplet = N-olets
fonts-text = Blocs de texte

spacing-lengths = Distances
spacing-min-measure = Largeur minimale de mesure
spacing-max-measure = Largeur maximale de mesure
spacing-min-notes = Minimum entre les notes
spacing-min-ties = Minimum avec liaisons
spacing-before = Espace avant la musique
spacing-after = Espace après la musique
spacing-ratio = Rapport d’espacement
spacing-avoid = Éviter les collisions avec
spacing-accidentals = Altérations
spacing-articulations = Articulations
spacing-chords = Accords chiffrés
spacing-clefs = Clés
spacing-expressions = Expressions
spacing-hidden = Notes cachées
spacing-ledger-lines = Lignes supplémentaires
spacing-lyrics = Paroles
spacing-notes = Notes et silences
spacing-seconds = Secondes
spacing-stems = Hampes
spacing-unisons = Unissons
spacing-manual = Notes déplacées à la main
spacing-manual-clear = Effacer
spacing-manual-ignore = Ignorer
spacing-manual-keep = Prendre en compte

play-start = Lecture
play-pause = Pause
play-rewind = Revenir au début
play-measure = Mesure
play-beat = Temps { $beat }
play-instrument = Instrument { $number }
play-metronome = Métronome
play-clicks = Battre la mesure pendant la lecture
play-count-in = Décompter une mesure avant la lecture
play-swing = Swing
swing-written = Selon la partition
swing-straight = Aucun
swing-light = Léger
swing-standard = Standard
swing-hard = Fort
mixer = Table de mixage
mixer-mute = Muet
mixer-solo = Solo
mixer-volume = Volume
mixer-pan = Gauche et droite
mixer-reverb = Réverbération
mixer-mute-short = M
mixer-solo-short = S
mixer-mute-name = Rendre muet : { $name }
mixer-solo-name = Entendre seul : { $name }
mixer-volume-name = Volume : { $name }
mixer-pan-name = Gauche ou droite : { $name }
mixer-reverb-name = Réverbération : { $name }
mixer-reset = Réinitialiser la table de mixage
play-failed-title = Il n’y a pas de son
play-no-output = { $app } n’a pas pu ouvrir la carte son. Vérifiez que des haut-parleurs ou un casque sont branchés et qu’aucun autre programme ne les occupe.
play-output-lost = Les haut-parleurs ou le casque ont été débranchés. Appuyez sur Lecture pour continuer.
play-damaged-sounds = Les sons des instruments sont endommagés. Réinstaller { $app } les répare.

articulation-title = Choix d’articulation
mark-assign = Pour écrire ceci, maintenir { $key } et cliquer sur une note.
mark-side = Côté
mark-side-auto = Automatique
mark-side-above = Au-dessus
mark-side-below = Au-dessous
mark-staccato = Staccato
mark-staccatissimo = Staccatissimo
mark-tenuto = Tenuto
mark-portato = Tenuto et staccato
mark-accent = Accent
mark-marcato = Marcato
mark-accent-staccato = Accent et staccato
mark-accent-tenuto = Accent et tenuto
mark-marcato-staccato = Marcato et staccato
mark-marcato-tenuto = Marcato et tenuto
mark-fermata = Point d’orgue
mark-fermata-short = Point d’orgue court
mark-fermata-long = Point d’orgue long
mark-trill = Trille
mark-short-trill = Trille court
mark-mordent = Mordant
mark-turn = Gruppetto
mark-inverted-turn = Gruppetto renversé
mark-rolled = Accord arpégé
mark-rolled-up = Accord arpégé vers le haut
mark-rolled-down = Accord arpégé vers le bas
mark-not-rolled = Non arpégé
mark-up-bow = Poussé
mark-down-bow = Tiré
mark-harmonic = Harmonique ou corde à vide
mark-plus = Signe plus : son bouché ou pizzicato de la main gauche
mark-breath = Respiration
mark-caesura = Césure
mark-finger-1 = Doigté 1
mark-finger-2 = Doigté 2
mark-finger-3 = Doigté 3
mark-finger-4 = Doigté 4
mark-finger-5 = Doigté 5
mark-pedal = Pédale enfoncée
mark-pedal-up = Pédale relevée
mark-tremolo-1 = Trémolo, une barre
mark-tremolo-2 = Trémolo, deux barres
mark-tremolo-3 = Trémolo, trois barres

expression-title = Choix d’expression
expression-dynamics = Nuances
expression-tempo-marks = Indications de tempo
expression-tempo-alterations = Changements de tempo
expression-expressive = Texte d’expression
expression-technique = Texte de technique
expression-rehearsal-marks = Repères de répétition
expression-rehearsal-help = Sans texte à lui, un repère reçoit tout seul la lettre ou le numéro qui suit.
expression-words = Texte
expression-words-after = Texte à la suite
expression-own-text = Texte personnel
expression-metronome = Indication métronomique
expression-unit = Temps
expression-per-minute = Temps par minute
expression-show = L’imprimer
expression-staff = Sur cette portée
expression-staves = Sur toutes les portées
expression-hidden = La jouer sans l’imprimer
note-dotted-quarter = Noire pointée
note-dotted-eighth = Croche pointée

change-clef-title = Changer de clé
clef-treble = Clé de sol
clef-alto = Clé d’ut 3e ligne (alto)
clef-tenor = Clé d’ut 4e ligne (ténor)
clef-bass = Clé de fa
clef-percussion = Clé de percussion
clef-treble-low = Clé de sol, une octave plus bas
clef-bass-low = Clé de fa, une octave plus bas
clef-baritone = Clé de fa 3e ligne (baryton)
clef-mezzo-soprano = Clé d’ut 2e ligne (mezzo-soprano)
clef-soprano = Clé d’ut 1re ligne (soprano)
clef-baritone-c = Clé d’ut 5e ligne (baryton)
clef-french-violin = Clé de sol 1re ligne (violon français)
clef-sub-bass = Clé de fa 5e ligne
clef-treble-high = Clé de sol, une octave plus haut
clef-bass-high = Clé de fa, une octave plus haut
clef-treble-higher = Clé de sol, deux octaves plus haut
clef-bass-lower = Clé de fa, deux octaves plus bas
clef-tablature = Clé de tablature

key-signature-title = Armure
key-choice = Tonalité
key-more-sharps = Un dièse de plus, ou un bémol de moins
key-more-flats = Un bémol de plus, ou un dièse de moins
key-mode-major = Majeur
key-mode-minor = Mineur
key-major = { $note } majeur
key-minor = { $note } mineur
key-transpose = Transposer les notes
key-direction = Direction
key-up = Vers le haut
key-down = Vers le bas
key-keep = Garder la hauteur des notes
key-spelling = Écriture
key-chromatically = Chromatique
key-enharmonically = Enharmonique
key-keep-lines = Garder les notes sur leurs lignes (modal)
pitch-c = Do
pitch-d = Ré
pitch-e = Mi
pitch-f = Fa
pitch-g = Sol
pitch-a = La
pitch-b = Si
pitch-sharp = { $note } dièse
pitch-flat = { $note } bémol

time-signature-title = Chiffrage de mesure
time-beats = Nombre de temps
time-beats-help = Par exemple 3, ou 3+2+2
time-unit = Unité de temps
time-abbreviate = Abréger, par C ou C barré
time-rebar = Refaire les barres de mesure

region = Mesures
region-through = De la mesure { $number } à la mesure
region-last = Dernière mesure
region-end = De la mesure { $number } à la fin
region-next = De la mesure { $number } au prochain changement

signature-assign = Pour l’écrire, maintenir { $key } et cliquer sur une mesure.

recover-title = Travail non enregistré de la dernière fois
recover-question = { $app } s’est arrêté avant l’enregistrement de cette partition. Il en a gardé une copie, sans peut-être vos toutes dernières secondes de travail.
backup-failed-title = Aucune copie de secours de votre travail
backup-advice = Enregistrez souvent, car un arrêt imprévu ferait perdre ce que vous avez fait depuis.

use melodia_model::{
    AccidentalDisplay, Alteration, Anchor, ArpeggioDirection, Articulation, ArticulationKind, Beam,
    ChordNote, ChordSymbol, Clef, ClefChange, Dynamic, Ending, Entry, Expression, ExpressionKind,
    Fraction, Grace, KeyChange, KeySignature, Line, LineKind, LineStyle, LyricConnection,
    LyricLine, Metronome, Mode, Navigation, NavigationKind, Note, NoteValue, Passage, Placement,
    Position, Scope, Step, Syllable, Tempo, TextRun, TextStyle, Tie, TimePart, TimeSignature,
    TimeSymbol, Tremolo, Tuplet, Until,
};

use super::*;
use crate::{MusicXmlOptions, read_musicxml};

const NATURAL: Alteration = Alteration::NATURAL;

/// A document with one instrument, to fill in.
fn document(clefs: &[Clef], measures: usize) -> Document {
    Document::with_instrument("Piano", clefs, measures)
}

fn note(document: &mut Document, value: NoteValue, step: Step, octave: i8) -> Entry {
    let ids = &mut document.ids;
    let pitch = melodia_model::Pitch::new(step, NATURAL, octave);
    let note = Note::new(ids.next(), pitch);
    Entry::chord(ids.next(), value, vec![note])
}

/// Puts entries in the first layer of a staff.
fn put(document: &mut Document, measure: usize, staff: usize, entries: Vec<Entry>) {
    let piece = &mut document.pieces[0];
    let staff = piece.staves[staff].id;
    piece.measures[measure].staff_mut(staff).layers[0].first = entries;
}

fn write(document: &Document) -> String {
    let export = write_musicxml(document, &document.pieces[0], "Test");
    assert!(export.left_out.is_empty(), "{:?}", export.left_out);
    export.xml
}

/// Writes a document and reads it again.
fn again(document: &Document) -> Piece {
    let xml = write(document);
    let import = read_musicxml(xml.as_bytes(), MusicXmlOptions::default()).unwrap();
    import.document.pieces.into_iter().next().unwrap()
}

fn first_layer(piece: &Piece, measure: usize, staff: usize) -> &[Entry] {
    let staff = piece.staves[staff].id;
    &piece.measures[measure].music[&staff].layers[0].first
}

#[test]
fn an_empty_score_keeps_its_measures_and_signatures() {
    let mut empty = document(&[Clef::TREBLE, Clef::BASS], 3);
    let piece = &mut empty.pieces[0];
    piece.info.title = "Rain & <Sun>".to_owned();
    piece.info.composer = "Anon.".to_owned();
    piece.measures[0].time = Some(TimeSignature {
        parts: vec![TimePart {
            counts: vec![3, 2],
            unit: NoteValue::Eighth,
        }],
        symbol: TimeSymbol::Numbers,
    });
    let key = KeySignature {
        fifths: -3,
        mode: Mode::Minor,
    };
    piece.measures[1].key = Some(KeyChange { key, hidden: true });
    let staff = piece.staves[1].id;
    piece.measures[1].staff_mut(staff).clefs = vec![ClefChange {
        at: Fraction::QUARTER,
        clef: Clef::TENOR,
        hidden: false,
    }];
    piece.measures[2].ending = Some(Ending {
        id: empty.ids.next(),
        passes: vec![1, 2],
        text: None,
        measures: 1,
        closed: true,
    });
    piece.measures[2].repeat_end = Some(3);

    let read = again(&empty);
    let piece = &empty.pieces[0];
    assert_eq!(read.info, piece.info);
    assert_eq!(read.measures.len(), 3);
    assert_eq!(read.measures[0].time, piece.measures[0].time);
    assert_eq!(read.measures[1].key, piece.measures[1].key);
    assert_eq!(
        read.measures[1].music[&read.staves[1].id].clefs,
        piece.measures[1].music[&staff].clefs
    );
    let ending = read.measures[2].ending.as_ref().unwrap();
    assert_eq!(
        (ending.passes.as_slice(), ending.closed),
        (&[1, 2][..], true)
    );
    assert_eq!(read.measures[2].repeat_end, Some(3));
}

#[test]
fn staves_keep_their_size_and_lines() {
    let mut empty = document(&[Clef::TREBLE, Clef::BASS], 1);
    empty.pieces[0].staves[0].attributes.size = 70;
    empty.pieces[0].staves[1].attributes.lines = 1;
    let piece = again(&empty);
    let found = piece.staves.iter().map(|staff| &staff.attributes);
    let found: Vec<_> = found.map(|own| (own.size, own.lines)).collect();
    assert_eq!(found, [(70, 5), (100, 1)]);
}

#[test]
fn a_transposing_instrument_is_written_as_it_reads() {
    let mut clarinet = document(&[Clef::TREBLE], 1);
    clarinet.pieces[0].instruments[0].transposition = melodia_model::Interval {
        steps: 1,
        semitones: 2,
    };
    let entry = note(&mut clarinet, NoteValue::Whole, Step::E, 4);
    put(&mut clarinet, 0, 0, vec![entry]);
    let staff = clarinet.pieces[0].staves[0].id;
    let chord = ChordSymbol {
        id: clarinet.ids.next(),
        staff,
        at: Fraction::ZERO,
        root: Some(ChordNote {
            step: Step::B,
            alteration: Alteration::FLAT,
        }),
        suffix: "maj7".to_owned(),
        bass: None,
    };
    clarinet.pieces[0].measures[0].chords.push(chord.clone());

    let xml = write(&clarinet);
    // E sounds, and F sharp is written, in D major.
    assert!(xml.contains("<step>F</step>\n<alter>1</alter>"), "{xml}");
    assert!(xml.contains("<fifths>2</fifths>"));
    assert!(xml.contains("<root-step>C</root-step>\n</root>"));
    // The key has the sharp already.
    assert!(!xml.contains("<accidental"));

    let read = again(&clarinet);
    assert_eq!(
        read.instruments[0].transposition,
        clarinet.pieces[0].instruments[0].transposition
    );
    let pitch = first_layer(&read, 0, 0)[0].notes[0].pitch;
    assert_eq!((pitch.step, pitch.alteration), (Step::E, NATURAL));
    let found = &read.measures[0].chords[0];
    assert_eq!((found.root, &found.suffix), (chord.root, &chord.suffix));
}

#[test]
fn tuplets_grace_notes_and_beams_come_back() {
    let mut score = document(&[Clef::TREBLE], 1);
    let mut entries = vec![note(&mut score, NoteValue::Eighth, Step::D, 5)];
    entries[0].grace = Some(Grace { slashed: true });
    for step in [Step::C, Step::D, Step::E] {
        entries.push(note(&mut score, NoteValue::Eighth, step, 5));
    }
    entries[1].tuplets = vec![Tuplet::new(3, 2, NoteValue::Eighth)];
    // Two notes that a tremolo fills a half note with.
    for step in [Step::F, Step::A] {
        entries.push(note(&mut score, NoteValue::Half, step, 4));
    }
    entries[4].tremolo = Some(Tremolo::WithNext(3));
    entries[4].tuplets = vec![Tuplet {
        number: melodia_model::TupletNumber::Hidden,
        bracket: melodia_model::TupletBracket::Hidden,
        ..Tuplet::new(2, 1, NoteValue::Half)
    }];
    entries.push(note(&mut score, NoteValue::Quarter, Step::G, 4));
    put(&mut score, 0, 0, entries.clone());

    let read = again(&score);
    let found = first_layer(&read, 0, 0);
    assert_eq!(found.len(), entries.len());
    for (found, entry) in found.iter().zip(&entries) {
        assert_eq!(found.duration, entry.duration);
        assert_eq!(found.tuplets, entry.tuplets);
        assert_eq!(found.grace, entry.grace);
        assert_eq!(found.tremolo, entry.tremolo);
    }
    let beams: Vec<Beam> = found[1..4].iter().map(|entry| entry.beam).collect();
    assert_eq!(beams, [Beam::Break, Beam::Join, Beam::Join]);
    assert_eq!(read.measures[0].length, None);
}

#[test]
fn a_beam_can_run_over_a_rest() {
    let mut score = document(&[Clef::TREBLE], 1);
    score.pieces[0].measures[0].time = Some(TimeSignature::new(3, NoteValue::Eighth));
    let mut entries = vec![
        note(&mut score, NoteValue::Eighth, Step::C, 5),
        Entry::rest(score.ids.next(), NoteValue::Eighth),
        note(&mut score, NoteValue::Eighth, Step::E, 5),
    ];
    entries[1].beam = Beam::Join;
    entries[2].beam = Beam::Join;
    put(&mut score, 0, 0, entries);
    let read = again(&score);
    let entries = first_layer(&read, 0, 0).iter();
    let beams: Vec<Beam> = entries.map(|entry| entry.beam).collect();
    assert_eq!(beams, [Beam::Break, Beam::Join, Beam::Join]);
}

#[test]
fn ties_and_accidentals_follow_the_measure() {
    let mut score = document(&[Clef::TREBLE], 2);
    let mut entries = Vec::new();
    for _ in 0..6 {
        let mut entry = note(&mut score, NoteValue::Half, Step::F, 4);
        entry.notes[0].pitch.alteration = Alteration::SHARP;
        entries.push(entry);
    }
    entries[1].notes[0].tie = Some(Tie::default());
    entries[4].notes[0].pitch.alteration = NATURAL;
    entries.truncate(4);
    let second = entries.split_off(2);
    put(&mut score, 0, 0, entries);
    put(&mut score, 1, 0, second);

    let xml = write(&score);
    // Once in the first measure. After the tie, again for the next note.
    assert_eq!(xml.matches("<accidental>sharp</accidental>").count(), 2);
    assert_eq!(xml.matches("<tie type=\"stop\"/>").count(), 1);

    let mut shown = score.clone();
    let staff = shown.pieces[0].staves[0].id;
    let layers = &mut shown.pieces[0].measures[0].staff_mut(staff).layers;
    layers[0].first[1].notes[0].accidental = AccidentalDisplay::Parenthesised;
    let read = again(&shown);
    let note = &first_layer(&read, 0, 0)[1].notes[0];
    assert_eq!(note.accidental, AccidentalDisplay::Parenthesised);
    assert!(note.tie.is_some());
}

#[test]
fn a_second_voice_and_the_other_staff_keep_their_place() {
    let mut score = document(&[Clef::TREBLE, Clef::BASS], 1);
    let mut upper = vec![
        note(&mut score, NoteValue::Half, Step::C, 5),
        note(&mut score, NoteValue::Half, Step::C, 4),
    ];
    let [above, below] = [0, 1].map(|staff| score.pieces[0].staves[staff].id);
    upper[1].notes[0].cross_staff = Some(below);
    put(&mut score, 0, 0, upper);
    let inner = note(&mut score, NoteValue::Quarter, Step::E, 4);
    let layers = &mut score.pieces[0].measures[0].staff_mut(above).layers;
    layers[0].second = vec![Passage {
        at: Fraction::QUARTER,
        entries: vec![inner],
    }];

    let read = again(&score);
    let music = &read.measures[0].music[&read.staves[0].id];
    let crossed = music.layers[0].first[1].notes[0].cross_staff;
    assert_eq!(crossed, Some(read.staves[1].id));
    // What starts late follows a hidden rest.
    let second = &music.layers[1].first;
    assert!(second[0].hidden);
    assert_eq!(second[1].notes[0].pitch.step, Step::E);
}

#[test]
fn marks_and_lines_come_back() {
    let mut score = document(&[Clef::TREBLE], 2);
    let mut entries: Vec<Entry> = [Step::C, Step::D, Step::E, Step::F]
        .map(|step| note(&mut score, NoteValue::Quarter, step, 5))
        .into();
    entries[0].articulations = vec![Articulation {
        id: score.ids.next(),
        kind: ArticulationKind::Accent,
        placement: Placement::Above,
        joins_below: false,
    }];
    let word =
        |text: &str, connection| Syllable::new(LyricLine::Verse(1), Text::plain(text), connection);
    entries[0].lyrics = vec![word("glo", LyricConnection::Hyphen)];
    entries[0].lyrics[0].numbered = true;
    entries[1].lyrics = vec![word("ria", LyricConnection::Extender)];
    let (first, last) = (entries[0].id, entries[3].id);
    put(&mut score, 0, 0, entries);

    let staff = score.pieces[0].staves[0].id;
    let measure = score.pieces[0].measures[0].id;
    let place = |at| Anchor::Position(Position { staff, measure, at });
    let eighth = Fraction::new(1, 8);
    let lines = [
        (
            LineKind::Slur(LineStyle::Solid),
            Anchor::Entry(first),
            Anchor::Entry(last),
        ),
        // It starts between two notes.
        (LineKind::Crescendo, place(eighth), place(Fraction::WHOLE)),
        (
            LineKind::Octave(1),
            place(eighth),
            place(Fraction::new(1, 2)),
        ),
    ];
    for (kind, start, end) in lines.clone() {
        let id = score.ids.next();
        score.pieces[0].lines.push(Line {
            id,
            kind,
            start,
            end,
            placement: Placement::Below,
        });
    }
    let kinds = [
        ExpressionKind::Dynamic {
            dynamic: Dynamic::Mf,
            words: Some(Text {
                runs: vec![TextRun {
                    content: TextContent::Plain("dolce".to_owned()),
                    style: TextStyle {
                        bold: Some(false),
                        italic: Some(true),
                        ..TextStyle::default()
                    },
                }],
            }),
        },
        ExpressionKind::Tempo(Tempo {
            words: None,
            metronome: Some(Metronome {
                unit: melodia_model::Duration::dotted(NoteValue::Quarter, 1),
                millibeats_per_minute: 66_500,
            }),
            show_metronome: true,
        }),
        // A bracketed dynamic, which has no mark of its own.
        ExpressionKind::Technique(Text {
            runs: vec![TextRun {
                content: TextContent::Music("\u{E0F5}\u{E52C}\u{E0F6}".to_owned()),
                style: TextStyle::default(),
            }],
        }),
    ];
    for kind in kinds.clone() {
        let id = score.ids.next();
        score.pieces[0].measures[0].expressions.push(Expression {
            id,
            scope: Scope::Staff(staff),
            at: Fraction::QUARTER,
            kind,
            placement: Placement::Above,
            hidden: false,
        });
    }
    let id = score.ids.next();
    score.pieces[0].measures[1].navigation = vec![Navigation {
        id,
        kind: NavigationKind::DalSegno(Until::Coda),
        text: None,
    }];

    let xml = write(&score);
    // Saving again changes nothing, whatever starts at the same time.
    assert!((0..8).all(|_| write(&score) == xml));
    // One and a half quarter notes at 66.5.
    assert!(xml.contains("<sound tempo=\"99.75\"/>"));
    let read = again(&score);
    let found: Vec<_> = read.measures[0]
        .expressions
        .iter()
        .map(|expression| (expression.at, expression.kind.clone()))
        .collect();
    for kind in &kinds[..2] {
        assert!(
            found.contains(&(Fraction::QUARTER, kind.clone())),
            "{found:?}"
        );
    }
    let ExpressionKind::Technique(text) = &found[2].1 else {
        panic!("{:?}", found[2]);
    };
    let symbols = text.runs.iter().map(|run| &run.content);
    let expected = ["\u{E0F5}", "\u{E52C}", "\u{E0F6}"].map(|s| TextContent::Music(s.to_owned()));
    assert!(symbols.eq(&expected));

    let entries = first_layer(&read, 0, 0);
    assert_eq!(entries[0].articulations[0].kind, ArticulationKind::Accent);
    assert_eq!(entries[0].lyrics[0].connection, LyricConnection::Hyphen);
    assert!(entries[0].lyrics[0].numbered);
    assert_eq!(entries[0].lyrics[0].text.to_plain(), "glo");
    assert_eq!(entries[1].lyrics[0].connection, LyricConnection::Extender);
    assert_eq!(read.lines.len(), lines.len());
    for (kind, ..) in &lines {
        assert!(read.lines.iter().any(|line| line.kind == *kind));
    }
    let hairpin = read
        .lines
        .iter()
        .find(|line| line.kind == LineKind::Crescendo);
    let hairpin = hairpin.unwrap();
    assert!(matches!(hairpin.start, Anchor::Position(start) if start.at == eighth));
    assert_eq!(
        read.measures[1].navigation[0].kind,
        NavigationKind::DalSegno(Until::Coda)
    );
}

#[test]
fn a_compressed_file_can_be_read() {
    let xml = write(&document(&[Clef::BASS], 1));
    let packed = compress_musicxml(&xml).unwrap();
    // The kind of file is readable without unpacking.
    let kind = b"mimetypeapplication/vnd.recordare.musicxml";
    assert!(packed.windows(kind.len()).any(|bytes| bytes == kind));
    let import = read_musicxml(&packed, MusicXmlOptions::default()).unwrap();
    assert_eq!(import.document.pieces[0].staves[0].clef, Clef::BASS);
}

#[test]
fn slashes_are_reported() {
    use melodia_model::{Notation, StaffAttributeChanges, StaffStyle, StyleRegion};
    let mut score = document(&[Clef::TREBLE], 1);
    let style = score.ids.next();
    score.styles.staff_styles.push(StaffStyle {
        id: style,
        name: "Slashes".to_owned(),
        changes: StaffAttributeChanges {
            notation: Some(Notation::Slashes),
            ..StaffAttributeChanges::default()
        },
    });
    let measure = score.pieces[0].measures[0].id;
    score.pieces[0].staves[0].styles.push(StyleRegion {
        style,
        start: (measure, Fraction::ZERO),
        end: (measure, Fraction::WHOLE),
    });
    let export = write_musicxml(&score, &score.pieces[0], "Test");
    assert_eq!(export.left_out, BTreeMap::from([(LeftOut::StaffStyle, 1)]));
}

#[test]
fn drums_and_cue_notes_come_back() {
    let mut score = document(&[Clef::PERCUSSION], 1);
    score.pieces[0].instruments[0].sound = Sound::Percussion;
    let mut entries: Vec<Entry> = [Step::F, Step::C, Step::A, Step::G]
        .map(|step| note(&mut score, NoteValue::Quarter, step, 4))
        .into();
    entries[0].notes[0].drum = Some(36);
    entries[1].notes[0].drum = Some(127);
    entries[1].silent = true;
    entries[2].silent = true;
    entries[2].size = 70;
    entries[2].notes[0].tie = Some(Tie::default());
    put(&mut score, 0, 0, entries.clone());

    let read = again(&score);
    assert_eq!(read.instruments[0].sound, Sound::Percussion);
    let found = first_layer(&read, 0, 0);
    for (found, entry) in found.iter().zip(&entries) {
        assert_eq!((found.silent, found.size), (entry.silent, entry.size));
        assert_eq!(found.notes[0].drum, entry.notes[0].drum);
        assert_eq!(found.notes[0].pitch, entry.notes[0].pitch);
        assert_eq!(found.notes[0].tie, entry.notes[0].tie);
    }
}

#[test]
fn a_hidden_tempo_keeps_its_moment() {
    let mut score = document(&[Clef::TREBLE], 1);
    let entry = note(&mut score, NoteValue::Whole, Step::C, 5);
    put(&mut score, 0, 0, vec![entry]);
    let tempo = Expression {
        id: score.ids.next(),
        scope: Scope::Piece,
        at: Fraction::new(3, 8),
        kind: ExpressionKind::Tempo(Tempo {
            metronome: Some(Metronome {
                unit: NoteValue::Quarter.into(),
                millibeats_per_minute: 72_000,
            }),
            ..Tempo::default()
        }),
        placement: Placement::Auto,
        hidden: true,
    };
    let measure = &mut score.pieces[0].measures[0];
    measure.expressions.push(tempo.clone());
    let found = &again(&score).measures[0].expressions[0];
    assert_eq!((found.at, &found.kind), (tempo.at, &tempo.kind));
    assert!(found.hidden);

    // A mark for only the parts is no mark of the score either.
    score.pieces[0].measures[0].expressions[0].hidden = false;
    score.layouts[0].hidden_marks.insert(tempo.id);
    assert!(again(&score).measures[0].expressions[0].hidden);
}

#[test]
fn a_roll_over_two_staves_comes_back() {
    for joins_below in [false, true] {
        let mut score = document(&[Clef::TREBLE, Clef::BASS], 1);
        for staff in [0, 1] {
            let mut entry = note(&mut score, NoteValue::Whole, Step::C, 4);
            entry.articulations = vec![Articulation {
                id: score.ids.next(),
                kind: ArticulationKind::Arpeggio(ArpeggioDirection::Up),
                placement: Placement::Auto,
                joins_below: joins_below && staff == 0,
            }];
            put(&mut score, 0, staff, vec![entry]);
        }
        let read = again(&score);
        let joined = read.joined_rolls(0);
        assert_eq!(joined.len(), usize::from(joins_below));
        assert!(joined.iter().all(|chords| chords.len() == 2));
    }
}

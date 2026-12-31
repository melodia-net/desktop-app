use std::collections::BTreeMap;

use melodia_model::*;

use super::*;

/// A document with a value in every place where something can be saved.
///
/// Types are written out in full, so that this stops compiling when the model
/// gets another field. That is the moment to raise [`FORMAT`], keep the old
/// file and add a new one.
fn sample() -> Document {
    let mut document = Document::with_instrument("Piano", &[Clef::TREBLE, Clef::BASS], 2);
    document.add_usual_texts();
    let ids = &mut document.ids;
    let piece = &mut document.pieces[0];
    let (upper, lower) = (piece.staves[0].id, piece.staves[1].id);
    let [first, second] = [piece.measures[0].id, piece.measures[1].id];
    let text = |content: TextContent| Text {
        runs: vec![TextRun {
            content,
            style: TextStyle {
                family: Some("Inter".to_owned()),
                size: Some(Length::from_evpu(48)),
                bold: Some(false),
                italic: Some(true),
                underline: true,
                raise: Length::from_evpu(-3),
                tracking: 25,
            },
        }],
    };
    piece.info = PieceInfo {
        title: "Été \"1\"".to_owned(),
        subtitle: "for two".to_owned(),
        composer: "A".to_owned(),
        arranger: "B".to_owned(),
        lyricist: "C".to_owned(),
        copyright: "D".to_owned(),
        description: "E\nF".to_owned(),
    };
    piece.instruments[0] = Instrument {
        id: piece.instruments[0].id,
        name: "Piano".into(),
        short_name: "Pno.".into(),
        transposition: Interval {
            steps: 1,
            semitones: 2,
        },
        sound: Sound::Program(0),
        mix: Mix {
            volume: 70,
            pan: -20,
            reverb: 30,
            muted: true,
            solo: true,
        },
        staves: vec![upper, lower],
    };
    let style = ids.next();
    document.styles.staff_styles.push(StaffStyle {
        id: style,
        name: "Slashes".to_owned(),
        changes: StaffAttributeChanges {
            lines: Some(1),
            size: Some(80),
            notation: Some(Notation::Slashes),
            clefs: Some(false),
            key_signatures: Some(false),
            time_signatures: Some(false),
            barlines: Some(false),
            stems: Some(false),
            rests: Some(false),
            measure_numbers: Some(true),
            transposition: Some(Interval::UNISON),
        },
    });
    document.styles.shared = Some(SharedStyle {
        key: "house".to_owned(),
        name: "House style".to_owned(),
        revision: 3,
    });
    piece.groups[0].measures = Some((first, second));
    piece.staves[0].attributes = StaffAttributes {
        lines: 5,
        size: 90,
        notation: Notation::Standard,
        clefs: true,
        key_signatures: false,
        time_signatures: true,
        barlines: true,
        stems: true,
        rests: false,
        measure_numbers: true,
        transposition: Some(Interval::UNISON),
    };
    piece.staves[0].styles.push(StyleRegion {
        style,
        start: (first, Fraction::QUARTER),
        end: (second, Fraction::ZERO),
    });
    piece.numbering.push(NumberRegion {
        start: second,
        first_number: 10,
        prefix: "A".to_owned(),
        show: ShowNumbers::Every(5),
        staves: NumberedStaves::Bottom,
        place: Some(Offset {
            x: Length::from_evpu(6),
            y: Length::from_evpu(-44),
        }),
    });
    piece.waiting_lyrics.push(WaitingLyrics {
        staff: upper,
        layer: 1,
        second: true,
        line: LyricLine::Chorus(2),
        text: "wait-ing".to_owned(),
    });
    piece.silent_chords = true;

    let triplet = Tuplet {
        count: 3,
        unit: NoteValue::Eighth.into(),
        normal_count: 2,
        normal_unit: NoteValue::Eighth.into(),
        number: TupletNumber::Ratio,
        bracket: TupletBracket::Shown,
        placement: Placement::Above,
    };
    let entry = Entry {
        id: ids.next(),
        duration: Duration::dotted(NoteValue::Eighth, 1),
        notes: vec![Note {
            id: ids.next(),
            pitch: Pitch::new(Step::F, Alteration::SHARP, 4),
            drum: Some(36),
            tie: Some(Tie {
                placement: Placement::Below,
                let_ring: true,
            }),
            tie_from_nowhere: true,
            accidental: AccidentalDisplay::Parenthesised,
            head: NoteHead::Diamond,
            cross_staff: Some(lower),
        }],
        tuplets: vec![triplet],
        grace: Some(Grace { slashed: true }),
        stem: StemDirection::Up,
        beam: Beam::Partial(1),
        rest_position: Some(-2),
        tremolo: Some(Tremolo::Repeated(3)),
        articulations: vec![
            Articulation {
                id: ids.next(),
                kind: ArticulationKind::Fermata(FermataLength::Long),
                placement: Placement::Above,
                joins_below: true,
            },
            Articulation {
                id: ids.next(),
                kind: ArticulationKind::Symbol('\u{E610}'),
                placement: Placement::Auto,
                joins_below: false,
            },
        ],
        lyrics: vec![Syllable {
            line: LyricLine::Verse(1),
            text: "la".into(),
            connection: LyricConnection::Hyphen,
            numbered: true,
            place: Some(LyricPlace {
                note: LyricSide::Left,
                text: LyricSide::Right,
            }),
        }],
        size: 70,
        hidden: true,
        silent: true,
    };
    let rest = Entry::rest(ids.next(), NoteValue::N4096th);
    let (from, to) = (entry.id, rest.id);
    let head = entry.notes[0].id;
    let common = TimeSignature {
        parts: vec![TimePart {
            counts: vec![3, 2],
            unit: NoteValue::Eighth,
        }],
        symbol: TimeSymbol::As(Box::new(TimeSignature::new(5, NoteValue::Eighth))),
    };
    let key = KeyChange {
        key: KeySignature {
            fifths: -3,
            mode: Mode::Minor,
        },
        hidden: true,
    };
    let mut layers: [Layer; LAYERS] = Default::default();
    layers[1] = Layer {
        first: vec![entry],
        second: vec![Passage {
            at: Fraction::new(3, 8),
            entries: vec![rest],
        }],
    };
    let music = StaffMeasure {
        layers,
        clefs: vec![ClefChange {
            at: Fraction::QUARTER,
            clef: Clef {
                sign: ClefSign::C,
                line: 4,
                octave: -1,
            },
            hidden: true,
        }],
        key: Some(key),
        time: Some(common.clone()),
    };
    let expression = |id, kind| Expression {
        id,
        scope: Scope::Staff(upper),
        at: Fraction::new(1, 12),
        kind,
        placement: Placement::Below,
        hidden: true,
    };
    piece.measures[0] = Measure {
        id: first,
        time: Some(common),
        key: Some(key),
        length: Some(Fraction::new(5, 8)),
        unnumbered: true,
        barline: Barline::Dashed,
        repeat_start: true,
        repeat_end: Some(3),
        ending: Some(Ending {
            id: ids.next(),
            passes: vec![1, 2],
            text: Some("1–2".into()),
            measures: 1,
            closed: true,
        }),
        navigation: vec![Navigation {
            id: ids.next(),
            kind: NavigationKind::DalSegno(Until::Coda),
            text: Some("D.S.".into()),
        }],
        expressions: vec![
            expression(
                ids.next(),
                ExpressionKind::Dynamic {
                    dynamic: Dynamic::Mf,
                    words: Some(text(TextContent::Plain("dolce".to_owned()))),
                },
            ),
            expression(
                ids.next(),
                ExpressionKind::Tempo(Tempo {
                    words: Some("Allegro".into()),
                    metronome: Some(Metronome {
                        unit: Duration::dotted(NoteValue::Quarter, 1),
                        millibeats_per_minute: 66_500,
                    }),
                    show_metronome: true,
                }),
            ),
            expression(ids.next(), ExpressionKind::RehearsalMark(None)),
        ],
        chords: vec![ChordSymbol {
            id: ids.next(),
            staff: upper,
            at: Fraction::ZERO,
            root: Some(ChordNote {
                step: Step::B,
                alteration: Alteration::FLAT,
            }),
            suffix: "maj7".to_owned(),
            bass: Some(ChordNote {
                step: Step::D,
                alteration: Alteration::NATURAL,
            }),
        }],
        texts: vec![MeasureText {
            id: ids.next(),
            scope: Scope::Piece,
            at: Fraction::ZERO,
            text: text(TextContent::Music("\u{E520}".to_owned())),
            placement: Placement::Above,
            strokes: vec![Stroke {
                from: Offset::default(),
                to: Offset {
                    x: Length::from_evpu(48),
                    y: Length::from_evpu(-12),
                },
                thickness: Length::from_evpu(8),
            }],
        }],
        music: BTreeMap::from([(upper, music)]),
    };
    let slur = ids.next();
    let position = Position {
        staff: upper,
        measure: second,
        at: Fraction::QUARTER,
    };
    piece.lines = vec![
        Line {
            id: slur,
            kind: LineKind::Slur(LineStyle::Dashed),
            start: Anchor::Entry(from),
            end: Anchor::Entry(to),
            placement: Placement::Above,
        },
        Line {
            id: ids.next(),
            kind: LineKind::Text {
                text: Some("rit.".into()),
                style: LineStyle::Dotted,
                hook: true,
            },
            start: Anchor::Entry(from),
            end: Anchor::Position(position),
            placement: Placement::Auto,
        },
    ];

    let piece = piece.id;
    let by = |x, y| Offset {
        x: Length::from_units(x),
        y: Length::from_units(y),
    };
    let score = &mut document.layouts[0];
    score.page.left_pages = Some(Margins::all(Length::from_mm(12)));
    score.page.first_page_top = Some(Length::from_mm(30));
    score.first_page_number = -1;
    score.concert_pitch = true;
    score.join_rests = Some(3);
    score.blank_pages_after = 1;
    score.texts[0].only_on = Some(PageHand::Left);
    score.texts[0].lines = Some(LineSide::Right);
    score.texts[0].line_spacing = Some(120);
    let system = SystemSettings {
        start: SystemStart::Page,
        blank_pages: 2,
        locked: true,
        indent_left: Some(Length::from_mm(5)),
        indent_right: Some(Length::ZERO),
        distance: Some(Length::from_mm(20)),
        size: Some(95),
        staves: BTreeMap::from([(
            lower,
            SystemStaff {
                distance: Some(Length::from_mm(9)),
                size: Some(80),
                visible: Some(false),
                lower_lyrics: Length::from_mm(1),
            },
        )]),
    };
    score.pieces.insert(
        piece,
        PieceLayout {
            // Different from showing them all.
            staves: Some(Vec::new()),
            systems: BTreeMap::from([(second, system)]),
            measure_widths: BTreeMap::from([(first, Length::from_mm(40))]),
            excluded: true,
        },
    );
    let line = Element::Line(slur, Segment(1));
    let moves = &mut score.adjustments;
    moves.set(line, Handle::ControlStart, by(-3, 64));
    moves.set(Element::Note(head), Handle::Whole, by(0, 0));
    moves.set(Element::Tuplet(from, 0), Handle::End, by(1, 2));
    let mark = document.ids.next();
    score.hidden_marks.insert(mark);
    let part = document.ids.next();
    document.layouts.push(Layout::new(part, "Part"));
    document
}

fn json(document: &Document) -> String {
    let file = Writing {
        format: FORMAT,
        software: "Test",
        document,
    };
    serde_json::to_string_pretty(&file).unwrap() + "\n"
}

/// When this fails, the model has changed what is saved. Raise [`FORMAT`], make
/// the files of older numbers open, and add a file for the new number. Until
/// 1 is in a release, the file of number 1 may be replaced instead: run the
/// test with `MELODIA_NEW_SAMPLE=1`.
#[test]
fn the_format_stays_as_it_is() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/format-1.json");
    let now = json(&sample());
    if std::env::var_os("MELODIA_NEW_SAMPLE").is_some() {
        std::fs::write(path, &now).unwrap();
    }
    let saved = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    assert!(saved == now, "the model saves something else than {path}");
    assert_eq!(read_score(saved.as_bytes()).unwrap(), sample());
}

#[test]
fn everything_comes_back() {
    for document in [sample(), Document::default(), Document::empty()] {
        let bytes = write_melodia(&document, "Test").unwrap();
        assert_eq!(read_melodia(&bytes).unwrap(), document);
        assert_eq!(write_melodia(&document, "Test").unwrap(), bytes);
        // The kind of file can be seen without unpacking.
        assert!(
            bytes
                .windows(KIND.len())
                .any(|part| part == KIND.as_bytes())
        );
    }
}

#[test]
fn new_things_after_opening_have_new_identities() {
    let bytes = write_melodia(&sample(), "Test").unwrap();
    let mut document = read_melodia(&bytes).unwrap();
    let last = document.ids.last();
    let next: MarkId = document.ids.next();
    assert_eq!(next.number(), last + 1);
}

#[test]
fn damaged_files_are_refused() {
    let bytes = write_melodia(&sample(), "Test").unwrap();
    for length in [0, 10, bytes.len() / 2, bytes.len() - 1] {
        let cut = read_melodia(&bytes[..length]);
        assert!(matches!(cut, Err(MelodiaError::Archive(_))));
    }
    // One changed byte in the middle of the packed score.
    let mut changed = bytes.clone();
    changed[bytes.len() / 2] ^= 0x10;
    assert!(read_melodia(&changed).is_err());

    let whole = json(&sample());
    for (from, to) in [
        ("\"1/12\"", "\"1/0\""),
        ("\"1/12\"", "\"9223372036854775807/2\""),
        ("\"1/12\"", "\"quarter\""),
        ("\"composer\"", "\"unknown\""),
    ] {
        let wrong = whole.replacen(from, to, 1);
        assert_ne!(wrong, whole);
        let result = read_score(wrong.as_bytes());
        assert!(matches!(result, Err(MelodiaError::Score(_))), "{to}");
    }
}

#[test]
fn a_newer_file_says_so() {
    let newer = r#"{"format": 1000, "software": "Later", "score": []}"#;
    let result = read_score(newer.as_bytes());
    assert!(matches!(result, Err(MelodiaError::Newer)));
}

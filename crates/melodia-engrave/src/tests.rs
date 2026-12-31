//! Checks on whole pages.

use melodia_model::{
    Alteration, Anchor, ArpeggioDirection, Articulation, ArticulationKind, Beam, ChordNote,
    ChordSymbol, Clef, ClefChange, Document, Dynamic, Element, Entry, EntryId, Expression,
    ExpressionKind, FermataLength, Fraction, GroupSymbol, Handle, Interval, Length, Line, LineKind,
    LineStyle, LyricConnection, LyricLine, LyricPlace, LyricSide, MeasureId, MeasureSpacing,
    MeasureText, Notation, Note, NoteId, NoteValue, NumberRegion, NumberedStaves, Offset, PageHand,
    PieceLayout, Pitch, Placement, Position, Scope, Segment, ShowNumbers, SpacingBy,
    StaffAttributeChanges, StaffGroup, StaffStyle, Step, Stroke, StyleRegion, Syllable,
    SystemSettings, SystemStaff, SystemStart, Tempo, Text, Tie, TimeSignature,
};

use std::collections::BTreeSet;

use melodia_text::smufl;

use crate::{
    Changed, Cropped, Excerpt, Instruction, Layouter, Page, PathStep, Point, Shape, StripLayouter,
    excerpt, layout, lines_of, strips,
};

const fn pitch(step: Step, octave: i8) -> Pitch {
    Pitch::new(step, Alteration::NATURAL, octave)
}

/// A piano piece in which both hands play the same rhythm in every measure.
fn piano(measures: usize, values: &[NoteValue]) -> Document {
    let mut document = Document::with_instrument("Piano", &[Clef::TREBLE, Clef::BASS], measures);
    let Document { ids, pieces, .. } = &mut document;
    let piece = &mut pieces[0];
    let staves: Vec<_> = piece.staves.iter().map(|staff| staff.id).collect();
    for measure in &mut piece.measures {
        for (&staff, octave) in staves.iter().zip([5, 3]) {
            let entries = values.iter().zip(Step::ALL.iter().cycle());
            measure.staff_mut(staff).layers[0].first = entries
                .map(|(&value, &step)| {
                    let note = Note::new(ids.next(), pitch(step, octave));
                    Entry::chord(ids.next(), value, vec![note])
                })
                .collect();
        }
    }
    document
}

fn first_entries(document: &Document, staff: usize) -> Vec<(EntryId, NoteId)> {
    let piece = &document.pieces[0];
    let staff = piece.staves[staff].id;
    let entries = piece.entries().filter(|&(_, other, _)| other == staff);
    entries
        .map(|(_, _, entry)| (entry.id, entry.notes[0].id))
        .collect()
}

fn of(pages: &[Page], element: Element) -> Vec<&Instruction> {
    pages
        .iter()
        .flat_map(|page| &page.instructions)
        .filter(|item| item.element == Some(element))
        .collect()
}

#[test]
fn every_note_is_on_a_page_and_every_measure_has_its_place() {
    let document = piano(60, &[NoteValue::Eighth; 8]);
    let pages = layout(&document);
    assert!(pages.len() > 1);
    for (_, note) in first_entries(&document, 0) {
        assert_eq!(of(&pages, Element::Note(note)).len(), 1);
    }

    let areas: Vec<_> = pages.iter().flat_map(|page| &page.measures).collect();
    let measures: Vec<_> = areas.iter().map(|area| area.measure).collect();
    let expected: Vec<_> = document.pieces[0]
        .measures
        .iter()
        .map(|measure| measure.id)
        .collect();
    assert_eq!(measures, expected);
    let margin = document.layouts[0].page.margins.left;
    for area in areas {
        let times: Vec<_> = area.moments.iter().map(|&(time, _)| time).collect();
        assert_eq!(
            times,
            (0..8).map(|n| Fraction::new(n, 8)).collect::<Vec<_>>()
        );
        assert!(area.moments.is_sorted_by(|a, b| a.1 < b.1));
        assert!(area.moments[0].1 > area.top_left.x);
        assert!(area.moments[7].1 < area.bottom_right.x);
        assert!(area.top_left.x >= margin && area.top_left.y >= margin);
        assert!(area.bottom_right.x <= pages[0].width - margin);
        assert!(area.bottom_right.y <= pages[0].height - margin);
        assert!(area.top_left.x < area.bottom_right.x);
    }
}

#[test]
fn lines_end_exactly_at_the_margin() {
    let document = piano(40, &[NoteValue::Quarter; 4]);
    let pages = layout(&document);
    let format = document.layouts[0].page;
    let staff_lines = pages[0]
        .instructions
        .iter()
        .filter_map(|item| match item.shape {
            Shape::Line { from, to, .. } if from.y == to.y && item.element.is_none() => {
                Some((from, to))
            }
            _ => None,
        });
    let mut count = 0;
    for (from, to) in staff_lines {
        assert_eq!(from.x, format.margins.left);
        // Scaling may round by less than anything can print.
        let edge = format.width - format.margins.right;
        assert!((to.x - edge).abs() < Length::from_units(4), "{to:?}");
        count += 1;
    }
    assert!(count >= 20 && count % 10 == 0);
}

#[test]
fn measures_share_a_line_by_their_set_widths() {
    let mut document = piano(4, &[NoteValue::Quarter; 4]);
    let piece = document.pieces[0].id;
    let ids: Vec<_> = (document.pieces[0].measures.iter())
        .map(|measure| measure.id)
        .collect();
    document.pieces[0].measures[2].time = Some(TimeSignature::new(4, NoteValue::Quarter));
    let mut own = PieceLayout::default();
    let evpu = Length::from_evpu;
    // The last asks for less than its notes need.
    let widths = [600, 900, 600, 50].map(evpu);
    own.measure_widths = ids.iter().copied().zip(widths).collect();
    own.systems.insert(
        ids[0],
        SystemSettings {
            locked: true,
            ..SystemSettings::default()
        },
    );
    document.layouts[0].pieces.insert(piece, own);
    document.styles.spacing.fill_last_line = 0;
    let pages = layout(&document);
    let areas = &pages[0].measures;
    let width = |index: usize| areas[index].bottom_right.x - areas[index].top_left.x;
    // The clef and the time at the start of the first and the third are extra.
    assert!(width(0) > width(1) * 2 / 3);
    assert!(width(2) > width(1) * 2 / 3);
    assert!(width(0) > width(2));
    assert!(width(3) > width(1) / 9);
    let edge = document.layouts[0].page.width - document.layouts[0].page.margins.right;
    // The final barline stands between the end of the measure and the edge.
    assert!((areas[3].bottom_right.x - edge).abs() < evpu(40));
    for area in areas {
        assert!(area.moments.is_sorted_by(|a, b| a.1 < b.1));
        assert!(area.moments[3].1 < area.bottom_right.x);
    }
}

#[test]
fn notes_are_spaced_by_their_length_by_beats_or_by_time() {
    use NoteValue::{Eighth, N16th, Quarter};
    let mut document = piano(1, &[Quarter, Eighth, Eighth, Quarter, N16th, N16th, Eighth]);
    let notes = first_entries(&document, 0);
    let (piece, measure) = (document.pieces[0].id, document.pieces[0].measures[0].id);
    let mut places = |by| {
        let spacing = MeasureSpacing { by, percent: 100 };
        let mut own = PieceLayout::default();
        own.spacing.insert(measure, spacing);
        document.layouts[0].pieces.insert(piece, own);
        let pages = layout(&document);
        let x = |note: &(EntryId, NoteId)| match &of(&pages, Element::Note(note.1))[0].shape {
            Shape::Glyphs(run) => run.glyphs[0].at.x,
            _ => panic!("a note is a symbol"),
        };
        notes.iter().map(x).collect::<Vec<_>>()
    };
    let near = |a: Length, b: Length| (a - b).abs() < Length::from_evpu(2);
    // A quarter, and the first of two eighths.
    let two = |at: &[Length]| (at[1] - at[0], at[2] - at[1]);
    let (quarter, eighth) = two(&places(SpacingBy::Notes));
    assert!(eighth < quarter && quarter < eighth * 2);
    let at = places(SpacingBy::Time);
    let (quarter, eighth) = two(&at);
    assert!(near(quarter, eighth * 2), "{at:?}");
    assert!(near(at[3] - at[0], quarter * 2), "{at:?}");
    let at = places(SpacingBy::Beats);
    // The last beat has two sixteenths and an eighth.
    assert!(near(at[5] - at[4], (at[6] - at[4]) / 2), "{at:?}");
    assert!(at[4] - at[3] < at[3] - at[1], "{at:?}");
}

#[test]
fn a_line_with_too_many_measures_stays_on_the_page() {
    let mut document = piano(20, &[NoteValue::Eighth; 8]);
    let ids: Vec<_> = (document.pieces[0].measures.iter())
        .map(|measure| measure.id)
        .collect();
    let widths = ids.iter().map(|&id| (id, Length::from_evpu(200)));
    let mut own = PieceLayout {
        measure_widths: widths.collect(),
        ..PieceLayout::default()
    };
    let settings = SystemSettings {
        locked: true,
        ..SystemSettings::default()
    };
    own.systems.insert(ids[0], settings);
    let piece = document.pieces[0].id;
    document.layouts[0].pieces.insert(piece, own);
    let pages = layout(&document);
    let last = pages[0].measures.last().unwrap();
    assert_eq!((pages.len(), last.measure), (1, ids[19]));
    let page = document.layouts[0].page;
    assert!(last.bottom_right.x <= page.width - page.margins.right);
}

#[test]
fn pages_can_be_left_empty() {
    let mut document = piano(6, &[NoteValue::Quarter; 4]);
    document.add_usual_texts();
    let (first, last) = (0, 5);
    let settings = |blank_pages| SystemSettings {
        start: SystemStart::Page,
        blank_pages,
        ..SystemSettings::default()
    };
    let ids = [first, last].map(|index| document.pieces[0].measures[index].id);
    let mut own = PieceLayout::default();
    own.systems.insert(ids[0], settings(1));
    own.systems.insert(ids[1], settings(2));
    document.layouts[0]
        .pieces
        .insert(document.pieces[0].id, own);
    document.layouts[0].blank_pages_after = 1;
    let pages = layout(&document);
    let counts: Vec<_> = pages.iter().map(|page| page.measures.len()).collect();
    assert_eq!(counts, [0, 5, 0, 0, 1, 0]);
    // Page numbers go on.
    assert!(!pages[3].instructions.is_empty());
    let margin = document.layouts[0].page.margins.top;
    let below = pages[1].measures[0].top_left.y - margin;
    assert!(below < Length::from_mm(20), "no title is on this page");
}

#[test]
fn a_tie_over_a_line_break_has_two_parts() {
    let mut document = piano(2, &[NoteValue::Whole]);
    let second = document.pieces[0].measures[1].id;
    for measure in &mut document.pieces[0].measures {
        for music in measure.music.values_mut() {
            let note = &mut music.layers[0].first[0].notes[0];
            note.pitch = pitch(Step::G, 4);
            note.tie = Some(Tie::default());
        }
    }
    let note = first_entries(&document, 0)[0].1;
    let parts = |document: &Document| {
        let pages = layout(document);
        [0, 1].map(|part| of(&pages, Element::Tie(note, Segment(part))).len())
    };
    assert_eq!(parts(&document), [1, 0]);

    let settings = SystemSettings {
        start: SystemStart::System,
        ..SystemSettings::default()
    };
    let mut own = PieceLayout::default();
    own.systems.insert(second, settings);
    document.layouts[0]
        .pieces
        .insert(document.pieces[0].id, own);
    assert_eq!(parts(&document), [1, 1]);
}

#[test]
fn slurs_and_dynamics_are_drawn_and_hidden_ones_are_not() {
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    let entries = first_entries(&document, 0);
    let (slur, loud, hidden) = (
        document.ids.next(),
        document.ids.next(),
        document.ids.next(),
    );
    let staff = document.pieces[0].staves[0].id;
    document.pieces[0].lines.push(Line {
        id: slur,
        kind: LineKind::Slur(LineStyle::Solid),
        start: Anchor::Entry(entries[0].0),
        end: Anchor::Entry(entries[3].0),
        placement: Placement::Auto,
    });
    for (id, is_hidden) in [(loud, false), (hidden, true)] {
        document.pieces[0].measures[0].expressions.push(Expression {
            id,
            scope: Scope::Staff(staff),
            at: Fraction::ZERO,
            kind: ExpressionKind::Dynamic {
                dynamic: melodia_model::Dynamic::Mf,
                words: None,
            },
            placement: Placement::Auto,
            hidden: is_hidden,
        });
    }
    let pages = layout(&document);
    assert_eq!(of(&pages, Element::Line(slur, Segment(0))).len(), 1);
    assert_eq!(of(&pages, Element::Mark(loud)).len(), 1);
    assert_eq!(of(&pages, Element::Mark(hidden)).len(), 0);
}

#[test]
fn a_system_can_hide_a_staff_and_set_its_distances() {
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    let (measure, staves) = {
        let piece = &document.pieces[0];
        (
            piece.measures[0].id,
            [piece.staves[0].id, piece.staves[1].id],
        )
    };
    let height = |document: &Document| {
        let area = &layout(document)[0].measures[0];
        (area.top_left.y, area.bottom_right.y - area.top_left.y)
    };
    let set = |document: &mut Document, staff, own: SystemStaff| {
        let mut settings = SystemSettings {
            distance: Some(Length::from_mm(40)),
            ..SystemSettings::default()
        };
        settings.staves.insert(staff, own);
        let mut chosen = PieceLayout::default();
        chosen.systems.insert(measure, settings);
        document.layouts[0]
            .pieces
            .insert(document.pieces[0].id, chosen);
    };
    let staff_height = Length::from_evpu(96).scale(83, 100);
    let near = |a: Length, b: Length| (a - b).abs() < Length::from_units(4);

    let distance = Some(Length::from_mm(50));
    let own = SystemStaff {
        distance,
        ..SystemStaff::default()
    };
    set(&mut document, staves[1], own);
    let (top, tall) = height(&document);
    assert_eq!(top, Length::from_mm(15) + Length::from_mm(40));
    assert!(near(tall, Length::from_mm(50) + staff_height));

    let own = SystemStaff {
        visible: Some(false),
        ..SystemStaff::default()
    };
    set(&mut document, staves[1], own);
    assert!(near(height(&document).1, staff_height));
    let notes = first_entries(&document, 1);
    assert!(of(&layout(&document), Element::Note(notes[0].1)).is_empty());
}

#[test]
fn the_first_system_is_below_the_title() {
    let mut document = piano(1, &[NoteValue::Whole]);
    let before = layout(&document)[0].measures[0].top_left.y;
    document.add_usual_texts();
    document.pieces[0].info.title = "Étude".to_owned();
    let pages = layout(&document);
    assert!(pages[0].measures[0].top_left.y > before);
    let texts = pages[0]
        .instructions
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Glyphs(run) => Some(run.text.as_str()),
            _ => None,
        });
    assert_eq!(texts.filter(|&text| text == "Étude").count(), 1);
}

/// The texts of glyph runs that belong to a kind of element, from the left.
fn texts(pages: &[Page], belongs: impl Fn(Element) -> bool) -> Vec<(Length, String)> {
    let items = pages.iter().flat_map(|page| &page.instructions);
    let mut found: Vec<(Length, String)> = items
        .filter(|item| item.element.is_some_and(&belongs))
        .filter_map(|item| match &item.shape {
            Shape::Glyphs(run) => Some((run.glyphs[0].at.x, run.text.clone())),
            _ => None,
        })
        .collect();
    found.sort();
    found
}

#[test]
fn syllables_are_joined_by_hyphens_and_lines() {
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    let staff = document.pieces[0].staves[0].id;
    let layer = &mut document.pieces[0].measures[0].staff_mut(staff).layers[0];
    let words = [
        (0, "Glo", LyricConnection::Hyphen),
        (1, "ria", LyricConnection::Extender),
    ];
    for (index, text, connection) in words {
        layer.first[index].lyrics.push(Syllable::new(
            LyricLine::Verse(1),
            Text::plain(text),
            connection,
        ));
    }
    let last = layer.first[1].id;
    let pages = layout(&document);
    let sung = texts(&pages, |element| matches!(element, Element::Lyric(..)));
    let sung: Vec<&str> = sung.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(sung, ["Glo", "-", "ria"]);

    let lines = of(&pages, Element::Lyric(last, LyricLine::Verse(1)));
    let held = lines.iter().find_map(|item| match item.shape {
        Shape::Line { from, to, .. } => Some((from.x, to.x)),
        _ => None,
    });
    // The line reaches the last note.
    let moments = &pages[0].measures[0].moments;
    let (from, to) = held.unwrap();
    assert!(from < moments[2].1 && to > moments[3].1);
}

#[test]
fn verse_numbers_hang_before_the_first_word() {
    let mut document = piano(2, &[NoteValue::Quarter; 4]);
    let staff = document.pieces[0].staves[0].id;
    let line = LyricLine::Verse(2);
    let mut sing = |measure: usize, index: usize, text: &str| {
        let layer = &mut document.pieces[0].measures[measure].staff_mut(staff).layers[0];
        let syllable = Syllable::new(line, Text::plain(text), LyricConnection::End);
        layer.first[index].lyrics = vec![syllable];
    };
    sing(0, 1, "one");
    sing(1, 0, "two");
    let sung = |document: &Document| {
        texts(&layout(document), |element| {
            matches!(element, Element::Lyric(..))
        })
    };
    let before = sung(&document);
    document.styles.lyrics.number_verses = true;
    let after = sung(&document);
    let words: Vec<&str> = after.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(words, ["2.", "one", "two"]);
    // The word itself stays under its note.
    assert_eq!(before[0].0, after[1].0);

    // Without its first word, the verse starts with the next one.
    let mut layouter = Layouter::new(&document, &document.layouts[0]);
    let first = document.pieces[0].measures[0].id;
    let layer = &mut document.pieces[0].measures[0].staff_mut(staff).layers[0];
    layer.first[1].lyrics.clear();
    let changed = BTreeSet::from([first]);
    layouter.update(&document, &document.layouts[0], Changed::Measures(&changed));
    assert_eq!(layouter.pages(), layout(&document));
    let after = sung(&document);
    let words: Vec<&str> = after.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(words, ["2.", "two"]);
}

#[test]
fn syllables_go_to_a_side_of_their_note() {
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    let staff = document.pieces[0].staves[0].id;
    let sides = [LyricSide::Left, LyricSide::Centre, LyricSide::Right];
    let mut left = sides.map(|text| {
        let layer = &mut document.pieces[0].measures[0].staff_mut(staff).layers[0];
        let place = LyricPlace {
            note: LyricSide::Left,
            text,
        };
        layer.first[1].lyrics = vec![Syllable {
            place: Some(place),
            ..Syllable::new(LyricLine::Verse(1), "through".into(), LyricConnection::End)
        }];
        texts(&layout(&document), |element| {
            matches!(element, Element::Lyric(..))
        })[0]
            .0
    });
    left.reverse();
    assert!(left.is_sorted_by(|one, other| one < other));
}

#[test]
fn wide_syllables_push_notes_apart() {
    let mut document = piano(1, &[NoteValue::N16th; 16]);
    let staff = document.pieces[0].staves[0].id;
    let layer = &mut document.pieces[0].measures[0].staff_mut(staff).layers[0];
    for entry in &mut layer.first {
        entry.lyrics.push(Syllable::new(
            LyricLine::Verse(1),
            Text::plain("through"),
            LyricConnection::End,
        ));
    }
    let pages = layout(&document);
    let sung = texts(&pages, |element| matches!(element, Element::Lyric(..)));
    assert_eq!(sung.len(), 16);
    // Seven letters are wider than two staff spaces.
    let apart = |pair: &[(Length, String)]| pair[1].0 - pair[0].0 > Length::from_evpu(48);
    assert!(sung.windows(2).all(apart));
}

#[test]
fn chord_symbols_are_written_for_the_instrument() {
    let mut document = Document::with_instrument("Clarinet", &[Clef::TREBLE], 1);
    let id = document.ids.next();
    let piece = &mut document.pieces[0];
    piece.instruments[0].transposition = Interval {
        steps: 1,
        semitones: 2,
    };
    piece.measures[0].chords.push(ChordSymbol {
        id,
        staff: piece.staves[0].id,
        at: Fraction::ZERO,
        root: Some(ChordNote {
            step: Step::B,
            alteration: Alteration::FLAT,
        }),
        suffix: "7#11".to_owned(),
        bass: None,
    });
    let written: String = texts(&layout(&document), |element| element == Element::Mark(id))
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    assert_eq!(written, "C7\u{ED62}11");
}

#[test]
fn a_roll_has_a_line_on_each_staff_unless_it_goes_on() {
    for (joins_below, lines) in [(false, 2), (true, 1)] {
        let mut document = piano(1, &[NoteValue::Whole]);
        let ids = [document.ids.next(), document.ids.next()];
        let mut ids = ids.into_iter();
        let mut marks = Vec::new();
        for music in document.pieces[0].measures[0].music.values_mut() {
            let id = ids.next().unwrap();
            marks.push(id);
            let entry = &mut music.layers[0].first[0];
            entry.articulations.push(Articulation {
                id,
                kind: ArticulationKind::Arpeggio(ArpeggioDirection::Unmarked),
                placement: Placement::Auto,
                joins_below,
            });
        }
        let pages = layout(&document);
        let count = |id| of(&pages, Element::Mark(id)).len();
        assert_eq!(marks.into_iter().map(count).sum::<usize>(), lines);
    }
}

#[test]
fn strips_hold_the_whole_piece_on_one_line() {
    let document = piano(40, &[NoteValue::Eighth; 8]);
    let strips = strips(&document);
    assert!(strips.len() > 3);
    assert!(strips.iter().all(|strip| strip.height == strips[0].height));
    let measures = strips.iter().flat_map(|strip| &strip.measures);
    let measures: Vec<_> = measures.map(|area| area.index).collect();
    assert_eq!(measures, (0..40).collect::<Vec<_>>());
    for (_, note) in first_entries(&document, 0) {
        assert!(!of(&strips, Element::Note(note)).is_empty());
    }

    // The staff lines of neighbours touch at every cut.
    for strip in &strips[1..strips.len() - 1] {
        let lines = strip.instructions.iter().filter(|item| match item.shape {
            Shape::Line { from, to, .. } => (from.x, to.x) == (Length::ZERO, strip.width),
            _ => false,
        });
        assert_eq!(lines.count(), 10);
        let area = &strip.measures[0];
        assert_eq!(area.staves.len(), 2);
        assert_eq!(area.staves[0].top, area.top_left.y);
        assert_eq!(
            area.staves[1].top + area.staves[1].space * 4,
            area.bottom_right.y
        );
        assert!(area.top_left.x >= Length::ZERO && area.moments[0].1 > area.top_left.x);
    }
}

#[test]
fn a_small_staff_is_smaller_but_keeps_time_with_the_others() {
    let mut document = piano(3, &[NoteValue::Quarter; 4]);
    document.layouts[0].page.size = 100;
    document.pieces[0].staves[0].attributes.size = 50;
    let pages = layout(&document);
    let [upper, lower] = &pages[0].measures[0].staves[..] else {
        panic!("a piano has two staves");
    };
    assert_eq!(upper.space * 2, lower.space);
    // A system can make it smaller again.
    let (piece, measure) = (document.pieces[0].id, document.pieces[0].measures[0].id);
    let mut smaller = document.clone();
    let own = SystemStaff {
        size: Some(50),
        ..SystemStaff::default()
    };
    let system = SystemSettings {
        staves: [(document.pieces[0].staves[0].id, own)].into(),
        ..SystemSettings::default()
    };
    let in_piece = smaller.layouts[0].pieces.entry(piece).or_default();
    in_piece.systems.insert(measure, system);
    let space = layout(&smaller)[0].measures[0].staves[0].space;
    assert_eq!(space * 4, lower.space);

    let head = |staff: usize, number: usize| {
        let (_, note) = first_entries(&document, staff)[number];
        let Shape::Glyphs(run) = &of(&pages, Element::Note(note))[0].shape else {
            panic!("a notehead is a symbol");
        };
        (run.size, run.glyphs[0].at.x)
    };
    for number in 0..4 {
        let ((small, x), (full, other)) = (head(0, number), head(1, number));
        assert_eq!(small * 2, full);
        // Rounded once more on the way.
        assert!(
            (x - other).abs() <= Length::from_units(2),
            "{x:?} {other:?}"
        );
    }
}

#[test]
fn rests_under_a_beam_stay_clear_of_it() {
    let mut document = piano(1, &[NoteValue::N16th; 3]);
    let staff = document.pieces[0].staves[0].id;
    let entries = &mut document.pieces[0].measures[0].staff_mut(staff).layers[0].first;
    for entry in entries.iter_mut() {
        entry.notes[0].pitch = pitch(Step::C, 6);
        entry.beam = Beam::Join;
    }
    entries[0].beam = Beam::Break;
    entries[1].notes.clear();
    let (first, rest) = (entries[0].id, entries[1].id);
    let pages = layout(&document);
    let bars = of(&pages, Element::Beam(first));
    // One beam from note to note, and a stub at each of them.
    assert_eq!(bars.len(), 3);
    let top = |bar: &&Instruction| match &bar.shape {
        Shape::Fill(steps) => match steps[0] {
            PathStep::Move(at) => at.y,
            _ => panic!("a beam starts with a point"),
        },
        _ => panic!("a beam is filled"),
    };
    let beam = bars.iter().map(top).min().unwrap();
    let Shape::Glyphs(run) = &of(&pages, Element::Entry(rest))[0].shape else {
        panic!("a rest is a symbol");
    };
    let low = run.glyphs[0].at.y;
    assert!(low < beam, "{low:?} {beam:?}");
}

#[test]
fn slurs_keep_the_shape_that_was_made_by_hand() {
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    // Moves are measured at full size.
    document.layouts[0].page.size = 100;
    let entries = first_entries(&document, 0);
    let slur = document.ids.next();
    document.pieces[0].lines.push(Line {
        id: slur,
        kind: LineKind::Slur(LineStyle::Solid),
        start: Anchor::Entry(entries[0].0),
        end: Anchor::Entry(entries[3].0),
        placement: Placement::Below,
    });
    let element = Element::Line(slur, Segment(0));
    // The outer edge of the curve, from its start.
    let edge = |document: &Document| {
        let pages = layout(document);
        let Shape::Fill(steps) = &of(&pages, element)[0].shape else {
            panic!("a slur is filled");
        };
        let (PathStep::Move(start), PathStep::Curve(first, second, end)) = (steps[0], steps[1])
        else {
            panic!("a slur starts with a curve");
        };
        [start, first, second, end]
    };
    let automatic = edge(&document);
    let by = |x, y| Offset {
        x: Length::from_evpu(x),
        y: Length::from_evpu(y),
    };
    let moves = &mut document.layouts[0].adjustments;
    moves.set(element, Handle::Start, by(0, 24));
    moves.set(element, Handle::ControlStart, by(512, 200));
    moves.set(element, Handle::ControlEnd, by(-256, 240));
    let [start, first, second, end] = edge(&document);
    let near = |a: Point, b: Point| {
        // The ends and the middle of the line have a thickness.
        let most = Length::from_evpu(8);
        assert!(
            (a.x - b.x).abs() < most && (a.y - b.y).abs() < most,
            "{a:?} {b:?}"
        );
    };
    near(start, automatic[0].moved(by(0, 24)));
    near(end, automatic[3]);
    // The start is lower than the end, so the controls lean with the line
    // between them: 512 is a quarter of its length, and 256 an eighth.
    let side = |a: Length, b: Length| f64::from((b - a).units());
    let (dx, dy) = (side(start.x, end.x), side(start.y, end.y));
    assert!(dy < 0.0);
    let from = |point: Point, share: f64, away: f64| {
        let away = away * 64.0 / dx.hypot(dy);
        #[expect(clippy::cast_possible_truncation, reason = "a page is small")]
        let length = |units: f64| Length::from_units(units.round() as i32);
        point.moved(Offset {
            x: length(share * dx - away * dy),
            y: length(share * dy + away * dx),
        })
    };
    near(first, from(start, 0.25, 200.0));
    near(second, from(end, -0.125, 240.0));

    // Zeros, with which a part takes back what the score has, are no shape.
    for handle in [Handle::Start, Handle::ControlStart, Handle::ControlEnd] {
        let moves = &mut document.layouts[0].adjustments;
        moves.set(element, handle, by(0, 0));
    }
    assert_eq!(edge(&document), automatic);
}

#[test]
fn a_beam_goes_between_the_staves_when_its_notes_are_on_both() {
    let mut document = piano(1, &[NoteValue::Eighth; 8]);
    let (upper, lower) = {
        let staves = &document.pieces[0].staves;
        (staves[0].id, staves[1].id)
    };
    let measure = &mut document.pieces[0].measures[0];
    measure.staff_mut(upper).layers[0].first.clear();
    let entries = &mut measure.staff_mut(lower).layers[0].first;
    let first: Vec<_> = entries[..4].iter().map(|entry| entry.id).collect();
    for entry in &mut entries[2..4] {
        entry.notes[0].pitch.octave += 2;
        entry.notes[0].cross_staff = Some(upper);
    }
    // A chord on both staves.
    let high = Note {
        cross_staff: Some(upper),
        ..Note::new(document.ids.next(), pitch(Step::G, 5))
    };
    let low = entries[5].notes[0].id;
    let split = entries[5].id;
    entries[5].notes.push(high.clone());

    let pages = layout(&document);
    let height = |element| height_of(&pages, element);
    let beam = height(Element::Beam(first[0]));
    let notes = &document.pieces[0].measures[0].music[&lower].layers[0].first;
    for (index, entry) in notes[..4].iter().enumerate() {
        let note = height(Element::Note(entry.notes[0].id));
        assert_eq!(note > beam, index < 2, "note {index}");
        assert_eq!(of(&pages, Element::Stem(entry.id)).len(), 1);
    }
    assert!(height(Element::Note(high.id)) < height(Element::Note(low)));
    // Its stem has one part between the staves and one to the beam.
    assert_eq!(of(&pages, Element::Stem(split)).len(), 2);

    // Without the lower staff, the notes on the upper one keep their stems.
    let mut settings = SystemSettings::default();
    let hidden = settings.staves.entry(lower).or_default();
    hidden.visible = Some(false);
    let mut own = PieceLayout::default();
    let start = document.pieces[0].measures[0].id;
    own.systems.insert(start, settings);
    let piece = document.pieces[0].id;
    document.layouts[0].pieces.insert(piece, own);
    let pages = layout(&document);
    assert_eq!(of(&pages, Element::Stem(first[2])).len(), 1);
    assert_eq!(of(&pages, Element::Stem(first[0])).len(), 0);
}

fn symbol_glyph(symbol: char) -> melodia_text::GlyphId {
    let font = melodia_text::Font::get(crate::ink::font_for(symbol));
    font.glyph(symbol).expect("the font has every symbol").id
}

/// The height at which something starts.
fn height_of(pages: &[Page], element: Element) -> Length {
    match &of(pages, element)[0].shape {
        Shape::Glyphs(run) => run.glyphs[0].at.y,
        Shape::Fill(steps) => match steps[0] {
            PathStep::Move(to) => to.y,
            _ => panic!("a shape starts with a move"),
        },
        Shape::Line { from, .. } => from.y,
    }
}

#[test]
fn a_tie_reaches_the_other_staff_of_a_piano() {
    let mut document = piano(1, &[NoteValue::Half, NoteValue::Half]);
    let (upper, lower) = {
        let staves = &document.pieces[0].staves;
        (staves[0].id, staves[1].id)
    };
    let music = &mut document.pieces[0].measures[0];
    let middle = pitch(Step::C, 4);
    let first = &mut music.staff_mut(lower).layers[0].first[0].notes[0];
    (first.pitch, first.tie) = (middle, Some(Tie::default()));
    let first = first.id;
    let second = &mut music.staff_mut(upper).layers[0].first[1].notes[0];
    second.pitch = middle;
    let second = second.id;
    let pages = layout(&document);
    let tie = of(&pages, Element::Tie(first, Segment(0)));
    let [Instruction { shape, .. }] = tie[..] else {
        panic!("there is one tie");
    };
    let Shape::Fill(steps) = shape else {
        panic!("a tie is a shape");
    };
    let (PathStep::Move(from), PathStep::Line(to)) = (steps[0], steps[2]) else {
        panic!("a tie has two edges");
    };
    let near = |height: Length, note| {
        let away = height - height_of(&pages, Element::Note(note));
        away.abs() < Length::from_evpu(24)
    };
    assert!(near(from.y, first) && near(to.y, second));
}

#[test]
fn marks_stand_in_their_order_with_the_slur_between_them() {
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    let staff = document.pieces[0].staves[0].id;
    let entries = first_entries(&document, 0);
    let kinds = [
        ArticulationKind::Fermata(FermataLength::Normal),
        ArticulationKind::UpBow,
        ArticulationKind::Accent,
        ArticulationKind::Fingering("1".to_owned()),
        ArticulationKind::Staccato,
        ArticulationKind::Trill,
    ];
    let marks = kinds.map(|kind| Articulation {
        id: document.ids.next(),
        kind,
        placement: Placement::Above,
        joins_below: false,
    });
    let slurs = [1, 2].map(|from| Line {
        id: document.ids.next(),
        kind: LineKind::Slur(LineStyle::Solid),
        start: Anchor::Entry(entries[from].0),
        end: Anchor::Entry(entries[3].0),
        placement: Placement::Above,
    });
    let [long, short] = [0, 1].map(|slur: usize| Element::Line(slurs[slur].id, Segment(0)));
    let piece = &mut document.pieces[0];
    let music = piece.measures[0].staff_mut(staff);
    music.layers[0].first[3].articulations = marks.to_vec();
    piece.lines.extend(slurs);

    let pages = layout(&document);
    let end = |slur| match &of(&pages, slur)[0].shape {
        Shape::Fill(steps) => match steps[2] {
            PathStep::Line(to) => to.y,
            _ => panic!("a slur has two edges"),
        },
        _ => panic!("a slur is a shape"),
    };
    let mark = |index: usize| height_of(&pages, Element::Mark(marks[index].id));
    let heights = [
        height_of(&pages, Element::Note(entries[3].1)),
        mark(4),
        mark(2),
        end(short),
        end(long),
        mark(5),
        mark(3),
        mark(1),
        mark(0),
    ];
    assert!(
        heights.is_sorted_by(|lower, upper| lower > upper),
        "{heights:?}"
    );
}

#[test]
fn slashes_and_repeat_signs_take_the_place_of_notes() {
    let mut document = piano(4, &[NoteValue::Quarter; 4]);
    let notes = first_entries(&document, 0);
    let slur = document.ids.next();
    document.pieces[0].lines.push(Line {
        id: slur,
        kind: LineKind::Slur(LineStyle::Solid),
        start: Anchor::Entry(notes[0].0),
        end: Anchor::Entry(notes[2].0),
        placement: Placement::Auto,
    });
    let mut show = |notation| {
        document.pieces[0].staves[0].attributes.notation = notation;
        let pages = layout(&document);
        let count = |symbol| {
            let runs = pages.iter().flat_map(|page| &page.instructions);
            let runs = runs.filter_map(|item| match &item.shape {
                Shape::Glyphs(run) => Some(&run.glyphs),
                _ => None,
            });
            let glyph = symbol_glyph(symbol);
            runs.flatten().filter(|own| own.id == glyph).count()
        };
        let signs = [
            smufl::NOTEHEAD_SLASH,
            smufl::REPEAT_1_BAR,
            smufl::REPEAT_2_BARS,
        ];
        let note = of(&pages, Element::Note(notes[0].1)).len();
        let slur = of(&pages, Element::Line(slur, Segment(0))).len();
        (signs.map(count), note, slur)
    };
    assert_eq!(show(Notation::Standard), ([0, 0, 0], 1, 1));
    assert_eq!(show(Notation::Slashes), ([16, 0, 0], 0, 0));
    assert_eq!(show(Notation::Rhythm), ([16, 0, 0], 1, 1));
    assert_eq!(show(Notation::RepeatOneMeasure), ([0, 4, 0], 0, 0));
    assert_eq!(show(Notation::RepeatTwoMeasures), ([0, 0, 2], 0, 0));
    assert_eq!(show(Notation::Blank), ([0, 0, 0], 0, 0));
}

#[test]
fn parts_of_notes_go_where_they_were_moved_by_hand() {
    let mut document = piano(
        1,
        &[
            NoteValue::Quarter,
            NoteValue::Eighth,
            NoteValue::Eighth,
            NoteValue::Eighth,
        ],
    );
    let staff = document.pieces[0].staves[0].id;
    let layer = &mut document.pieces[0].measures[0].staff_mut(staff).layers[0];
    for entry in &mut layer.first {
        entry.notes[0].pitch.alteration = Alteration::SHARP;
    }
    layer.first[0].duration.dots = 1;
    let notes = first_entries(&document, 0);
    let [(quarter, first), _, (eighth, second), (last, third)] = notes[..] else {
        panic!("there are four notes");
    };
    let ends = |pages: &[Page], element| match &of(pages, element)[0].shape {
        Shape::Line { from, to, .. } => [*from, *to],
        Shape::Glyphs(run) => [run.glyphs[0].at; 2],
        // The upper left and right corner of a beam.
        Shape::Fill(steps) => match (steps[0], steps[1]) {
            (PathStep::Move(from), PathStep::Line(to)) => [from, to],
            _ => panic!("a beam has straight sides"),
        },
    };
    let elements = [
        Element::Note(first),
        Element::Accidental(first),
        Element::Dots(first),
        Element::Stem(quarter),
        Element::Note(second),
        Element::Stem(eighth),
        Element::Beam(eighth),
        Element::Stem(last),
        Element::Note(third),
    ];
    let before = layout(&document);
    let evpu = |x, y| Offset {
        x: Length::from_evpu(x),
        y: Length::from_evpu(y),
    };
    let moves = &mut document.layouts[0].adjustments;
    moves.set(Element::Entry(quarter), Handle::Whole, evpu(20, 0));
    moves.set(Element::Accidental(first), Handle::Whole, evpu(-6, 3));
    moves.set(Element::Stem(quarter), Handle::End, evpu(0, 10));
    moves.set(Element::Beam(eighth), Handle::End, evpu(0, 12));
    let after = layout(&document);
    let moved = elements.map(|element| {
        let (old, new) = (ends(&before, element), ends(&after, element));
        [0, 1].map(|end| (new[end].x - old[end].x, new[end].y - old[end].y))
    });
    let by = |x, y| (Length::from_evpu(x), Length::from_evpu(y));
    let expected = [
        [by(20, 0), by(20, 0)],
        [by(14, 3), by(14, 3)],
        [by(20, 0), by(20, 0)],
        [by(20, 0), by(20, 10)],
        [by(0, 0), by(0, 0)],
        [by(0, 0), by(0, 0)],
        [by(0, 0), by(0, 12)],
        [by(0, 0), by(0, 12)],
        [by(0, 0), by(0, 0)],
    ];
    // Pages are a little smaller than full size.
    let size = |(x, y): (Length, Length)| {
        let page = document.score().unwrap().page.size;
        let full = |length: Length| length.scale(100, i32::from(page));
        (full(x), full(y))
    };
    for (index, (moved, expected)) in moved.iter().zip(expected).enumerate() {
        for (one, (x, y)) in moved.iter().map(|&own| size(own)).zip(expected) {
            let near = |a: Length, b: Length| (a - b).abs() < Length::from_evpu(1);
            assert!(near(one.0, x) && near(one.1, y), "part {index}: {one:?}");
        }
    }
}

#[test]
fn empty_measures_of_a_part_are_joined_into_long_rests() {
    let mut document = Document::with_instrument("Flute", &[Clef::TREBLE], 12);
    let staff = document.pieces[0].staves[0].id;
    let note = Note::new(document.ids.next(), pitch(Step::G, 4));
    let note = Entry::chord(document.ids.next(), NoteValue::Whole, vec![note]);
    let measures = &mut document.pieces[0].measures;
    measures[4].staff_mut(staff).layers[0].first = vec![note];
    measures[9].repeat_start = true;
    document.layouts[0].join_rests = Some(3);
    let pages = layout(&document);
    // Four, one with music, four and three, each with its barline.
    let areas = &pages[0].measures;
    assert_eq!(areas.len(), 12);
    let ends: Vec<_> = areas.iter().map(|area| area.bottom_right.x).collect();
    let mut different = ends.clone();
    different.dedup();
    assert_eq!(different, [ends[0], ends[4], ends[5], ends[9]]);
    assert_eq!(ends[11], ends[9]);
    // Playback moves on evenly through them.
    let times: Vec<_> = areas.iter().map(|area| area.moments[0].1).collect();
    assert!(times.windows(2).all(|pair| pair[0] < pair[1]), "{times:?}");

    document.layouts[0].join_rests = None;
    let pages = layout(&document);
    let ends = pages[0].measures.iter();
    let mut ends: Vec<_> = ends.map(|area| area.bottom_right).collect();
    ends.dedup();
    assert_eq!(ends.len(), 12);
}

#[test]
fn a_clef_that_changes_at_a_barline_is_shown_once() {
    let end = Fraction::WHOLE;
    for (measure, at) in [(0, end), (1, Fraction::ZERO)] {
        let mut document = piano(2, &[NoteValue::Quarter; 4]);
        let staff = document.pieces[0].staves[0].id;
        let own = document.pieces[0].measures[measure].staff_mut(staff);
        own.clefs.push(ClefChange {
            at,
            clef: Clef::BASS,
            hidden: false,
        });
        let next = document.pieces[0].measures[1].id;
        let pages = layout(&document);
        let sign = Element::Signature(staff, next);
        assert_eq!(of(&pages, sign).len(), 1, "in measure {measure}");
    }
}

#[test]
fn barlines_run_through_the_outer_one_of_nested_groups() {
    let mut document = Document::with_instrument("Organ", &[Clef::TREBLE; 5], 2);
    let ids: Vec<_> = document.pieces[0].staves.iter().map(|own| own.id).collect();
    document.pieces[0].groups.clear();
    for last in [4, 1] {
        let group = StaffGroup {
            id: document.ids.next(),
            first: ids[0],
            last: ids[last],
            symbol: GroupSymbol::Bracket,
            joined_barlines: true,
            name: Text::default(),
            short_name: Text::default(),
            measures: None,
        };
        document.pieces[0].groups.push(group);
    }
    let page = &layout(&document)[0];
    let area = &page.measures[0];
    let (top, bottom) = (area.top_left.y, area.bottom_right.y);
    let reaches = |item: &&Instruction| match item.shape {
        Shape::Line { from, to, .. } => {
            from.x == to.x && from.x >= area.bottom_right.x && from.y <= top && to.y >= bottom
        }
        _ => false,
    };
    // One after the first measure and two at the end.
    assert_eq!(page.instructions.iter().filter(reaches).count(), 3);
}

#[test]
fn a_page_text_can_be_on_right_pages_only() {
    let mut document = piano(200, &[NoteValue::Quarter; 4]);
    document.add_usual_texts();
    let texts = &mut document.layouts[0].texts;
    texts.truncate(1);
    texts[0].text = Text::from("Verso");
    (texts[0].first_page, texts[0].last_page) = (1, None);
    texts[0].only_on = Some(PageHand::Right);
    let mark = Element::Mark(texts[0].id);
    let pages = layout(&document);
    assert!(pages.len() >= 4);
    for (index, page) in pages.iter().enumerate() {
        let count = of(std::slice::from_ref(page), mark).len();
        assert_eq!(count, usize::from(index % 2 == 0), "on page {}", index + 1);
    }
}

#[test]
fn a_speed_placed_by_hand_stands_beside_its_word() {
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    let mut marks = Vec::new();
    for (text, x) in [("Adagio", 1), ("(66)", 250)] {
        let id = document.ids.next();
        let own = &mut document.pieces[0].measures[0].expressions;
        own.push(Expression {
            id,
            scope: Scope::Piece,
            at: Fraction::ZERO,
            kind: ExpressionKind::Tempo(Tempo {
                words: Some(Text::from(text)),
                ..Tempo::default()
            }),
            placement: Placement::Above,
            hidden: false,
        });
        let by = Offset {
            x: Length::from_evpu(x),
            y: Length::ZERO,
        };
        let moves = &mut document.layouts[0].adjustments;
        moves.set(Element::Mark(id), Handle::Whole, by);
        marks.push(Element::Mark(id));
    }
    let pages = layout(&document);
    let start = |mark| match &of(&pages, mark)[0].shape {
        Shape::Glyphs(run) => run.glyphs[0].at,
        other => panic!("{other:?}"),
    };
    let (word, speed) = (start(marks[0]), start(marks[1]));
    assert_eq!(word.y, speed.y);
    assert!(speed.x > word.x + Length::from_evpu(100));
}

#[test]
fn the_rest_of_a_pickup_keeps_its_dot() {
    let mut document = piano(2, &[NoteValue::Quarter]);
    for measure in &mut document.pieces[0].measures {
        measure.length = Some(Fraction::new(3, 8));
        for music in measure.music.values_mut() {
            let entry = &mut music.layers[0].first[0];
            entry.notes.clear();
            entry.duration.dots = 1;
        }
    }
    let piece = &document.pieces[0];
    let (_, _, rest) = piece.entries().next().unwrap();
    // The rest itself and its dot.
    assert_eq!(of(&layout(&document), Element::Entry(rest.id)).len(), 2);
}

/// Numbers that look random but are the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        // The constants are Knuth's.
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % sides
    }
}

/// Makes one small change somewhere, and says in which measures.
fn change_something(document: &mut Document, dice: &mut Dice) -> BTreeSet<MeasureId> {
    let Document { ids, pieces, .. } = document;
    let piece = &mut pieces[0];
    let count = piece.measures.len();
    let place = dice.roll(count);
    let staff = piece.staves[dice.roll(piece.staves.len())].id;
    let mut changed = BTreeSet::from([piece.measures[place].id]);
    let kind = dice.roll(8);
    let measure = &mut piece.measures[place];
    let entries = &mut measure.staff_mut(staff).layers[0].first;
    let entry = dice.roll(entries.len());
    let step = Step::ALL[dice.roll(7)];
    match kind {
        0 | 1 => {
            let note = &mut entries[entry].notes[0];
            note.pitch = Pitch::new(step, Alteration::SHARP, 5);
        }
        2 => {
            let note = Note::new(ids.next(), pitch(step, 6));
            entries[entry].notes.push(note);
        }
        3 => {
            let note = &mut entries.last_mut().unwrap().notes[0];
            note.tie = note.tie.is_none().then(Tie::default);
        }
        4 => {
            let own = measure.staff_mut(staff);
            own.clefs.clear();
            own.clefs.push(ClefChange {
                at: Fraction::ZERO,
                clef: [Clef::BASS, Clef::ALTO][dice.roll(2)],
                hidden: false,
            });
        }
        5 => {
            let line = LyricLine::Verse(1);
            entries[entry].lyrics = vec![Syllable::new(
                line,
                Text::from("la"),
                LyricConnection::Hyphen,
            )];
        }
        6 if !piece.lines.is_empty() => {
            piece.lines.remove(dice.roll(piece.lines.len()));
            // Lines that are gone are found without help.
            changed.clear();
        }
        _ => {
            let start = entries[entry].id;
            let other = (place + dice.roll(12)).min(count - 1);
            let entries = &piece.measures[other].music[&staff].layers[0].first;
            let kinds = [
                LineKind::Slur(LineStyle::Solid),
                LineKind::Octave(1),
                LineKind::Crescendo,
            ];
            piece.lines.push(Line {
                id: ids.next(),
                kind: kinds[dice.roll(3)].clone(),
                start: Anchor::Entry(start),
                end: Anchor::Entry(entries.last().unwrap().id),
                placement: Placement::Auto,
            });
            changed.clear();
        }
    }
    changed
}

#[test]
fn following_changes_gives_the_same_pages_as_starting_again() {
    let mut document = piano(60, &[NoteValue::Eighth; 8]);
    document.add_usual_texts();
    let mut layouter = Layouter::new(&document, document.score().unwrap());
    let mut dice = Dice(4);
    let mut kept = 0;
    for turn in 0..25 {
        let changed = change_something(&mut document, &mut dice);
        let layout = document.score().unwrap();
        let before = layouter.pages().to_vec();
        let new = layouter.update(&document, layout, Changed::Measures(&changed));
        let pages = crate::layout(&document);
        assert!(layouter.pages() == pages, "after change {turn}");
        for (index, page) in pages.iter().enumerate() {
            if !new.contains(&index) {
                assert!(before[index] == *page);
                kept += 1;
            }
        }
    }
    assert!(kept > 20, "{kept} pages were kept");

    // Without the same measures, everything is laid out again.
    document.pieces[0].measures.truncate(20);
    let layout = document.score().unwrap();
    layouter.update(&document, layout, Changed::Measures(&BTreeSet::new()));
    assert!(layouter.pages() == crate::layout(&document));
}

#[test]
fn following_changes_gives_the_same_strips_as_starting_again() {
    let mut document = piano(60, &[NoteValue::Eighth; 8]);
    let mut layouter = StripLayouter::new(&document, document.score().unwrap());
    let mut dice = Dice(5);
    let mut kept = 0;
    for turn in 0..25 {
        let changed = change_something(&mut document, &mut dice);
        let layout = document.score().unwrap();
        let before = layouter.strips().to_vec();
        let new = layouter.update(&document, layout, Changed::Measures(&changed));
        let strips = strips(&document);
        assert!(layouter.strips() == strips, "after change {turn}");
        for (index, strip) in strips.iter().enumerate() {
            if !new.contains(&index) {
                assert!(before[index] == *strip);
                kept += 1;
            }
        }
    }
    assert!(kept > 20, "{kept} strips were kept");
}

#[test]
fn marks_placed_by_hand_keep_their_distance_from_the_staff() {
    // Low notes would push the marks down.
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    let staff = document.pieces[0].staves[0].id;
    let layer = &mut document.pieces[0].measures[0].staff_mut(staff).layers[0];
    for note in layer.first.iter_mut().flat_map(|entry| &mut entry.notes) {
        note.pitch.octave = 3;
    }
    let (dynamic, hairpin) = (document.ids.next(), document.ids.next());
    let piece = &mut document.pieces[0];
    let measure = piece.measures[0].id;
    piece.measures[0].expressions.push(Expression {
        id: dynamic,
        scope: Scope::Staff(staff),
        at: Fraction::ZERO,
        kind: ExpressionKind::Dynamic {
            dynamic: Dynamic::P,
            words: None,
        },
        placement: Placement::Below,
        hidden: false,
    });
    let place = |at| Anchor::Position(Position { staff, measure, at });
    piece.lines.push(Line {
        id: hairpin,
        kind: LineKind::Crescendo,
        start: place(Fraction::new(1, 4)),
        end: place(Fraction::new(3, 4)),
        placement: Placement::Below,
    });
    let down = |evpu| Offset {
        x: Length::ZERO,
        y: Length::from_evpu(evpu),
    };
    let (dynamic, hairpin) = (Element::Mark(dynamic), Element::Line(hairpin, Segment(0)));
    let moves = &mut document.layouts[0].adjustments;
    moves.set(dynamic, Handle::Whole, down(24));
    moves.set(hairpin, Handle::Start, down(24));
    moves.set(hairpin, Handle::End, down(48));

    let pages = layout(&document);
    let staff = pages[0].measures[0].staves[0];
    // In hundredths of a staff space below the staff.
    let depth = |y: Length| (y - staff.top - staff.space * 4).scale(100, staff.space.units());
    let near = |y, spaces: i32| {
        let difference = depth(y).units() - spaces;
        assert!(difference.abs() < 5, "{:?} is not {spaces}", depth(y));
    };
    let Shape::Glyphs(run) = &of(&pages, dynamic)[0].shape else {
        panic!("a dynamic is a symbol");
    };
    near(run.glyphs[0].at.y, 433);
    let sides = of(&pages, hairpin);
    let ends = sides.iter().map(|side| match side.shape {
        Shape::Line { from, to, .. } => (from.y, to.y),
        _ => panic!("a hairpin has two lines"),
    });
    let ends: Vec<_> = ends.collect();
    near((ends[0].0 + ends[1].0) / 2, 433);
    near((ends[0].1 + ends[1].1) / 2, 533);
}

#[test]
fn a_layout_can_hide_a_mark_and_a_staff_can_have_its_own_tempo() {
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    let lower = document.pieces[0].staves[1].id;
    let ids = [Scope::Piece, Scope::Staff(lower)].map(|scope| {
        let id = document.ids.next();
        document.pieces[0].measures[0].expressions.push(Expression {
            id,
            scope,
            at: Fraction::ZERO,
            kind: ExpressionKind::Tempo(Tempo {
                words: Some("Largo".into()),
                ..Tempo::default()
            }),
            placement: Placement::Above,
            hidden: false,
        });
        Element::Mark(id)
    });
    let height = |document: &Document, element| {
        let pages = layout(document);
        let found = of(&pages, element).into_iter();
        found
            .filter_map(|item| match &item.shape {
                Shape::Glyphs(run) => Some(run.glyphs[0].at.y),
                _ => None,
            })
            .next()
    };
    let [first, second] = ids.map(|id| height(&document, id).unwrap());
    // It stands above the lower staff, not over the other one.
    assert!(
        second > first + Length::from_evpu(96),
        "{first:?} {second:?}"
    );
    let Element::Mark(id) = ids[1] else {
        unreachable!()
    };
    document.layouts[0].hidden_marks.insert(id);
    assert_eq!(height(&document, ids[1]), None);
    assert!(height(&document, ids[0]).is_some());
}

#[test]
fn a_drawing_is_drawn_from_the_place_of_its_text() {
    let mut document = piano(1, &[NoteValue::Quarter; 4]);
    let id = document.ids.next();
    let scope = Scope::Staff(document.pieces[0].staves[0].id);
    let place = |x, y| Offset {
        x: Length::from_evpu(x),
        y: Length::from_evpu(y),
    };
    document.pieces[0].measures[0].texts.push(MeasureText {
        id,
        scope,
        at: Fraction::ZERO,
        text: Text::default(),
        placement: Placement::Above,
        strokes: vec![Stroke {
            from: place(0, 0),
            to: place(100, -30),
            thickness: Length::from_evpu(8),
        }],
    });
    let pages = layout(&document);
    let [line] = of(&pages, Element::Mark(id))[..] else {
        panic!("one line");
    };
    let Shape::Line { from, to, .. } = line.shape else {
        panic!("a line");
    };
    // Scaling may round by less than anything can print.
    let rise = (to.x - from.x).scale(30, 100);
    assert!((from.y - to.y - rise).abs() < Length::from_units(4));
    assert!(from.y < pages[0].measures[0].top_left.y);
}

#[test]
fn measure_numbers_stand_on_the_staves_that_show_them() {
    let mut document = piano(4, &[NoteValue::Quarter; 4]);
    let second = document.pieces[0].measures[1].id;
    let numbers = |document: &Document| of(&layout(document), Element::MeasureNumber(second)).len();
    assert_eq!(numbers(&document), 0);
    let region = NumberRegion {
        start: document.pieces[0].measures[0].id,
        first_number: 1,
        prefix: String::new(),
        show: ShowNumbers::Every(2),
        staves: NumberedStaves::Top,
        place: None,
    };
    document.pieces[0].numbering.push(region);
    assert_eq!(numbers(&document), 1);
    document.pieces[0].staves[1].attributes.measure_numbers = true;
    assert_eq!(numbers(&document), 2);
    // A hidden staff before it changes nothing.
    let upper = document.pieces[0].staves[0].id;
    let mut own = PieceLayout::default();
    let first = document.pieces[0].measures[0].id;
    let mut settings = SystemSettings::default();
    let hidden = SystemStaff {
        visible: Some(false),
        ..SystemStaff::default()
    };
    settings.staves.insert(upper, hidden);
    own.systems.insert(first, settings);
    let piece = document.pieces[0].id;
    let mut without = document.clone();
    without.layouts[0].pieces.insert(piece, own);
    without.pieces[0].numbering[0].staves = NumberedStaves::None;
    assert_eq!(numbers(&without), 1);
    document.pieces[0].numbering[0].staves = NumberedStaves::None;
    assert_eq!(numbers(&document), 1);
    document.pieces[0].numbering[0].show = ShowNumbers::Every(3);
    assert_eq!(numbers(&document), 0);
}

#[test]
fn an_excerpt_shows_only_its_measures_and_what_was_asked_for() {
    let mut document = piano(12, &[NoteValue::Quarter; 4]);
    let piece = &mut document.pieces[0];
    piece.measures[0].time = Some(TimeSignature::new(4, NoteValue::Quarter));
    // What comes after the excerpt must not be announced in it.
    piece.measures[6].time = Some(TimeSignature::new(3, NoteValue::Quarter));
    let mut asked = Excerpt {
        piece: piece.id,
        first: piece.measures[4].id,
        last: piece.measures[5].id,
        staves: Vec::new(),
        time: false,
        barline: false,
        names: false,
        numbers: false,
    };
    let layout = document.score().unwrap();
    let draw = |asked: &Excerpt| excerpt(&document, layout, asked, Length::ZERO);
    let count = |lines: &[Cropped], symbol: char| {
        let items = lines.iter().flat_map(|line| &line.page.instructions);
        let texts = items.filter(|item| match &item.shape {
            Shape::Glyphs(run) => run.text == symbol.to_string(),
            _ => false,
        });
        texts.count()
    };
    let digit = |digit| smufl::nth(smufl::TIME_0, digit);

    let lines = draw(&asked);
    assert_eq!(lines.len(), 1);
    let shown: Vec<_> = lines[0].page.measures.iter().map(|own| own.index).collect();
    assert_eq!(shown, [4, 5]);
    assert_eq!(count(&lines, digit(4)) + count(&lines, digit(3)), 0);
    assert!(lines[0].page.width < layout.page.width / 2, "not stretched");

    asked.time = true;
    asked.barline = true;
    asked.numbers = true;
    let full = draw(&asked);
    assert_eq!(count(&full, digit(4)), 4, "4/4 on two staves");
    assert_eq!(count(&full, digit(3)), 0);
    assert_eq!(count(&full, '5'), 1, "the number of the first measure");
    let bare = lines[0].page.instructions.len();
    assert!(full[0].page.instructions.len() > bare + 5);

    asked.staves = vec![document.pieces[0].staves[1].id];
    assert_eq!(count(&draw(&asked), digit(4)), 2);
    asked.last = MeasureId::from(9_999);
    assert_eq!(draw(&asked), []);
}

#[test]
fn lines_are_those_of_the_pages_and_stand_below_each_other() {
    let document = piano(60, &[NoteValue::Eighth; 8]);
    let layout = document.score().unwrap();
    let lines = lines_of(&document, layout, Length::from_mm(1));
    let pages = crate::layout(&document);
    let mut placed = pages.iter().flat_map(|page| &page.measures);
    for line in &lines {
        assert_eq!(line.page.width, lines[0].page.width);
        assert_eq!(line.at.x, lines[0].at.x);
        for own in &line.page.measures {
            let on_page = placed.next().unwrap();
            assert_eq!(own.measure, on_page.measure);
            assert_eq!(own.top_left.x + line.at.x, on_page.top_left.x);
        }
    }
    assert!(placed.next().is_none());
}

#[test]
fn a_locked_line_holds_its_measures_however_tight() {
    let mut document = piano(12, &[NoteValue::Eighth; 8]);
    let free = layout(&document);
    let piece = &document.pieces[0];
    let (id, first) = (piece.id, piece.measures[0].id);
    let own = document.layouts[0].pieces.entry(id).or_default();
    own.systems.entry(first).or_default().locked = true;
    let tight = layout(&document);
    let height = |page: &crate::Page, index: usize| page.measures[index].top_left.y;
    assert_ne!(
        height(&free[0], 0),
        height(&free[0], 11),
        "too much for a line"
    );
    assert_eq!(height(&tight[0], 0), height(&tight[0], 11));
    let page = document.layouts[0].page;
    let edge = page.width - page.margins.right;
    let end = tight[0].measures[11].bottom_right.x;
    assert!(end <= edge, "{end:?} stays before {edge:?}");
}

#[test]
fn lines_barlines_and_stems_change_within_a_line() {
    let mut document = piano(3, &[NoteValue::Half; 2]);
    let style = document.ids.next();
    document.styles.staff_styles.push(StaffStyle {
        id: style,
        name: "One line".into(),
        changes: StaffAttributeChanges {
            lines: Some(1),
            barlines: Some(false),
            stems: Some(false),
            ..StaffAttributeChanges::default()
        },
    });
    let piece = &mut document.pieces[0];
    let staff = piece.staves[0].id;
    let second = piece.measures[1].id;
    piece.staves[0].styles.push(StyleRegion {
        style,
        start: (second, Fraction::ZERO),
        end: (second, Fraction::WHOLE),
    });
    let pages = layout(&document);
    let measures = &pages[0].measures;
    // Horizontal lines in the middle of each measure, and its stems.
    let lines_in = |index: usize| {
        let area = &measures[index];
        let middle = (area.top_left.x + area.bottom_right.x) / 2;
        let lines = pages[0].instructions.iter().filter(|item| {
            item.element.is_none()
                && matches!(item.shape, Shape::Line { from, to, .. }
                    if from.y == to.y && from.x <= middle && to.x >= middle
                        && from.y < area.top_left.y + Length::from_evpu(130))
        });
        lines.count()
    };
    assert_eq!([0, 1, 2].map(lines_in), [5, 1, 5]);
    let stems = |index: usize| {
        let entries = &document.pieces[0].measures[index].music[&staff].layers[0].first;
        let stems = entries
            .iter()
            .map(|entry| of(&pages, Element::Stem(entry.id)).len());
        stems.sum::<usize>()
    };
    assert_eq!([0, 1, 2].map(stems), [2, 0, 2]);
}

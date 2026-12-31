//! Checks on whole pages.

use melodia_model::{
    Alteration, Anchor, ArpeggioDirection, Articulation, ArticulationKind, ChordNote, ChordSymbol,
    Clef, Document, Element, Entry, EntryId, Expression, ExpressionKind, Fraction, Interval,
    Length, Line, LineKind, LineStyle, LyricConnection, LyricLine, Note, NoteId, NoteValue,
    PieceLayout, Pitch, Placement, Scope, Segment, Step, Syllable, SystemSettings, SystemStaff,
    SystemStart, Text, Tie,
};

use crate::{Instruction, Page, Shape, layout};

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
        layer.first[index].lyrics.push(Syllable {
            line: LyricLine::Verse(1),
            text: Text::plain(text),
            connection,
        });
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
fn wide_syllables_push_notes_apart() {
    let mut document = piano(1, &[NoteValue::N16th; 16]);
    let staff = document.pieces[0].staves[0].id;
    let layer = &mut document.pieces[0].measures[0].staff_mut(staff).layers[0];
    for entry in &mut layer.first {
        entry.lyrics.push(Syllable {
            line: LyricLine::Verse(1),
            text: Text::plain("through"),
            connection: LyricConnection::End,
        });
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
fn a_chord_rolled_over_two_staves_has_one_line() {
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
        });
    }
    let pages = layout(&document);
    let count = |id| of(&pages, Element::Mark(id)).len();
    assert_eq!(marks.into_iter().map(count).sum::<usize>(), 1);
}

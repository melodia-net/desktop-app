//! Small answers of the helper, written by hand, and the scores they become.
//! `tests/finale_samples.rs` reads real files.

use melodia_model::{
    AccidentalDisplay, Alteration, Anchor, Beam, Clef, ClefSign, Duration, Dynamic, Element,
    ExpressionKind, Fraction, GroupSymbol, Handle, Insert, Interval, Length, LineKind,
    LyricConnection, NoteValue, NumberedStaves, Offset, PageHand, PageSide, PageTextKind, Piece,
    Pitch, Placement, Scope, Segment, ShowNumbers, Step, Stroke, SystemStart, TextContent,
    TimeSymbol, Tremolo, TupletNumber, timed,
};
use serde_json::{Value, json};

use super::*;

/// An answer with one treble staff and measures in 4/4, with changes on top.
fn read(measures: usize, changes: &Value) -> Import {
    let four = json!({"parts": [{"beats": [[4, 1]], "units": [1024]}]});
    let measures: Vec<Value> = (1..=measures)
        .map(|id| json!({"id": id, "key": {"fifths": 0}, "time": four, "barline": "normal"}))
        .collect();
    let mut answer = json!({
        "format": 1,
        "source": {"modified": {"version": [27, 4]}},
        "options": {"written_pitch": true},
        "clefs": [
            {"kind": "g", "middle_c": -10, "position": -6},
            {"kind": "f", "middle_c": 2, "position": -2},
            {"kind": "g", "octave": -1, "middle_c": -3, "position": -6},
        ],
        "staves": [{"id": 1, "clef": 0, "lines": 5}],
        "instruments": [[1]],
        "measures": measures,
        "parts": [{"id": 0, "staves": [1]}],
    });
    merge(&mut answer, changes);
    from_reader(answer.to_string().as_bytes()).unwrap()
}

/// Puts the changes into an answer. Lists are replaced, unless the change is an
/// object with places in the list.
fn merge(target: &mut Value, changes: &Value) {
    let Value::Object(changes) = changes else {
        *target = changes.clone();
        return;
    };
    for (name, change) in changes {
        match target {
            Value::Array(list) => merge(&mut list[name.parse::<usize>().unwrap()], change),
            _ => merge(&mut target[name], change),
        }
    }
}

fn piece(import: &Import) -> &Piece {
    &import.document.pieces[0]
}

fn merge_new(target: &mut Value, more: Value) {
    if let (Value::Object(target), Value::Object(more)) = (target, more) {
        target.extend(more);
    }
}

/// One layer of entries that follow each other.
fn cell(measure: usize, entries: &Value) -> Value {
    json!({"staff": 1, "measure": measure, "layers": [{"layer": 1, "entries": entries}]})
}

fn quarter(id: i64, beat: i64) -> Value {
    json!({
        "id": id, "edu": 1024, "at": [beat, 4], "lasts": [1, 4],
        "notes": [{"id": 1, "pitch": [0, 4, 0]}],
    })
}

fn losses(import: &Import) -> Vec<Loss> {
    import.report.losses.keys().copied().collect()
}

#[test]
fn notes_keep_their_pitch_and_time() {
    let import = read(
        1,
        &json!({"cells": [cell(1, &json!([
            {"id": 7, "edu": 1536, "at": [0, 1], "lasts": [3, 8], "stem": "down", "notes": [
                {"id": 1, "pitch": [6, 4, -1], "tie": true, "tie_side": "above"},
                {"id": 2, "pitch": [0, 4, 0]},
            ]},
            {"id": 8, "edu": 512, "at": [3, 8], "lasts": [1, 8], "rest": true},
            {"id": 9, "edu": 2048, "at": [1, 2], "lasts": [1, 2], "notes": [
                {"id": 1, "pitch": [6, 4, -1], "accidental": true, "parentheses": true},
                {"id": 2, "pitch": [3, 5, 1], "tie_from_nothing": true},
            ]},
        ]))]}),
    );
    let entries: Vec<_> = piece(&import)
        .entries()
        .map(|(_, _, entry)| entry)
        .collect();
    assert_eq!(entries[0].duration, Duration::dotted(NoteValue::Quarter, 1));
    // From the lowest.
    let b_flat = Pitch::new(Step::B, Alteration::FLAT, 4);
    assert_eq!(entries[0].notes[1].pitch, b_flat);
    assert_eq!(entries[0].notes[1].tie.unwrap().placement, Placement::Above);
    assert!(entries[1].is_rest());
    let held = &entries[2].notes[1];
    assert_eq!(held.accidental, AccidentalDisplay::Hidden);
    assert_eq!(losses(&import), []);
}

#[test]
fn a_triplet_is_as_long_as_in_finale() {
    let third = |id: i64, at: i64| {
        json!({
            "id": id, "edu": 512, "at": [at, 12], "lasts": [1, 12],
            "beam_left": at > 0, "beam_right": at < 2,
            "notes": [{"id": 1, "pitch": [4, 4, 0]}],
        })
    };
    let mut music = cell(
        1,
        &json!([third(1, 0), third(2, 1), third(3, 2), quarter(4, 1)]),
    );
    music["layers"][0]["tuplets"] = json!([{
        "first": 0, "last": 2, "number": 3, "number_edu": 512,
        "in_place_of": 2, "in_place_of_edu": 512, "shows": "number", "bracket": "bracket",
    }]);
    let import = read(1, &json!({"cells": [music]}));
    let entries = &piece(&import).measures[0]
        .music
        .values()
        .next()
        .unwrap()
        .layers[0]
        .first;
    assert_eq!(entries[0].tuplets[0].number, TupletNumber::Count);
    assert_eq!(entries[1].beam, Beam::Join);
    assert_eq!(timed(Fraction::ZERO, entries)[3].at, Fraction::new(1, 4));
    assert_eq!(losses(&import), []);
}

#[test]
fn what_the_helper_only_counts_is_reported() {
    let import = read(1, &json!({"left_out": {"adjustments": 3, "ossias": 1}}));
    assert_eq!(losses(&import), [Loss::Adjustment, Loss::Ossia]);
    assert_eq!(import.report.losses[&Loss::Adjustment], 3);
}

#[test]
fn a_tremolo_between_two_notes_gets_its_usual_look() {
    // Two 32nd notes, stretched to a half note.
    let half = |id: i64, at: i64| {
        json!({
            "id": id, "edu": 128, "at": [at, 4], "lasts": [1, 4],
            "notes": [{"id": 1, "pitch": [0, 4, 0]}],
        })
    };
    let mut music = cell(1, &json!([half(1, 0), half(2, 1), quarter(3, 2)]));
    music["layers"][0]["tuplets"] = json!([{
        "first": 0, "last": 1, "number": 2, "number_edu": 128, "in_place_of": 1,
        "in_place_of_edu": 2048, "tremolo": true, "shows": "nothing", "bracket": "none",
    }]);
    let import = read(1, &json!({"cells": [music]}));
    let entries: Vec<_> = piece(&import)
        .entries()
        .map(|(_, _, entry)| entry)
        .collect();
    assert_eq!(entries[0].tremolo, Some(Tremolo::WithNext(3)));
    assert_eq!(entries[0].duration, NoteValue::Half.into());
    assert_eq!(entries[1].duration, NoteValue::Half.into());
    assert_eq!(losses(&import), []);
}

#[test]
fn rounded_playback_notes_keep_their_exact_time() {
    // Finale rounds a 64th note in a triplet to 85 of its units.
    let third = |id: i64| {
        json!({
            "id": id, "edu": 85, "at": [85 * (id - 1), 4096], "lasts": [85, 4096], "hidden": true,
            "notes": [{"id": 1, "pitch": [0, 4, 0]}],
        })
    };
    let one = json!({
        "id": 4, "edu": 1, "at": [255, 4096], "lasts": [1, 4096], "hidden": true, "rest": true,
    });
    let entries = json!([third(1), third(2), third(3), one, {
        "id": 5, "edu": 1024, "at": [1, 16], "lasts": [1, 4], "rest": true,
    }]);
    let import = read(1, &json!({"cells": [cell(1, &entries)]}));
    let music = piece(&import).measures[0].music.values().next().unwrap();
    let entries = &music.layers[0].first;
    assert_eq!(entries[0].duration, NoteValue::N32nd.into());
    assert_eq!(entries[3].duration, NoteValue::N4096th.into());
    assert_eq!(timed(Fraction::ZERO, entries)[4].at, Fraction::new(1, 16));
    assert_eq!(losses(&import), []);
}

#[test]
fn a_second_voice_starts_where_it_did() {
    let mut below = quarter(3, 1);
    below["voice2"] = json!(true);
    let entries = json!([
        quarter(1, 0),
        quarter(2, 1),
        below,
        quarter(4, 2),
        quarter(5, 3)
    ]);
    let import = read(1, &json!({"cells": [cell(1, &entries)]}));
    let music = piece(&import).measures[0].music.values().next().unwrap();
    assert_eq!(music.layers[0].first.len(), 4);
    assert_eq!(music.layers[0].second[0].at, Fraction::QUARTER);
}

#[test]
fn a_pickup_is_a_short_measure() {
    // Finale used to put empty time before the notes.
    let import = read(
        2,
        &json!({
            "measures": {"0": {"pickup_spacer": [3, 4]}},
            "cells": [cell(1, &json!([quarter(1, 3)]))],
        }),
    );
    let piece = piece(&import);
    assert_eq!(piece.measures[0].length, Some(Fraction::QUARTER));
    assert_eq!(piece.measures[1].length, None);
    assert_eq!(piece.entries().count(), 1);
    assert_eq!(losses(&import), []);
}

#[test]
fn an_empty_measure_stays_empty() {
    let rest = json!([{
        "id": 1, "edu": 4096, "at": [0, 1], "lasts": [1, 1], "rest": true, "whole_measure": true,
    }]);
    let import = read(1, &json!({"cells": [cell(1, &rest)]}));
    assert_eq!(piece(&import).entries().count(), 0);

    // A hidden rest shows nothing at all, which an empty measure would not.
    let mut hidden = rest;
    hidden[0]["hidden"] = json!(true);
    let import = read(1, &json!({"cells": [cell(1, &hidden)]}));
    assert!(piece(&import).entries().all(|(_, _, entry)| entry.hidden));
    assert_eq!(piece(&import).entries().count(), 1);
}

#[test]
fn keys_and_times_are_written_where_they_change() {
    let six = json!({"parts": [{"beats": [[2, 1]], "units": [1536]}]});
    let import = read(
        3,
        &json!({"measures": {
            "1": {"key": {"fifths": -3, "mode": 1}, "time": six},
            "2": {"key": {"fifths": -3, "mode": 1}, "time": six, "barline": "final"},
        }}),
    );
    let measures = &piece(&import).measures;
    let keys: Vec<_> = measures
        .iter()
        .map(|one| one.key.map(|key| key.key.fifths))
        .collect();
    assert_eq!(keys, [Some(0), Some(-3), None]);
    let time = measures[1].time.as_ref().unwrap();
    assert_eq!(
        (time.parts[0].counts.as_slice(), time.parts[0].unit),
        ([6].as_slice(), NoteValue::Eighth)
    );
    assert_eq!(time.symbol, TimeSymbol::Numbers);
    assert_eq!(measures[2].time, None);
}

#[test]
fn transposing_instruments_sound_right_and_have_their_clef() {
    let import = read(
        1,
        &json!({"staves": [{
            "id": 1, "clef": 1, "lines": 5,
            "name": [{"text": "Tenor Sax"}], "name_number": "2",
            "transposition": {"steps": 8, "alteration": 0, "clef": 0},
        }]}),
    );
    let piece = piece(&import);
    assert_eq!(piece.staves[0].clef, Clef::TREBLE);
    let interval = Interval {
        steps: 8,
        semitones: 14,
    };
    assert_eq!(piece.instruments[0].transposition, interval);
    assert_eq!(piece.instruments[0].name.to_plain(), "Tenor Sax 2");
}

#[test]
fn a_piano_is_one_instrument_with_a_brace() {
    let import = read(
        1,
        &json!({
            "staves": [{"id": 1, "clef": 0, "lines": 5}, {"id": 2, "clef": 1, "lines": 5}],
            "instruments": [[1, 2]],
            "groups": [{
                "from_staff": 1, "to_staff": 2, "bracket": "brace", "barlines": "through",
                "name": [{"text": "Piano"}],
            }],
            "parts": [{"id": 0, "staves": [1, 2]}],
        }),
    );
    let piece = piece(&import);
    assert_eq!(piece.instruments.len(), 1);
    assert_eq!(piece.instruments[0].name.to_plain(), "Piano");
    assert_eq!(piece.groups[0].symbol, GroupSymbol::Brace);
    // The name is printed once.
    assert_eq!(piece.groups[0].name.to_plain(), "");
}

#[test]
fn a_group_can_be_for_some_measures_only() {
    let group = |measures: Value| {
        let mut group = json!({
            "from_staff": 1, "to_staff": 2, "bracket": "bracket", "barlines": "through",
            "name": [{"text": "Fl."}],
        });
        merge_new(&mut group, measures);
        group
    };
    let import = read(
        4,
        &json!({
            "staves": [{"id": 1, "clef": 0, "lines": 5}, {"id": 2, "clef": 0, "lines": 5}],
            "instruments": [[1], [2]],
            "groups": [
                group(json!({"from_measure": 2, "to_measure": 3})),
                group(json!({"from_measure": 1, "to_measure": 4})),
            ],
            "parts": [{"id": 0, "staves": [1, 2]}],
        }),
    );
    let piece = piece(&import);
    let shown = |measure| piece.groups_at(measure).count();
    assert_eq!([0, 1, 2, 3].map(shown), [1, 2, 2, 1]);
    assert_eq!(losses(&import), []);
}

#[test]
fn a_clef_with_an_eight_sounds_lower() {
    let import = read(
        1,
        &json!({"cells": [{
            "staff": 1, "measure": 1, "layers": [],
            "clefs": [{"clef": 2, "at": [0, 1]}, {"clef": 1, "at": [1, 2], "show": false}],
        }]}),
    );
    let staff = &piece(&import).staves[0];
    assert_eq!((staff.clef.sign, staff.clef.octave), (ClefSign::G, -1));
    let music = piece(&import).measures[0].music.values().next().unwrap();
    assert_eq!(music.clefs.len(), 1);
    assert_eq!(music.clefs[0].clef, Clef::BASS);
    assert!(music.clefs[0].hidden);
    assert_eq!(losses(&import), []);
}

#[test]
fn marks_moved_by_hand_stay_where_they_were_put() {
    let import = read(
        1,
        &json!({
            "cells": [cell(1, &json!([quarter(5, 0)]))],
            "expressions": [{
                "measure": 1, "staff": 1, "at": [0, 1], "kind": "dynamics", "offset": [10, -20],
                "horizontal": "left_of_note", "vertical": "below_staff_or_entry",
                "text": [{"text": "p", "glyphs": [["dynamicPiano", 0xE520]]}],
            }, {
                "measure": 1, "staff": -1, "at": [0, 1], "kind": "tempo",
                "vertical": "above_staff", "text": [
                    {"text": "Lento ("},
                    {"text": "q", "glyphs": [["metNoteQuarterUp", 0xECA5]]},
                    {"text": " = 50)"},
                ],
            }, {
                // Left behind by a staff that was deleted.
                "measure": 1, "staff": 9, "at": [0, 1], "kind": "dynamics",
                "text": [{"text": "f", "glyphs": [["dynamicForte", 0xE522]]}],
            }],
        }),
    );
    let expressions = &piece(&import).measures[0].expressions;
    assert_eq!(expressions.len(), 2);
    assert!(matches!(
        expressions[0].kind,
        ExpressionKind::Dynamic {
            dynamic: Dynamic::P,
            words: None
        }
    ));
    assert_eq!(expressions[0].placement, Placement::Below);
    // Finale counts upwards from 96 EVPU below the staff, and Melodia downwards
    // from 80.
    let moved = Offset {
        x: Length::from_evpu(10),
        y: Length::from_evpu(36),
    };
    let score = import.document.score().unwrap();
    let element = Element::Mark(expressions[0].id);
    assert_eq!(score.adjustments.get(element, Handle::Whole), Some(moved));

    assert_eq!(expressions[1].scope, Scope::Piece);
    let ExpressionKind::Tempo(tempo) = &expressions[1].kind else {
        panic!("{:?}", expressions[1].kind);
    };
    assert_eq!(tempo.words.as_ref().unwrap().to_plain(), "Lento");
    assert_eq!(tempo.metronome.unwrap().millibeats_per_minute, 50_000);
}

#[test]
fn distances_that_all_marks_have_are_not_moves() {
    let notes: Vec<Value> = [[7, -16], [7, -16], [7, -10], [7, -76]]
        .into_iter()
        .zip(0..)
        .map(|(offset, beat)| {
            let mut note = quarter(5 + beat, beat);
            note["articulations"] = json!([{"def": 1, "offset": offset, "above": true}]);
            note
        })
        .chain([{
            let mut note = quarter(9, 4);
            note["articulations"] = json!([{"def": 1, "offset": [7, -16], "above": true}]);
            note
        }])
        .collect();
    let import = read(
        1,
        &json!({
            "articulations": [{"id": 1, "main": {
                "char": 46, "font": "Maestro", "glyph": "articStaccatoAbove", "code": 0xE4A2,
            }}],
            "cells": [cell(1, &json!(notes))],
        }),
    );
    let marks: Vec<_> = piece(&import)
        .entries()
        .flat_map(|(_, _, entry)| &entry.articulations)
        .collect();
    let moves = &import.document.score().unwrap().adjustments;
    let moved = |index: usize| moves.get(Element::Mark(marks[index].id), Handle::Whole);
    assert_eq!([moved(0), moved(1), moved(4)], [None; 3]);
    // Heights go down here, and up in Finale.
    assert_eq!(moved(2).unwrap().y, Length::from_evpu(-6));
    // So far that it is on the other side.
    assert_eq!(moved(3), None);
    assert_eq!(marks[3].placement, Placement::Below);
}

#[test]
fn slurs_hold_on_to_their_notes_and_hairpins_to_a_time() {
    let import = read(
        1,
        &json!({
            "cells": [cell(1, &json!([quarter(5, 0), quarter(6, 1)]))],
            "shapes": [{
                "kind": "slur", "on_notes": true, "side": "above",
                "start": {"staff": 1, "measure": 1, "at": [0, 1], "entry": 5},
                "end": {"staff": 1, "measure": 1, "at": [1, 4], "entry": 6},
            }, {
                "kind": "crescendo",
                "start": {"staff": 1, "measure": 1, "at": [0, 1], "offset": [0, -140]},
                "end": {"staff": 1, "measure": 1, "at": [3, 4], "offset": [0, -140]},
            }, {
                "kind": "bend",
                "start": {"staff": 1, "measure": 1, "at": [0, 1]},
                "end": {"staff": 1, "measure": 1, "at": [1, 4]},
            }, {
                "kind": "slur",
                "start": {"staff": 9, "measure": 1, "at": [0, 1]},
                "end": {"staff": 9, "measure": 1, "at": [1, 4]},
            }],
        }),
    );
    let piece = piece(&import);
    let ids: Vec<_> = piece.entries().map(|(_, _, entry)| entry.id).collect();
    assert_eq!(piece.lines[0].start, Anchor::Entry(ids[0]));
    assert_eq!(piece.lines[0].end, Anchor::Entry(ids[1]));
    assert_eq!(piece.lines[1].kind, LineKind::Crescendo);
    assert_eq!(piece.lines[1].placement, Placement::Below);
    assert!(matches!(piece.lines[1].end, Anchor::Position(end) if end.at == Fraction::new(3, 4)));
    // It is 44 EVPU below the staff, and Melodia counts from 80 below.
    let element = Element::Line(piece.lines[1].id, Segment::default());
    let score = import.document.score().unwrap();
    for handle in [Handle::Start, Handle::End] {
        let moved = score.adjustments.get(element, handle).unwrap();
        assert_eq!(moved.y, Length::from_evpu(-36));
    }
    // The bend is reported, not lost in silence. The last slur is on a staff
    // that was deleted, so Finale does not show it either.
    assert_eq!(import.report.losses[&Loss::Line], 1);
    assert_eq!(losses(&import), [Loss::Line]);
}

#[test]
fn a_part_keeps_what_was_moved_only_there() {
    let end = |at: i64, entry: i64| json!({"staff": 1, "measure": 1, "at": [at, 4], "entry": entry, "offset": [0, 4]});
    let expression = |offset: [i64; 2], hidden: bool, in_parts: Value| {
        json!({
            "measure": 1, "staff": 1, "at": [0, 1], "kind": "expressive",
            "text": [{"text": "dolce"}], "vertical": "below_staff_or_entry",
            "horizontal": "music_start", "offset": offset, "hidden": hidden, "in_parts": in_parts,
        })
    };
    let import = read(
        1,
        &json!({
            "parts": [{"id": 0, "staves": [1]}, {"id": 3, "name": "Flute", "staves": [1]}],
            "cells": [cell(1, &json!([quarter(5, 0), quarter(6, 1)]))],
            "expressions": [
                expression([5, -20], false, json!([{"part": 3, "offset": [0, 0]}])),
                expression([5, -20], false, json!([{"part": 3, "offset": [9, 200]}])),
                expression([5, -20], false, json!([{"part": 3, "offset": [5, -20], "hidden": true}])),
                expression([0, 0], true, json!([{"part": 3, "offset": [0, 0]}])),
            ],
            "shapes": [{
                "kind": "slur", "on_notes": true, "start": end(0, 5), "end": end(1, 6),
                "curve": [300, 40, -300, 40],
                "in_parts": [{"part": 3, "start": [0, 4], "end": [2, 8], "curve": [0, 0, 0, 0]}],
            }],
        }),
    );
    let document = &import.document;
    let [score, part] = &document.layouts[..] else {
        panic!("{:?}", document.layouts);
    };
    let marks = &piece(&import).measures[0].expressions;
    let moved = |layout: &melodia_model::Layout, index: usize| {
        let element = Element::Mark(marks[index].id);
        let moved = layout.adjustments.get(element, Handle::Whole);
        moved.map(|by| (by.x, by.y))
    };
    let evpu = Length::from_evpu;
    // Back to where it is without a move.
    assert!(moved(score, 0).is_some());
    assert_eq!(moved(part, 0), Some((evpu(0), evpu(0))));
    // It counts from the side that the score has it on, however far it went.
    let (score_y, part_y) = (moved(score, 1).unwrap().1, moved(part, 1).unwrap().1);
    assert_eq!(part_y - score_y, evpu(-220));
    // Hidden in one of the two.
    assert_eq!(moved(part, 2), None);
    assert!(part.hidden_marks.contains(&marks[2].id));
    assert!(score.hidden_marks.contains(&marks[3].id));
    assert_eq!((score.hidden_marks.len(), part.hidden_marks.len()), (1, 1));
    assert!(marks.iter().all(|mark| !mark.hidden));

    let slur = Element::Line(piece(&import).lines[0].id, Segment::default());
    let of_slur = |handle| part.adjustments.get(slur, handle);
    assert_eq!(of_slur(Handle::Start), None);
    assert_eq!(of_slur(Handle::End).unwrap().y, evpu(-8));
    assert_eq!(of_slur(Handle::ControlStart), Some(Offset::default()));
    assert_eq!(of_slur(Handle::ControlEnd), Some(Offset::default()));
}

#[test]
fn notes_under_an_octave_line_sound_an_octave_away() {
    let end = |at: [i64; 2], x: i64| json!({"staff": 1, "measure": 1, "at": at, "offset": [x, 90]});
    let import = read(
        1,
        &json!({
            "cells": [cell(1, &json!([quarter(5, 0), quarter(6, 1), quarter(7, 2), quarter(8, 3)]))],
            "shapes": [
                // It starts a little inside the first note, and ends before the second.
                {"kind": "octave_up", "start": end([53, 2048], 0), "end": end([1, 4], -10)},
                // It ends over the last note.
                {"kind": "two_octaves_down", "start": end([1, 2], -20), "end": end([3, 4], 20)},
            ],
        }),
    );
    let octaves: Vec<_> = piece(&import)
        .entries()
        .map(|(_, _, entry)| entry.notes[0].pitch.octave)
        .collect();
    assert_eq!(octaves, [5, 4, 2, 2]);
}

#[test]
fn slurs_shaped_by_hand_keep_their_shape() {
    let slur = |more: &Value| {
        let mut slur = json!({
            "kind": "slur", "on_notes": true,
            "start": {"staff": 1, "measure": 1, "at": [0, 1], "entry": 5, "offset": [0, -12]},
            "end": {"staff": 1, "measure": 1, "at": [1, 4], "entry": 6},
        });
        slur.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        slur
    };
    let import = read(
        1,
        &json!({
            "cells": [cell(1, &json!([quarter(5, 0), quarter(6, 1)]))],
            "shapes": [
                slur(&json!({"curve": [455, -95, -440, -90]})),
                slur(&json!({"curve_after_break": [100, 50, -100, 50]})),
                slur(&json!({"curve": [455, -95, -440, 90]})),
            ],
        }),
    );
    let lines = &piece(&import).lines;
    assert_eq!(lines[0].placement, Placement::Below);
    let moved = |line: &melodia_model::Line, handle| {
        let element = Element::Line(line.id, Segment(0));
        let moves = &import.document.score().unwrap().adjustments;
        let moved = moves.get(element, handle)?;
        Some([moved.x, moved.y])
    };
    let evpu = |x, y| Some([Length::from_evpu(x), Length::from_evpu(y)]);
    // Heights go down here, and up in Finale.
    assert_eq!(moved(&lines[0], Handle::Start), evpu(0, 12));
    assert_eq!(moved(&lines[0], Handle::ControlStart), evpu(455, 95));
    assert_eq!(moved(&lines[0], Handle::ControlEnd), evpu(-440, 90));
    // Only the shape after a line break is left out.
    assert_eq!(moved(&lines[1], Handle::ControlStart), None);
    // One that crosses the line between its ends has no side.
    assert_eq!(lines[2].placement, Placement::Auto);
    assert_eq!(losses(&import), [Loss::SlurShape]);
}

#[test]
fn lyrics_and_chord_symbols_are_read() {
    let mut note = quarter(5, 0);
    note["lyrics"] = json!([{"kind": "verse", "number": 1, "text": "Al", "hyphen_after": true}]);
    let import = read(
        1,
        &json!({
            "cells": [cell(1, &json!([note]))],
            "chords": [{
                "staff": 1, "measure": 1, "at": [0, 1], "root": [6, -1], "bass": [3, 0],
                "suffix": [{"symbol": {"char": 109, "font": "Times"}}, {"number": 7}],
            }],
        }),
    );
    let (_, _, entry) = piece(&import).entries().next().unwrap();
    assert_eq!(entry.lyrics[0].text.to_plain(), "Al");
    assert_eq!(entry.lyrics[0].connection, LyricConnection::Hyphen);
    let chord = &piece(&import).measures[0].chords[0];
    assert_eq!(chord.root.unwrap().step, Step::B);
    assert_eq!(chord.suffix, "m7");
    assert_eq!(chord.bass.unwrap().step, Step::F);
}

#[test]
fn pages_keep_their_systems_and_distances() {
    let system = |id: i64, from: i64, percent: i64| {
        json!({
            "id": id, "from_measure": from, "percent": percent, "left": 640 * (2 - id).max(0),
            "above": 5000, "below": 2000, "staves": [[1, 0, 100]],
        })
    };
    let page = |top: i64, first: i64| {
        json!({
            "width": 152_000, "height": 215_000, "left": 9216, "right": 9216,
            "top": top, "bottom": 9216, "first_system": first,
        })
    };
    let blank = || {
        json!({
            "width": 152_000, "height": 215_000, "left": 9216, "right": 9216,
            "top": 9216, "bottom": 9216,
        })
    };
    let import = read(
        6,
        &json!({"parts": [{
            "id": 0, "staves": [1], "layout_known": true,
            "pages": [page(20_000, 1), blank(), page(9216, 3), blank(), blank()],
            "systems": [system(1, 1, 80), system(2, 3, 80), system(3, 5, 60)],
            "texts": [{
                "from_page": 1, "to_page": 1, "horizontal": "center", "vertical": "top",
                "offset": [0, -36], "text": [{"text": "Waltz", "size": 24}],
            }, {
                "from_page": 2, "horizontal": "left", "right_page_horizontal": "right",
                "vertical": "bottom", "text": [{"text": "\u{1}page\u{2}", "size": 10}],
            }, {
                "from_page": 3, "pages": "odd", "horizontal": "left", "vertical": "top",
                "offset": [900, 0], "text": [{"text": "\u{1}page\u{2}", "size": 10}],
            }],
        }]}),
    );
    let layout = import.document.score().unwrap();
    assert_eq!(layout.blank_pages_after, 2);
    assert_eq!(layout.page.size, 80);
    assert_eq!(layout.page.margins.top, Length::from_units(9216));
    assert_eq!(layout.page.first_page_top, Some(Length::from_units(20_000)));

    let systems: Vec<_> = layout
        .pieces
        .values()
        .next()
        .unwrap()
        .systems
        .values()
        .collect();
    let starts: Vec<_> = systems.iter().map(|system| system.start).collect();
    assert_eq!(
        starts,
        [SystemStart::Page, SystemStart::System, SystemStart::Page]
    );
    let blank: Vec<_> = systems.iter().map(|system| system.blank_pages).collect();
    assert_eq!(blank, [0, 0, 1]);
    assert_eq!(systems[0].indent_left, Some(Length::from_units(640)));
    assert_eq!(systems[1].distance, Some(Length::from_units(7000)));
    assert_eq!(systems[2].distance, Some(Length::from_units(5000)));
    // 60% of the full size is 75% of the page's 80%.
    assert_eq!(systems[2].size, Some(75));

    // An old file has its title only as text on the page.
    assert_eq!(piece(&import).info.title, "Waltz");
    assert_eq!(layout.texts[0].kind, PageTextKind::Title);
    assert_eq!(layout.texts[0].offset.y, Length::from_evpu(36));
    assert_eq!(layout.texts[1].side, PageSide::Outside);
    // A place on right pages is kept, whatever left pages have.
    assert_eq!(layout.texts[2].only_on, Some(PageHand::Right));
    assert_eq!(layout.texts[2].side, PageSide::Left);
    let content = &layout.texts[1].text.runs[0].content;
    assert_eq!(*content, TextContent::Insert(Insert::PageNumber));
}

#[test]
fn page_texts_follow_the_size_of_the_page() {
    let import = read(
        1,
        &json!({"parts": [{
            "id": 0, "staves": [1],
            "texts": [{
                "from_page": 1, "horizontal": "left", "vertical": "top", "percent": 65,
                "offset": [200, -40],
                "text": [
                    {"text": "Elegy", "size": 20},
                    {"text": "2013", "size": 20, "absolute": true},
                ],
            }],
        }]}),
    );
    let text = &import.document.score().unwrap().texts[0];
    assert_eq!(text.offset.x, Length::from_evpu(130));
    assert_eq!(text.offset.y, Length::from_evpu(26));
    let sizes: Vec<_> = text.text.runs.iter().map(|run| run.style.size).collect();
    assert_eq!(
        sizes,
        [13, 20].map(|points| Some(Length::from_evpu(points * 4)))
    );
}

#[test]
fn text_of_a_fixed_size_does_not_shrink_with_the_staves() {
    let import = read(
        1,
        &json!({
            "expressions": [{
                "measure": 1, "staff": 1, "at": [0, 1], "kind": "tempo",
                "text": [{"text": "a", "size": 12}, {"text": "b", "size": 12, "absolute": true}],
            }],
            "parts": [{"id": 0, "staves": [1], "systems": [
                {"id": 1, "from_measure": 1, "percent": 50, "staves": [[1, 0, 100]]},
            ]}],
        }),
    );
    let json = serde_json::to_string(piece(&import)).unwrap();
    let size = |points: i32| format!("\"size\":{}", points * 4 * 64);
    assert!(
        json.contains(&size(12)) && json.contains(&size(24)),
        "{json}"
    );
}

#[test]
fn measure_numbers_keep_their_look() {
    let import = read(
        1,
        &json!({"number_regions": [{
            "from_measure": 1, "to_measure": 9, "first_number": 1, "at_system_start": true,
            "font": "Times New Roman", "size": 16, "italic": true,
        }]}),
    );
    let look = &import.document.styles.texts.measure_number;
    assert_eq!(look.family.as_deref(), Some("Times New Roman"));
    assert_eq!(look.size, Length::from_evpu(16 * 4));
    assert!(look.italic && !look.bold && !look.fixed_size);
}

#[test]
fn the_look_of_the_document_is_kept() {
    let import = read(
        1,
        &json!({"options": {
            "lines": {
                "staff_line": 192, "beam": 768, "beam_step": 1152, "slur_edges": 384, "slur_end": 64,
                "reference_edu": 1024, "reference_width": 5376, "spacing_percent": 162,
                "stem": -5, "grace_percent": 100_000,
            },
            "texts": {"lyric": {"font": "Garamond", "size": 11, "bold": true}},
        }}),
    );
    let styles = &import.document.styles;
    let usual = melodia_model::Styles::default();
    assert_eq!(styles.engraving.staff_line, Length::from_evpu(3));
    assert_eq!(styles.engraving.beam_gap, Length::from_evpu(6));
    // 1 at the ends, and three quarters of the other 5 in the middle.
    assert_eq!(styles.engraving.slur_middle, Length::from_units(64 + 240));
    assert_eq!(styles.spacing.quarter, Length::from_evpu(84));
    assert_eq!(styles.spacing.ratio, 162);
    assert_eq!(styles.texts.lyrics.family.as_deref(), Some("Garamond"));
    assert!(styles.texts.lyrics.bold);
    // What is missing or absurd stays as it usually is.
    assert_eq!(styles.engraving.hairpin, usual.engraving.hairpin);
    assert_eq!(styles.engraving.stem, usual.engraving.stem);
    assert_eq!(styles.engraving.grace_size, usual.engraving.grace_size);
    assert_eq!(styles.texts.tempo, usual.texts.tempo);
}

/// The numbers come from a score and the pages that Finale made from it.
#[test]
fn the_helper_gives_distances_and_signs_as_printed() {
    if std::env::var_os(Reader::VARIABLE).is_none() {
        eprintln!("skipped: {} is not set", Reader::VARIABLE);
        return;
    }
    let staves = |system: i32| {
        format!(
            "<instUsed cmper=\"{system}\" inci=\"0\"><inst>1</inst><trackType>staff</trackType>\
             <distFromTop>0</distFromTop><range><startMeas>1</startMeas><startEdu>0</startEdu>\
             <endMeas>32767</endMeas><endEdu>2147483647</endEdu></range></instUsed>"
        )
    };
    let system = |number: i32, start: i32, more: &str| {
        format!(
            "<staffSystemSpec cmper=\"{number}\"><startMeas>{start}</startMeas>\
             <endMeas>{}</endMeas><ssysPercent>100</ssysPercent><staffHeight>5248</staffHeight>\
             <top>-68</top><bottom>-200</bottom><scaleVert/><scaleContentOnly/>{more}\
             </staffSystemSpec>",
            start + 1
        )
    };
    let measure = |number: i32| {
        format!(
            "<measSpec cmper=\"{number}\"><width>600</width><beats>4</beats>\
             <divbeat>1024</divbeat></measSpec>"
        )
    };
    let xml = [
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><finale version=\"27.4\" \
         xmlns=\"http://www.makemusic.com/2012/finale\"><options><lineCurveOptions>\
         <staffLineWidth>192</staffLineWidth><legerFrontLength>6</legerFrontLength>\
         <legerBackLength>8</legerBackLength></lineCurveOptions></options><others>\
         <pageSpec cmper=\"1\"><height>3168</height><width>2448</width><percent>65</percent>\
         <firstSystem>1</firstSystem><scaleContentOnly/></pageSpec>\
         <fontName cmper=\"1\"><name>Times New Roman</name></fontName>\
         <staffSpec cmper=\"1\"><staffLines>5</staffLines><lineSpace>24</lineSpace></staffSpec>\
         <textBlock cmper=\"1\"><textID>1</textID><textTag>block</textTag></textBlock>\
         <partDef cmper=\"0\"><copies>1</copies></partDef>\
         <pageTextAssign cmper=\"1\" inci=\"0\"><block>1</block><startPage>1</startPage><endPage>1</endPage></pageTextAssign>",
        &staves(0),
        &staves(1),
        &staves(2),
        &measure(1),
        &measure(2),
        &system(1, 1, ""),
        &system(2, 2, "<distanceToPrev>-110</distanceToPrev>"),
        "</others><texts><blockText number=\"1\">^fontid(1)^size(10)^nfx(0)^cprsym() 2013</blockText></texts></finale>",
    ]
    .concat();
    let answer = Reader::find()
        .unwrap()
        .read(crate::container::Kind::EnigmaXml, xml.into_bytes())
        .unwrap();
    let import = from_reader(&answer).unwrap();
    let engraving = &import.document.styles.engraving;
    assert_eq!(engraving.staff_line, Length::from_evpu(3));
    assert_eq!(engraving.ledger_extension, Length::from_evpu(7));
    let layout = import.document.score().unwrap();
    assert_eq!(layout.texts[0].text.to_plain(), "\u{a9} 2013");
    let systems = layout.pieces.values().next().unwrap().systems.values();
    let distance = systems.last().unwrap().distance.unwrap();
    // 226 EVPU from staff to staff on Finale's page, of which 53 are the staff.
    let printed = Length::from_evpu(226 - 53);
    assert!(
        (distance - printed).abs() < Length::from_evpu(2),
        "{distance:?}"
    );
}

#[test]
fn linked_parts_have_their_own_staves() {
    let import = read(
        1,
        &json!({
            "staves": [{"id": 1, "clef": 0, "lines": 5}, {"id": 2, "clef": 1, "lines": 5}],
            "instruments": [[1], [2]],
            "parts": [
                {"id": 3, "name": "Cello", "staves": [2], "layout_known": true, "widths": [[2, 480]]},
                {"id": 0, "name": "Score", "staves": [1, 2], "layout_known": true},
            ],
            "measures": [{"id": 1, "width": 300}, {"id": 2, "width": 360}],
        }),
    );
    let [score, cello] = import.document.layouts.as_slice() else {
        panic!("two layouts");
    };
    let staves = |layout: &melodia_model::Layout| {
        let pieces = &mut layout.pieces.values();
        pieces.next().unwrap().staves.clone()
    };
    assert_eq!(staves(score), None);
    assert_eq!(staves(cello), Some(vec![piece(&import).staves[1].id]));
    assert_eq!(cello.name.to_plain(), "Cello");
    let widths = |layout: &melodia_model::Layout| {
        let widths = layout
            .pieces
            .values()
            .flat_map(|in_piece| &in_piece.measure_widths);
        widths.map(|(_, &width)| width).collect::<Vec<_>>()
    };
    assert_eq!(widths(score), [300, 360].map(Length::from_evpu));
    assert_eq!(widths(cello), [300, 480].map(Length::from_evpu));
}

#[test]
fn measures_outside_a_number_region_have_no_numbers() {
    let import = read(
        4,
        &json!({"number_regions": [{
            "from_measure": 2, "to_measure": 4, "first_number": 1, "at_system_start": true,
        }]}),
    );
    let shown: Vec<_> = piece(&import)
        .numbering
        .iter()
        .map(|region| region.show)
        .collect();
    assert_eq!(
        shown,
        [ShowNumbers::Never, ShowNumbers::Systems, ShowNumbers::Never]
    );
}

#[test]
fn absurd_numbers_do_no_harm() {
    let tuplet = |number: i64| {
        json!({
            "first": 0, "last": 0, "number": number, "number_edu": 1024,
            "in_place_of": 1, "in_place_of_edu": 1024,
        })
    };
    let mut music = cell(1, &json!([quarter(1, 0)]));
    let primes = [997, 991, 983, 977, 971, 967, 953, 947].map(tuplet);
    music["layers"][0]["tuplets"] = json!(primes);
    music["layers"][0]["entries"][0]["dx"] = json!(i64::MIN);
    let import = read(1, &json!({"cells": [music]}));
    assert!(losses(&import).contains(&Loss::Tuplet));
    assert_eq!(piece(&import).entries().count(), 1);
}

#[test]
fn an_answer_that_makes_no_sense_is_an_error() {
    let error = |answer: &str| from_reader(answer.as_bytes()).unwrap_err();
    assert!(matches!(error("{"), ImportError::ReaderFailed(_)));
    assert!(matches!(
        error("{\"format\": 9}"),
        ImportError::ReaderFailed(_)
    ));
    assert_eq!(error("{\"format\": 1}"), ImportError::Empty);
}

#[test]
fn a_clef_change_before_the_first_notes_is_kept() {
    let import = read(
        3,
        &json!({"cells": [{
            "staff": 1, "measure": 3, "layers": [], "clefs": [{"clef": 1, "at": [0, 1]}],
        }]}),
    );
    let piece = piece(&import);
    let staff = &piece.staves[0];
    assert_eq!(staff.clef, Clef::TREBLE);
    assert_eq!(piece.clef_at(staff.id, 2, Fraction::ZERO), Clef::BASS);
}

#[test]
fn a_tempo_repeated_above_the_strings_is_only_in_the_score() {
    let tempo = |staff: i64, only_in: Option<&str>| {
        json!({
            "measure": 1, "staff": staff, "at": [0, 1], "kind": "tempo", "staff_list": 1,
            "only_in": only_in, "vertical": "above_staff",
            "text": [{"text": "Largo", "size": 12}],
        })
    };
    let import = read(
        1,
        &json!({
            "staves": [{"id": 1, "clef": 0, "lines": 5}, {"id": 2, "clef": 1, "lines": 5}],
            "instruments": [[1], [2]],
            "parts": [{"id": 0, "staves": [1, 2]}, {"id": 3, "name": "Cello", "staves": [2]}],
            "expressions": [
                tempo(2, Some("score")), tempo(-1, None), tempo(-1, None), tempo(-2, Some("parts")),
            ],
        }),
    );
    let piece = piece(&import);
    let marks = &piece.measures[0].expressions;
    let strings = Scope::Staff(piece.staves[1].id);
    let scopes: Vec<_> = marks.iter().map(|mark| mark.scope).collect();
    assert_eq!(scopes, [strings, Scope::Piece, strings]);
    let [score, cello] = import.document.layouts.as_slice() else {
        panic!("two layouts");
    };
    assert!(score.hidden_marks.iter().eq([&marks[2].id]));
    assert!(cello.hidden_marks.iter().eq([&marks[0].id]));
    assert_eq!(losses(&import), []);
}

#[test]
fn a_drawing_keeps_its_lines() {
    let drawing = |strokes: &[[i64; 5]]| {
        json!({
            "measure": 1, "staff": 1, "at": [0, 1], "kind": "shape", "offset": [-300, -400],
            "horizontal": "manual", "vertical": "manual", "strokes": strokes,
        })
    };
    let import = read(
        1,
        &json!({
            "staves": [{"id": 1, "clef": 0, "lines": 5}],
            "expressions": [drawing(&[[64, -640, 6400, 1280, 512]]), drawing(&[])],
        }),
    );
    let [text] = piece(&import).measures[0].texts.as_slice() else {
        panic!("one drawing");
    };
    let place = |x, y| Offset {
        x: Length::from_evpu(x),
        y: Length::from_evpu(y),
    };
    let expected = Stroke {
        from: place(1, 10),
        to: place(100, -20),
        thickness: Length::from_evpu(8),
    };
    assert_eq!(text.strokes, [expected]);
    assert_eq!(losses(&import), [Loss::ShapeExpression]);
}

#[test]
fn measure_numbers_keep_their_staves_and_place() {
    let score = |only_there: bool| {
        let import = read(
            1,
            &json!({
                "staves": [
                    {"id": 1, "clef": 0, "lines": 5, "hide_measure_numbers": true},
                    {"id": 2, "clef": 1, "lines": 5},
                ],
                "number_regions": [{
                    "from_measure": 1, "to_measure": 2, "first_number": 1, "at_system_start": true,
                    "on_top": true, "only_there": only_there, "offset": [6, 44],
                }],
            }),
        );
        piece(&import).clone()
    };
    let piece = score(false);
    let region = &piece.numbering[0];
    assert_eq!(region.staves, NumberedStaves::Top);
    let place = region.place.unwrap();
    assert_eq!(
        (place.x, place.y),
        (Length::from_evpu(6), Length::from_evpu(-44))
    );
    let shown = |piece: &Piece| {
        let staves = piece.staves.iter();
        staves
            .map(|staff| staff.attributes.measure_numbers)
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(&piece), [false, true]);
    assert_eq!(shown(&score(true)), [false, false]);
}

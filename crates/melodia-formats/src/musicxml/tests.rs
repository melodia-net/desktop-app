use melodia_model::{
    Anchor, Beam, Clef, Dynamic, ExpressionKind, Fraction, LineKind, NoteValue, Step, timed,
};

use super::*;

/// Wraps measures in a score for one piano.
fn piano(measures: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
        <!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN"
            "http://www.musicxml.org/dtds/partwise.dtd">
        <score-partwise version="4.0">
          <work><work-title>Study</work-title></work>
          <identification><creator type="composer">Anon.</creator></identification>
          <part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list>
          <part id="P1">{measures}</part>
        </score-partwise>"#
    )
}

const START: &str = "<attributes>
    <divisions>12</divisions>
    <key><fifths>-3</fifths></key>
    <time><beats>2</beats><beat-type>4</beat-type></time>
    <staves>2</staves>
    <clef number='1'><sign>G</sign><line>2</line></clef>
    <clef number='2'><sign>F</sign><line>4</line></clef>
  </attributes>";

fn note(pitch: &str, duration: u32, kind: &str, voice: u32, staff: u32, more: &str) -> String {
    let (step, octave) = pitch.split_at(1);
    format!(
        "<note><pitch><step>{step}</step><octave>{octave}</octave></pitch>
         <duration>{duration}</duration><voice>{voice}</voice><type>{kind}</type>
         <staff>{staff}</staff>{more}</note>"
    )
}

fn read(measures: &str) -> Import {
    let xml = piano(measures);
    read_musicxml(xml.as_bytes(), MusicXmlOptions::default()).unwrap()
}

#[test]
fn reads_two_staves_with_their_signatures() {
    let import = read(&format!(
        "<measure number='1'>{START}{}{}<backup><duration>24</duration></backup>{}</measure>",
        note("C5", 12, "quarter", 1, 1, ""),
        note("D5", 12, "quarter", 1, 1, ""),
        note("C3", 24, "half", 5, 2, ""),
    ));
    let piece = &import.document.pieces[0];
    assert_eq!(piece.info.title, "Study");
    assert_eq!(piece.info.composer, "Anon.");
    let clefs: Vec<Clef> = piece.staves.iter().map(|staff| staff.clef).collect();
    assert_eq!(clefs, [Clef::TREBLE, Clef::BASS]);
    assert_eq!(piece.groups.len(), 1);
    assert_eq!(piece.key_at(piece.staves[1].id, 0).fifths, -3);
    assert_eq!(piece.measure_length(0), Fraction::new(1, 2));

    let music = |staff: usize| &piece.measures[0].music[&piece.staves[staff].id];
    assert_eq!(music(0).layers[0].first.len(), 2);
    let bass = &music(1).layers[0].first[0];
    assert_eq!(bass.duration.value, NoteValue::Half);
    assert_eq!(bass.notes[0].pitch.step, Step::C);
    assert!(import.left_out.is_empty(), "{:?}", import.left_out);
}

#[test]
fn finds_tuplets_and_slurs_and_beams() {
    let ratio = "<time-modification><actual-notes>3</actual-notes>
        <normal-notes>2</normal-notes></time-modification>";
    let first = format!(
        "{ratio}<beam number='1'>begin</beam>
         <notations><tuplet type='start'/><slur type='start' number='1'/></notations>"
    );
    let middle = format!("{ratio}<beam number='1'>continue</beam>");
    let last = format!(
        "{ratio}<beam number='1'>end</beam>
         <notations><tuplet type='stop'/><slur type='stop' number='1'/></notations>"
    );
    let import = read(&format!(
        "<measure number='1'>{START}{}{}{}{}</measure>",
        note("C5", 4, "eighth", 1, 1, &first),
        note("D5", 4, "eighth", 1, 1, &middle),
        note("E5", 4, "eighth", 1, 1, &last),
        note("F5", 12, "quarter", 1, 1, ""),
    ));
    let piece = &import.document.pieces[0];
    let entries = &piece.measures[0].music[&piece.staves[0].id].layers[0].first;
    let starts: Vec<Fraction> = timed(Fraction::ZERO, entries)
        .iter()
        .map(|entry| entry.at)
        .collect();
    let twelfth = |count| Fraction::new(count, 12);
    assert_eq!(starts, [0, 1, 2, 3].map(twelfth));
    assert_eq!(entries[0].tuplets.len(), 1);
    assert!(entries[1..].iter().all(|entry| entry.tuplets.is_empty()));
    let beams: Vec<Beam> = entries.iter().map(|entry| entry.beam).collect();
    assert_eq!(beams, [Beam::Break, Beam::Join, Beam::Join, Beam::Auto]);

    assert_eq!(piece.lines.len(), 1);
    assert!(matches!(piece.lines[0].kind, LineKind::Slur(_)));
    assert_eq!(piece.lines[0].start, Anchor::Entry(entries[0].id));
    assert_eq!(piece.lines[0].end, Anchor::Entry(entries[2].id));
}

#[test]
fn a_triplet_may_start_on_a_shorter_note() {
    let ratio = "<time-modification><actual-notes>3</actual-notes>
        <normal-notes>2</normal-notes></time-modification>";
    let start = format!("{ratio}<notations><tuplet type='start'/></notations>");
    let stop = format!("{ratio}<notations><tuplet type='stop'/></notations>");
    let import = read(&format!(
        "<measure number='1'>{START}{}{}{}{}</measure>",
        note("C5", 2, "16th", 1, 1, &start),
        note("D5", 6, "eighth", 1, 1, &format!("<dot/>{ratio}")),
        note("E5", 4, "eighth", 1, 1, &stop),
        note("F5", 12, "quarter", 1, 1, ""),
    ));
    let piece = &import.document.pieces[0];
    let entries = &piece.measures[0].music[&piece.staves[0].id].layers[0].first;
    let timed = timed(Fraction::ZERO, entries);
    assert_eq!(entries[0].tuplets[0].unit, NoteValue::Eighth.into());
    assert_eq!(timed[3].at, Fraction::QUARTER);
}

#[test]
fn a_second_voice_that_starts_late_is_padded() {
    let import = read(&format!(
        "<measure number='1'>{START}{}<backup><duration>12</duration></backup>{}</measure>",
        note("C5", 24, "half", 1, 1, ""),
        note("E4", 12, "quarter", 2, 1, ""),
    ));
    let piece = &import.document.pieces[0];
    let layers = &piece.measures[0].music[&piece.staves[0].id].layers;
    assert_eq!(layers[1].first.len(), 2);
    assert!(layers[1].first[0].hidden);
    assert!(!layers[1].first[1].hidden);
}

#[test]
fn a_note_on_the_other_staff_stays_in_its_voice() {
    let import = read(&format!(
        "<measure number='1'>{START}{}{}{}</measure>",
        note("C5", 6, "eighth", 1, 1, ""),
        note("D5", 6, "eighth", 1, 1, ""),
        note("C3", 12, "quarter", 1, 2, ""),
    ));
    let piece = &import.document.pieces[0];
    let [upper, lower] = [piece.staves[0].id, piece.staves[1].id];
    let entries = &piece.measures[0].music[&upper].layers[0].first;
    let staves: Vec<_> = entries
        .iter()
        .map(|entry| entry.notes[0].cross_staff)
        .collect();
    assert_eq!(staves, [None, None, Some(lower)]);
}

#[test]
fn reads_pickups_repeats_endings_and_dynamics() {
    let import = read(&format!(
        "<measure number='0' implicit='yes'>{START}
           <direction placement='below'><direction-type><dynamics><p/></dynamics>
           </direction-type><staff>1</staff></direction>{}</measure>
         <measure number='1'><barline location='left'><repeat direction='forward'/></barline>
           {}<barline location='right'><repeat direction='backward'/></barline></measure>
         <measure number='2'><barline location='left'><ending number='1' type='start'/></barline>
           {}<barline location='right'><ending number='1' type='stop'/></barline></measure>",
        note("C5", 12, "quarter", 1, 1, ""),
        note("C5", 24, "half", 1, 1, ""),
        note("C5", 24, "half", 1, 1, ""),
    ));
    let piece = &import.document.pieces[0];
    assert_eq!(piece.measure_length(0), Fraction::QUARTER);
    assert_eq!(piece.measure_numbers(), [None, Some(1), Some(2)]);
    assert!(piece.measures[1].repeat_start);
    assert_eq!(piece.measures[1].repeat_end, Some(2));
    let ending = piece.measures[2].ending.as_ref().unwrap();
    assert_eq!((ending.passes.as_slice(), ending.closed), (&[1][..], true));
    let expression = &piece.measures[0].expressions[0];
    let is_piano = matches!(
        expression.kind,
        ExpressionKind::Dynamic {
            dynamic: Dynamic::P,
            words: None
        }
    );
    assert!(is_piano, "{expression:?}");
}

#[test]
fn tempo_words_and_their_metronome_mark_are_one_expression() {
    let words = "<direction placement='above'><direction-type><words>Lento</words></direction-type>
        <staff>1</staff><sound tempo='60'/></direction>";
    let metronome = "<direction placement='above'><direction-type><metronome>
        <beat-unit>quarter</beat-unit><per-minute>60</per-minute>
        </metronome></direction-type><staff>1</staff></direction>";
    for both in [[words, metronome], [metronome, words]] {
        let import = read(&format!(
            "<measure number='1'>{START}{}{}{}</measure>",
            both[0],
            both[1],
            note("C4", 24, "half", 1, 1, "")
        ));
        let expressions = &import.document.pieces[0].measures[0].expressions;
        assert_eq!(expressions.len(), 1, "{expressions:?}");
        let ExpressionKind::Tempo(tempo) = &expressions[0].kind else {
            panic!("{expressions:?}");
        };
        assert_eq!(tempo.words.as_ref().unwrap().to_plain(), "Lento");
        assert!(tempo.show_metronome && tempo.metronome.is_some());
    }
}

#[test]
fn refuses_what_is_not_a_score() {
    let read = |bytes: &[u8]| read_musicxml(bytes, MusicXmlOptions::default());
    assert!(matches!(read(b"<html/>"), Err(MusicXmlError::NotAScore)));
    assert!(matches!(read(b"not xml"), Err(MusicXmlError::Xml(_))));
    assert!(matches!(
        read(b"PK\x03\x04"),
        Err(MusicXmlError::Archive(_))
    ));
}

/// Everything that only playback needs.
#[test]
fn reads_what_is_heard_but_not_printed() {
    let pedal = |kind: &str| {
        format!(
            "<direction><direction-type><pedal type='{kind}'/></direction-type>
             <staff>1</staff></direction>"
        )
    };
    let import = read(&format!(
        "<measure number='1'>{START}<sound tempo='60'/>{}{}{}{}</measure>
         <measure number='2'>{}
         <direction><direction-type><coda/></direction-type>
           <direction-type><rehearsal>B</rehearsal></direction-type>
           <sound tocoda='coda'/></direction>
         </measure>",
        pedal("start"),
        note("C5", 12, "quarter", 1, 1, ""),
        pedal("change"),
        note("D5", 12, "quarter", 1, 1, ""),
        pedal("stop"),
    ));
    let piece = &import.document.pieces[0];
    let [tempo] = piece.measures[0].expressions.as_slice() else {
        panic!("one tempo");
    };
    assert!(tempo.hidden && matches!(tempo.kind, ExpressionKind::Tempo(_)));
    assert_eq!(piece.lines.len(), 2);
    assert_eq!(piece.lines[0].end, piece.lines[1].start);
    assert_eq!(piece.measures[1].expressions.len(), 1);
    let signs: Vec<_> = piece.measures[1].navigation.iter().collect();
    assert_eq!(signs.len(), 1);
    assert_eq!(signs[0].kind, melodia_model::NavigationKind::ToCoda);
}

#[test]
fn volume_and_place_come_back() {
    let mut document = Document::with_instrument("Flute", &[Clef::TREBLE], 1);
    let mix = melodia_model::Mix {
        volume: 65,
        pan: -40,
        ..Default::default()
    };
    document.pieces[0].instruments[0].mix = mix;
    let xml = write_musicxml(&document, &document.pieces[0], "Test").xml;
    let import = read_musicxml(xml.as_bytes(), MusicXmlOptions::default()).unwrap();
    assert_eq!(import.document.pieces[0].instruments[0].mix, mix);
}

#[test]
fn reads_drums_and_cue_notes() {
    let xml = "<score-partwise><part-list><score-part id='P1'><part-name>Drums</part-name>
        <midi-instrument id='a'><midi-channel>10</midi-channel>
          <midi-unpitched>37</midi-unpitched></midi-instrument>
        <midi-instrument id='b'><midi-channel>10</midi-channel>
          <midi-unpitched>39</midi-unpitched></midi-instrument>
      </score-part></part-list><part id='P1'><measure number='1'>
        <attributes><divisions>1</divisions></attributes>
        <note><unpitched><display-step>C</display-step><display-octave>5</display-octave>
          </unpitched><duration>1</duration><instrument id='b'/><type>quarter</type></note>
        <note><cue/><unpitched><display-step>F</display-step><display-octave>4</display-octave>
          </unpitched><duration>1</duration><instrument id='a'/><type>quarter</type></note>
      </measure></part></score-partwise>";
    let import = read_musicxml(xml.as_bytes(), MusicXmlOptions::default()).unwrap();
    let piece = &import.document.pieces[0];
    assert_eq!(piece.instruments[0].sound, Sound::Percussion);
    let entries = &piece.measures[0].music[&piece.staves[0].id].layers[0].first;
    let notes: Vec<_> = entries
        .iter()
        .map(|entry| (entry.notes[0].drum, entry.silent))
        .collect();
    assert_eq!(notes[..2], [(Some(38), false), (Some(36), true)]);
}

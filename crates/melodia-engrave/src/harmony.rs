//! Chord symbols above a staff.

use melodia_model::{
    Alteration, ChordNote, ChordSymbol, Element, Interval, Length, Pitch, TextLook,
};
use melodia_text::smufl;

use crate::ink::{Rect, Run, RunStyle, font_for, sp, text_box};
use crate::system::{Score, System};
use crate::{Point, words};

/// Where spacing keeps chord symbols apart, far above everything else.
const BAND: Length = sp(-20_000);

/// The room that the chord symbols of a moment need beside others.
pub(crate) fn boxes(symbol: &ChordSymbol, transposition: Interval, look: &TextLook) -> Rect {
    let width = text_box(&runs(symbol, transposition, look)).right;
    Rect::new(Length::ZERO, BAND, width + sp(60), BAND + sp(100))
}

/// Draws the chord symbols of a staff in one row.
pub(crate) fn draw(score: &Score<'_>, system: &mut System<'_>, index: usize) {
    let look = &score.context.document.styles.texts.chord_symbol;
    let id = system.staves[index].id;
    let mut found = Vec::new();
    for measure in system.measures.clone() {
        let transposition = score.transposition(measure, system.staves[index].index());
        for symbol in &score.context.piece.measures[measure].chords {
            if symbol.staff == id {
                let runs = runs(symbol, transposition, look);
                let x = system.x_of(score.context.starts[measure] + symbol.at);
                found.push((symbol.id, x, runs));
            }
        }
    }
    let staff = &mut system.staves[index];
    let heights = found.iter().filter_map(|(_, x, runs)| {
        let own = text_box(runs).moved(*x, Length::ZERO);
        let edge = staff.above.edge(own.left - sp(20), own.right + sp(20))?;
        Some(edge - sp(50))
    });
    // The letters stand on one line, so only what is below it may differ.
    let y = heights.fold(sp(-150), Length::min);
    for (id, x, runs) in found {
        let element = Some(Element::Mark(id));
        let area = staff.ink.text(element, &runs, Point { x, y });
        staff.block(area);
    }
}

/// A chord symbol as text, with real accidentals.
fn runs(symbol: &ChordSymbol, transposition: Interval, look: &TextLook) -> Vec<Run> {
    let Some(root) = symbol.root else {
        return vec![words::plain("N.C.", look)];
    };
    let mut runs = Vec::new();
    add_note(root, transposition, look, &mut runs);
    let mut letters = String::new();
    let mut rest = symbol.suffix.chars().peekable();
    while let Some(letter) = rest.next() {
        let sign = match letter {
            '#' | '\u{266F}' => Some(smufl::CHORD_SHARP),
            '\u{266D}' => Some(smufl::CHORD_FLAT),
            'b' if rest.peek().is_some_and(char::is_ascii_digit) => Some(smufl::CHORD_FLAT),
            _ => None,
        };
        let Some(sign) = sign else {
            letters.push(letter);
            continue;
        };
        if !letters.is_empty() {
            runs.push(words::plain(&std::mem::take(&mut letters), look));
        }
        runs.push(accidental(sign, look));
    }
    if !letters.is_empty() {
        runs.push(words::plain(&letters, look));
    }
    if let Some(bass) = symbol.bass {
        runs.push(words::plain("/", look));
        add_note(bass, transposition, look, &mut runs);
    }
    runs
}

fn add_note(note: ChordNote, transposition: Interval, look: &TextLook, runs: &mut Vec<Run>) {
    let written = Pitch::new(note.step, note.alteration, 4).transposed(transposition);
    // A step is named after its letter.
    runs.push(words::plain(&format!("{:?}", written.step), look));
    let sign = match written.alteration {
        Alteration::DOUBLE_FLAT => smufl::CHORD_DOUBLE_FLAT,
        Alteration::FLAT => smufl::CHORD_FLAT,
        Alteration::SHARP => smufl::CHORD_SHARP,
        Alteration::DOUBLE_SHARP => smufl::CHORD_DOUBLE_SHARP,
        _ => return,
    };
    runs.push(accidental(sign, look));
}

fn accidental(symbol: char, look: &TextLook) -> Run {
    Run {
        font: font_for(symbol),
        size: look.size,
        text: symbol.to_string(),
        style: RunStyle::default(),
    }
}
